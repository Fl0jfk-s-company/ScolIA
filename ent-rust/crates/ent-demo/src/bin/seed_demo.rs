//! `seed_demo --verifier <dossier>` : contrôle hors ligne du jeu de démonstration (aucune base, aucun réseau).
//! `seed_demo --base <url>` : vérifie seulement que la cible est autorisée (local ou labo) ; le chargement en base
//! s'ajoute étape par étape (voir `docs/socles/28_DEMO_CHARGEUR_LIVRAISON.md`).

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [o, dossier] if o == "--verifier" => {
            let jeu = match ent_demo::Jeu::lire(Path::new(dossier)) {
                Ok(j) => j,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };
            let a = ent_demo::controler(&jeu);
            if a.is_empty() {
                println!("OK : {} fichiers, jeu cohérent", jeu.tables.len());
                ExitCode::SUCCESS
            } else {
                a.iter().for_each(|l| eprintln!("{l}"));
                ExitCode::from(1)
            }
        }
        [o, url] if o == "--base" => {
            let (s, e) = (
                std::env::var("SCOLA_ENV").ok(),
                std::env::var("ENT_ENV").ok(),
            );
            match ent_demo::exiger_base_locale(url, s.as_deref(), e.as_deref()) {
                Ok(()) => {
                    println!("cible autorisée ; aucune étape de chargement en base n'est encore branchée");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(3)
                }
            }
        }
        [o, dossier, b, url] if o == "--charger" && b == "--base" => charger(dossier, url),
        [o, dossier, b, url] if o == "--services" && b == "--base" => completer(dossier, url),
        _ => {
            eprintln!("usage : seed_demo --verifier <dossier> | --base <url> | --charger <dossier> --base <url> | --services <dossier> --base <url>");
            ExitCode::from(64)
        }
    }
}

/// Premier compte du jeu portant ce profil.
async fn compte_du_profil(
    ent: &ent_db::PgEnt,
    jeu: &ent_demo::Jeu,
    etab: uuid::Uuid,
    mdp: &str,
    profil: &str,
) -> Result<uuid::Uuid, String> {
    let t = jeu.tables.get("14_comptes").ok_or("14_comptes absent")?;
    let (courriels, profils) = (t.colonne("courriel"), t.colonne("profil"));
    let courriel = profils
        .iter()
        .position(|p| *p == profil)
        .map(|i| courriels[i])
        .ok_or_else(|| format!("aucun compte « {profil} » dans le jeu"))?;
    ent.login(courriel, mdp, etab)
        .await
        .map(|s| s.user_id)
        .map_err(|e| format!("connexion ({profil}) : {e}"))
}

/// Les premiers comptes de famille du jeu qui se connectent.
async fn comptes_famille(
    ent: &ent_db::PgEnt,
    jeu: &ent_demo::Jeu,
    etab: uuid::Uuid,
    mdp: &str,
    combien: usize,
) -> Result<Vec<uuid::Uuid>, String> {
    let t = jeu.tables.get("14_comptes").ok_or("14_comptes absent")?;
    let (courriels, profils) = (t.colonne("courriel"), t.colonne("profil"));
    let mut comptes = Vec::new();
    for (i, _) in profils.iter().enumerate().filter(|(_, p)| **p == "famille") {
        if comptes.len() == combien {
            break;
        }
        if let Ok(s) = ent.login(courriels[i], mdp, etab).await {
            comptes.push(s.user_id);
        }
    }
    Ok(comptes)
}

/// Premier compte de direction du jeu : certains droits (autorisations) ne sont pas donnés à l'administrateur.
async fn compte_de_direction(
    ent: &ent_db::PgEnt,
    jeu: &ent_demo::Jeu,
    etab: uuid::Uuid,
    mdp: &str,
) -> Result<uuid::Uuid, String> {
    let t = jeu.tables.get("14_comptes").ok_or("14_comptes absent")?;
    let (courriels, profils) = (t.colonne("courriel"), t.colonne("profil"));
    let courriel = profils
        .iter()
        .position(|p| *p == "direction")
        .map(|i| courriels[i])
        .ok_or("aucun compte de direction dans le jeu")?;
    ent.login(courriel, mdp, etab)
        .await
        .map(|s| s.user_id)
        .map_err(|e| format!("connexion de la direction : {e}"))
}

/// Les services (restauration, internat, périscolaire, transports, matériel), par un compte de direction du jeu.
async fn services(
    ent: &ent_db::PgEnt,
    jeu: &ent_demo::Jeu,
    etab: uuid::Uuid,
    mdp: &str,
) -> Result<(), String> {
    let direction = compte_de_direction(ent, jeu, etab, mdp).await?;
    let r = ent_demo::charger_services::charger_services(ent, jeu, etab, direction)
        .await
        .map_err(|e| e.to_string())?;
    println!("services : {r:?}");
    // Une place de périscolaire proposée et une salle sur validation, pour les montrer à l'écran.
    let prof = compte_du_profil(ent, jeu, etab, mdp, "prof").await?;
    ent_demo::charger_attente_salle::charger_attente_salle(ent, jeu, etab, direction, prof)
        .await
        .map_err(|e| e.to_string())?;
    let familles = comptes_famille(ent, jeu, etab, mdp, 10).await?;
    ent_demo::charger_attente_salle::charger_covoiturage(ent, etab, direction, &familles)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Ajoute les services à une base de démonstration déjà chargée.
fn completer(dossier: &str, url: &str) -> ExitCode {
    let (s, e) = (
        std::env::var("SCOLA_ENV").ok(),
        std::env::var("ENT_ENV").ok(),
    );
    if let Err(err) = ent_demo::exiger_base_locale(url, s.as_deref(), e.as_deref()) {
        eprintln!("{err}");
        return ExitCode::from(3);
    }
    let lu = ent_demo::Jeu::lire(Path::new(dossier))
        .map_err(|e| e.to_string())
        .and_then(|j| {
            let hooks = std::fs::read_to_string(Path::new(dossier).join("00_hooks_demo.json"))
                .map_err(|e| e.to_string())?;
            let v: serde_json::Value = serde_json::from_str(&hooks).map_err(|e| e.to_string())?;
            let champ = |n: &str| v.get(n).and_then(|x| x.as_str()).map(str::to_string);
            let etab = champ("etablissement_id").and_then(|s| s.parse().ok());
            Ok((j, etab, champ("mot_de_passe_unique")))
        });
    let (jeu, etab, mdp): (_, uuid::Uuid, _) = match lu {
        Ok((j, Some(e), Some(m))) => (j, e, m),
        Ok(_) => {
            eprintln!("00_hooks_demo.json incomplet");
            return ExitCode::from(2);
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let rt = tokio::runtime::Runtime::new().expect("runtime");
    rt.block_on(async {
        let ent = match ent_db::PgEnt::connect(url).await {
            Ok(e) => e,
            Err(_) => {
                eprintln!("connexion impossible");
                return ExitCode::from(2);
            }
        };
        match services(&ent, &jeu, etab, &mdp).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        }
    })
}

/// Charge le socle en base, après la garde « local ou labo ». Le mot de passe du jeu est lu dans `00_hooks_demo.json`.
fn charger(dossier: &str, url: &str) -> ExitCode {
    let (s, e) = (
        std::env::var("SCOLA_ENV").ok(),
        std::env::var("ENT_ENV").ok(),
    );
    if let Err(err) = ent_demo::exiger_base_locale(url, s.as_deref(), e.as_deref()) {
        eprintln!("{err}");
        return ExitCode::from(3);
    }
    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(_) => return ExitCode::from(2),
    };
    rt.block_on(async {
        let jeu = match ent_demo::Jeu::lire(Path::new(dossier)) {
            Ok(j) => j,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(2);
            }
        };
        if !ent_demo::controler(&jeu).is_empty() {
            eprintln!("jeu incohérent : lancer --verifier");
            return ExitCode::from(1);
        }
        let mdp = std::fs::read_to_string(Path::new(dossier).join("00_hooks_demo.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["mot_de_passe_unique"].as_str().map(str::to_string));
        let Some(mdp) = mdp else {
            eprintln!("00_hooks_demo.json : mot de passe du jeu introuvable");
            return ExitCode::from(2);
        };
        if let Err(e) = base_sans_autre_etablissement(url, &jeu).await {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
        let ent = match ent_db::PgEnt::connect(url).await {
            Ok(e) => e,
            Err(_) => {
                eprintln!("connexion impossible");
                return ExitCode::from(2);
            }
        };
        if ent.migrate().await.is_err() {
            eprintln!("migrations impossibles");
            return ExitCode::from(2);
        }
        match ent_demo::charger::charger_socle(&ent, &jeu, &mdp).await {
            Ok(r) => {
                println!("socle chargé : {r:?}");
                if let Some(etab) = r.etablissement {
                    match ent_demo::charger::charger_comptes_personnel(&ent, &jeu, etab).await {
                        Ok(n) => println!("comptes du personnel créés : {n}"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                }
                if let (Some(etab), Some(admin)) = (r.etablissement, r.admin) {
                    match ent_demo::charger::charger_noms_personnel(&ent, &jeu, etab, admin).await {
                        Ok(n) => println!("noms et prénoms du personnel séparés : {n}"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Les niveaux d'abord : chaque inscription d'élève se range sur le niveau de sa classe.
                    let amorceur = ent_db::Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
                    if let Err(e) = ent.ref_amorcer_niveaux(&amorceur).await {
                        eprintln!("niveaux : {e}");
                        return ExitCode::from(1);
                    }
                    match ent_demo::charger::charger_eleves(&ent, &jeu, etab, admin).await {
                        Ok(n) => println!("élèves créés et inscrits en classe : {n}"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_compta(&ent, &jeu, etab, admin).await {
                        Ok((n, sans)) => println!("comptabilité : {n} élément(s) créé(s) ; comptes sans parent dans le plan livré : {sans:?}"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_compta_donnees(&ent, &jeu, etab, admin).await {
                        Ok((f, e, b, refus)) => {
                            println!("comptabilité (données) : {f} fournisseur(s), {e} écriture(s), {b} ligne(s) de budget");
                            refus.iter().for_each(|r| println!("  refus : {r}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_achats_fournisseurs(&ent, &jeu, etab, admin).await {
                        Ok((n, refus)) => {
                            println!("factures fournisseurs déposées : {n}");
                            refus.iter().for_each(|r| println!("  refus : {r}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_sante(&ent, &jeu, etab, admin).await {
                        Ok(n) => println!("santé : {n} élément(s) créé(s) (module N-1 actif)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_enseignements(&ent, &jeu, etab, admin).await {
                        Ok((c, s)) => println!("enseignements : {c} cours, {s} service(s) de professeur"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_groupes(&ent, &jeu, etab, admin).await {
                        Ok((g, m, c)) => println!("groupes de spécialités : {g} groupe(s), {m} membre(s), {c} cours"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_edt(&ent, &jeu, etab, admin).await {
                        Ok((p, g)) => println!("emploi du temps : {p} placement(s) publié(s) ; {g} créneau(x) de groupe en attente des groupes"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_calendrier(&ent, &jeu, etab, admin).await {
                        Ok(n) => println!("calendrier : {n} événement(s) (vacances, fériés)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_seances_passees(&ent, &jeu, etab, admin, url).await {
                        Ok((p, f)) => println!("séances : {p} passée(s) créée(s) depuis la rentrée ; {f} à venir ajustée(s)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_roles_paie(&ent, &jeu, etab, admin).await {
                        Ok(n) => println!("rôle paie et RH : {n} créé(s)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_periodes_notes(&ent, &jeu, etab).await {
                        Ok(n) => println!("périodes de notes : {n} créée(s)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_paie_contrats(&ent, &jeu, etab, admin).await {
                        Ok((n, refus)) => {
                            println!("contrats de paie : {n} signé(s)");
                            refus.iter().for_each(|r| println!("  refus : {r}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_paie_bulletins(&ent, &jeu, etab, admin).await {
                        Ok((n, refus)) => {
                            println!("bulletins de paie validés : {n}");
                            refus.iter().for_each(|r| println!("  refus : {r}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger::charger_familles(&ent, &jeu, etab).await {
                        Ok((f, c, l, e)) => println!(
                            "foyers {f}, comptes famille {c}, liens {l}, comptes élèves {e}"
                        ),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Facturation des familles : après les familles, avant tout ce qui s'appuie sur les comptes de facturation
                    // (bourses déduites des factures, versements des voyages).
                    match ent_demo::charger::charger_facturation_familles(&ent, &jeu, etab, admin).await {
                        Ok(r) => {
                            println!(
                                "facturation des familles : {} article(s), {} ligne(s), {} facture(s) émise(s), {} avoir(s), {} règlement(s), {} mandat(s), {} rejet(s)",
                                r.articles, r.lignes, r.factures_emises, r.avoirs, r.reglements, r.mandats, r.rejets
                            );
                            r.refus.iter().for_each(|x| println!("  refus : {x}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Caisse de guichet : après les règlements des familles (espèces encaissées, chèques à remettre).
                    match ent_demo::charger::charger_caisse_guichet(&ent, etab, admin).await {
                        Ok((phrase, refus)) => {
                            println!("{phrase}");
                            refus.iter().for_each(|x| println!("  refus : {x}"));
                        }
                        Err(e) => eprintln!("caisse de guichet ignorée : {e}"),
                    }
                    // Jeu réduit (CI) : sans évaluations ni absences, la vie scolaire est ignorée.
                    if jeu.tables.contains_key("15_evaluations") {
                        let mut vie = match ent_demo::charger_vie::Vie::ouvrir(&ent, &jeu, etab, admin).await {
                            Ok(v) => v,
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        };
                        match ent_demo::charger_vie::charger_notes(&mut vie).await {
                            Ok((e, n)) => println!("notes : {e} évaluation(s), {n} note(s) écrite(s)"),
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        }
                        match ent_demo::charger_vie::charger_absences_retards(&mut vie).await {
                            Ok((a, r, n)) => println!(
                                "vie scolaire : {a} absence(s), {r} retard(s) créés ; {n} appel(s) fait(s)"
                            ),
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        }
                        match ent_demo::charger_vie::charger_appreciations(&mut vie).await {
                            Ok(n) => println!("appréciations T1 : {n} écrite(s)"),
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        }
                        match ent_demo::charger_vie::charger_conseils_t1(&mut vie).await {
                            Ok((c, d)) => println!("conseils de classe T1 : {c} conseil(s) créé(s), {d} décision(s) écrite(s)"),
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        }
                    } else {
                        println!("vie scolaire : fichiers absents du jeu, étape ignorée");
                    }
                    // Communication : après les familles (une annonce aux familles exige des destinataires joignables).
                    if let Err(code) = communication(&ent, &jeu, etab, admin).await {
                        return code;
                    }
                    match ent_demo::charger_modules::charger_bourses(&ent, &jeu, etab, admin).await {
                        Ok((c, d)) => println!("bourses : campagne créée {c}, {d} dossier(s) créé(s)"),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_finances_demo::charger_finances(&ent, &jeu, etab, admin).await {
                        Ok(r) => {
                            println!(
                                "comptabilité et bourses : {} mouvement(s) de relevé, caisse : {}, {} note(s) de frais, {} échéance(s)",
                                r.mouvements, r.caisse, r.notes, r.echeances
                            );
                            r.refus.iter().for_each(|x| println!("  refus : {x}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_modules::charger_examens(&ent, &jeu, etab, admin).await {
                        Ok((s, e, i)) => println!("examens : {s} session(s), {e} épreuve(s), {i} inscription(s) créées"),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_modules::charger_conseils(&ent, &jeu, etab, admin).await {
                        Ok((m, c)) => println!("conseils de classe : {m} type(s) de mention, {c} conseil(s) planifié(s)"),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Clôture du trimestre après la planification des conseils : la date d'arrêt l'interdirait ensuite.
                    match ent_demo::charger_vie::Vie::ouvrir(&ent, &jeu, etab, admin).await {
                        Ok(mut vie) => match ent_demo::charger_vie::charger_cloture_t1(&mut vie).await {
                            Ok((c, b)) => println!("clôture du 1er trimestre : {c} conseil(s) tenu(s), {b} bulletin(s) publié(s)"),
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        },
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_vie::Vie::ouvrir(&ent, &jeu, etab, admin).await {
                        Ok(mut vie) => match ent_demo::charger_vie::charger_pv_conseils(&mut vie).await {
                            Ok(n) => println!("procès-verbaux de conseil : {n} validé(s)"),
                            Err(e) => {
                                eprintln!("{e}");
                                return ExitCode::from(1);
                            }
                        },
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_vie::Vie::ouvrir(&ent, &jeu, etab, admin).await {
                        Ok(mut vie) => match ent_demo::charger_vie::charger_demandes(&mut vie).await {
                            Ok(n) => println!("demandes : démarches ouvertes, {n} demande(s) déposée(s)"),
                            Err(e) => eprintln!("  demandes de démonstration non chargées : {e}"),
                        },
                        Err(e) => eprintln!("  demandes de démonstration non chargées : {e}"),
                    }
                    match ent_demo::charger_modules::charger_cpge(&ent, &jeu, etab, admin).await {
                        Ok((e, t, c, n)) => println!("CPGE : {e} étudiant(s), {t} trinôme(s), {c} colle(s), {n} note(s)"),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_modules::charger_bts(&ent, &jeu, etab, admin).await {
                        Ok((e, c, n)) => println!("BTS : {e} étudiant(s), {c} candidat(s), {n} épreuve(s)"),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_modules::inscrire_postbac(&ent, etab, admin).await {
                        Ok(n) => println!("post-bac : {n} inscription(s) de l'année"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_modules::charger_cdi(&ent, &jeu, etab, admin).await {
                        Ok((n, x)) => println!("CDI : {n} notice(s), {x} exemplaire(s) créé(s)"),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_vie_scolaire::charger_discipline(&ent, &jeu, etab, admin).await {
                        Ok(r) => {
                            println!(
                                "discipline : {} incident(s) ({} déjà là), {} punition(s), {} procédure(s), conseil planifié : {} ({} sièges convoqués)",
                                r.incidents, r.deja_la, r.punitions, r.procedures, r.conseil_planifie, r.sieges
                            );
                            r.refus.iter().for_each(|x| println!("  refus : {x}"));
                        }
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_cdi_prets::charger_cdi_prets(&ent, &jeu, etab, admin).await {
                        Ok((n, refus)) => {
                            println!("CDI : {n} prêt(s) ouvert(s) au comptoir");
                            refus.iter().for_each(|r| println!("  refus : {r}"));
                        }
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_vie_scolaire::charger_infirmerie(&ent, &jeu, etab).await {
                        Ok(r) => {
                            println!(
                                "infirmerie : {} passage(s) ({} déjà là), {} PAI, {} contrainte(s) publiée(s)",
                                r.passages, r.deja_la, r.pai, r.contraintes
                            );
                            r.refus.iter().for_each(|x| println!("  refus : {x}"));
                        }
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    let direction = match compte_de_direction(&ent, &jeu, etab, &mdp).await {
                        Ok(d) => d,
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    };
                    match ent_demo::charger_vie_scolaire::charger_accords(&ent, etab, direction).await {
                        Ok(true) => println!("autorisations : sortie d'internat publiée"),
                        Ok(false) => println!("autorisations : déjà en place"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_stages::charger_stages(&ent, &jeu, etab, direction).await {
                        Ok(n) => println!("stages : {n} convention(s) signée(s)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_documents::charger_documents(&ent, etab, direction).await {
                        Ok((c, d, refus)) => {
                            println!("documents : {c} certificat(s) au coffre des familles, {d} signature(s) demandée(s)");
                            refus.iter().take(5).for_each(|r| println!("  refus : {r}"));
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Voyage en dernier : ses versements exigent la facturation des familles.
                    match ent_demo::charger_voyages::charger_voyages(&ent, &jeu, etab, admin).await {
                        Ok((n, v, refus)) => {
                            println!("voyages : {n} créé(s) et ouvert(s) aux inscriptions, {v} versement(s) pointé(s)");
                            refus.iter().for_each(|r| println!("  refus : {r}"));
                        }
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // École maternelle et primaire en tout dernier : ses élèves n'entrent dans aucun traitement du second degré.
                    match ent_demo::charger_premier_degre::charger_premier_degre(&ent, &jeu, etab, admin).await {
                        Ok(r) => println!(
                            "école : {} classe(s), {} élève(s), {} compte(s) famille, {} appel(s), {} page(s) de cahier, {} positionnement(s)",
                            r.classes, r.eleves, r.comptes_famille, r.appels, r.pages_cahier, r.positionnements
                        ),
                        Err(ent_demo::ErreurDemo::Lecture(f)) => println!("  fichier absent du jeu ({f}) : étape ignorée"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Nomenclature des niveaux et rattachement des classes du second degré (l'école n'a créé que les siens).
                    let amorceur = ent_db::Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
                    match ent.ref_amorcer_niveaux(&amorceur).await {
                        Ok((crees, lies)) => println!("niveaux : {crees} créé(s), {lies} classe(s) rattachée(s)"),
                        Err(e) => {
                            eprintln!("niveaux : {e}");
                            return ExitCode::from(1);
                        }
                    }
                    match services(&ent, &jeu, etab, &mdp).await {
                        Ok(()) => {}
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Après les services (cantine) et le post-bac (étudiants BTS).
                    match ent_demo::charger_modules::charger_complements_essais(&ent, &jeu, etab, admin).await {
                        Ok((n, a)) => println!("compléments d'essai : {n} inscription(s) à la cantine, {a} apprenti(s)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Après les élèves et les classes : de quoi demander à changer d'enseignement.
                    match ent_demo::charger_options::charger_options(&ent, &jeu, etab, admin).await {
                        Ok((o, l)) => println!("options : {o} offre(s), {l} élève(s) de 3e en latin"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    match ent_demo::charger_options::charger_professeurs_principaux(&ent, &jeu, etab, admin).await {
                        Ok(n) => println!("professeurs principaux : {n} classe(s) pourvue(s)"),
                        Err(e) => {
                            eprintln!("{e}");
                            return ExitCode::from(1);
                        }
                    }
                    // « À faire » : les données écrites d'un bloc doivent être rapprochées, sinon l'accueil des familles dit « Rien à faire ».
                    match ent.rapprocher_afaire(etab, chrono::Utc::now()).await {
                        Ok(_) => println!("à faire : index rapproché"),
                        Err(e) => {
                            eprintln!("à faire : {e}");
                            return ExitCode::from(1);
                        }
                    }
                    // Pilotage : le calcul que le passage de nuit fait chaque soir, pour que la démo ne s'ouvre pas sur « Pas encore calculé ».
                    match ent.pilotage_calcul_nuit_systeme(etab, domain_eleve::horloge::jour_paris()).await {
                        Ok(n) => println!("pilotage : {n} calcul(s)"),
                        Err(e) => println!("pilotage : calcul non fait ({e})"),
                    }
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        }
    })
}

/// Cahier de textes, annonces, messages, agenda, rendez-vous et menus : chaque étape affiche ses créations et ses refus.
/// Avant toute migration : la base ne doit contenir aucun autre établissement que celui du jeu (le mode labo accepte
/// n'importe quel hôte ; une base réelle en contient un autre).
async fn base_sans_autre_etablissement(url: &str, jeu: &ent_demo::Jeu) -> Result<(), String> {
    let attendu = jeu
        .tables
        .get("01_etablissement")
        .and_then(|t| {
            t.colonne("id")
                .first()
                .and_then(|v| uuid::Uuid::parse_str(v).ok())
        })
        .ok_or("01_etablissement : identifiant illisible")?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(url)
        .await
        .map_err(|_| "connexion impossible")?;
    let existe: bool = sqlx::query_scalar("SELECT to_regclass('ent_etablissement') IS NOT NULL")
        .fetch_one(&pool)
        .await
        .map_err(|_| "contrôle de la base impossible")?;
    let autres: i64 = if existe {
        sqlx::query_scalar("SELECT count(*) FROM ent_etablissement WHERE id <> $1")
            .bind(attendu)
            .fetch_one(&pool)
            .await
            .map_err(|_| "contrôle de la base impossible")?
    } else {
        0
    };
    pool.close().await;
    if autres > 0 {
        return Err("base refusée : elle contient un autre établissement que celui du jeu".into());
    }
    Ok(())
}

async fn communication(
    ent: &ent_db::PgEnt,
    jeu: &ent_demo::Jeu,
    etab: uuid::Uuid,
    admin: uuid::Uuid,
) -> Result<(), ExitCode> {
    use ent_demo::charger_communication as c;
    let rapport = |nom: &str, r: Result<c::Etape, ent_demo::ErreurDemo>| match r {
        Ok((n, refus)) => {
            println!("{nom} : {n} créé(s)");
            refus.iter().for_each(|r| println!("  refus : {r}"));
            Ok(())
        }
        Err(ent_demo::ErreurDemo::Lecture(f)) => {
            println!("{nom} : fichier absent du jeu ({f}), étape ignorée");
            Ok(())
        }
        Err(e) => {
            eprintln!("{nom} : {e}");
            Err(ExitCode::from(1))
        }
    };
    rapport("annonces", c::charger_annonces(ent, jeu, etab, admin).await)?;
    rapport("messages", c::charger_messages(ent, jeu, etab).await)?;
    rapport("agenda", c::charger_agenda(ent, jeu, etab, admin).await)?;
    rapport("rendez-vous", c::charger_rendez_vous(ent, jeu, etab).await)?;
    rapport("cahier de textes", c::charger_cahier(ent, jeu, etab).await)?;
    rapport(
        "menus de cantine",
        c::charger_menus(ent, jeu, etab, admin).await,
    )?;
    Ok(())
}
