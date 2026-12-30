//! Lot A des fonctions oubliées (`docs/socles/OUBLIS_FLORIAN_CONCEPTION.md` §1, §2, §6) : masques des boîtes à
//! téléphones, anniversaires (migration 7040) et simulateur d'effectifs (7043). Dates fixes, aucune horloge dans les
//! attentes. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::ref_commun::Acteur;
use chrono::NaiveDate;
use ent_types::anniversaires::*;
use ent_types::simulateur::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-LotA-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("lota-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

/// L'agent du compte, présent depuis 2020, avec un nom donné.
async fn agent(ent: &PgEnt, etab: Uuid, user: Uuid, prenom: &str, nom: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab).bind(user).fetch_one(ent.pool()).await.expect("agent");
    sqlx::query("UPDATE ent_personne SET nom = $3, prenom = $4 WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab).bind(user).bind(nom).bind(prenom).execute(ent.pool()).await.unwrap();
    sqlx::query("DELETE FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2")
        .bind(etab)
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, nature, employeur_type)
         VALUES ($1, $2, $3, '2020-09-01', 'aed', 'etat')",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(id).execute(ent.pool()).await.unwrap();
    id
}

async fn eleve(
    ent: &PgEnt,
    etab: Uuid,
    nom: &str,
    classe: &str,
    naissance: &str,
    precision: &str,
) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance, date_entree)
         VALUES ($1, $2, $3, 'Lou', 'actif', $4, $5::text::date, '2020-09-01')",
    )
    .bind(id).bind(etab).bind(nom).bind(classe).bind(naissance)
    .execute(ent.pool()).await.unwrap();
    if precision != "jour" {
        // La version initiale dit toujours « jour » : on pose la précision par le seul chemin de projection.
        let mut tx = ent.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_eleve SET date_naissance_precision = $2 WHERE id = $1")
            .bind(id)
            .bind(precision)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    sqlx::query(
        "INSERT INTO ent_eleve_periode (id, etablissement_id, eleve_id, kind, valeur, date_debut)
         VALUES (gen_random_uuid(), $1, $2, 'classe', $3, '2020-09-01')",
    )
    .bind(etab)
    .bind(id)
    .bind(classe)
    .execute(ent.pool())
    .await
    .unwrap();
    id
}

async fn proteger(ent: &PgEnt, etab: Uuid, eleve: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, mesures, du)
         VALUES (gen_random_uuid(), $1, $2, 'enc:v1:test', ARRAY['hors_annuaire'], '2020-01-01')",
    )
    .bind(etab).bind(eleve).execute(ent.pool()).await.unwrap();
}

fn noms(a: &AnniversairesDto) -> (Vec<String>, Vec<String>) {
    (
        a.jours
            .iter()
            .flat_map(|j| j.eleves.iter().map(|e| e.nom.clone()))
            .collect(),
        a.jours
            .iter()
            .flat_map(|j| j.personnels.iter().map(|p| p.nom.clone()))
            .collect(),
    )
}

#[tokio::test]
async fn anniversaires_29_fevrier_protege_retrait_et_perimetre() {
    let Some(ent) = connecter().await else { return };
    let ent = &ent;
    let etab = Uuid::new_v4();
    let dir = compte(ent, etab, "direction").await;
    let prof = compte(ent, etab, "prof").await;
    let parent = compte(ent, etab, "parent").await;
    let a_prof = agent(ent, etab, prof, "Nora", "Agent").await;
    eleve(ent, etab, "Bissextile", "3A", "2012-02-29", "jour").await;
    let protege = eleve(ent, etab, "Protege", "3A", "2012-02-28", "jour").await;
    proteger(ent, etab, protege).await;
    eleve(ent, etab, "Imprecis", "3A", "2012-02-28", "mois").await;
    let parti = eleve(ent, etab, "Parti", "3A", "2012-02-28", "jour").await;
    sqlx::query("UPDATE ent_eleve SET date_sortie = '2026-12-01' WHERE id = $1")
        .bind(parti)
        .execute(ent.pool())
        .await
        .unwrap();

    ent.regler_anniversaire_for_actor(
        etab,
        prof,
        "prof",
        None,
        Some(JourMoisBody { jour: 28, mois: 2 }),
    )
    .await
    .unwrap();
    let lire = |u: Uuid, r: &'static str, du: NaiveDate| async move {
        ent.anniversaires_for_actor(etab, u, r, Some(du), 1).await
    };
    let a = lire(dir, "direction", d(2027, 2, 28)).await.unwrap();
    assert_eq!(
        noms(&a),
        (vec!["Bissextile".to_string()], vec!["Agent".to_string()])
    );
    let json = serde_json::to_string(&a).unwrap();
    for interdit in ["2012", "date_naissance", "\"age\"", "naissance"] {
        assert!(!json.contains(interdit), "{interdit} dans {json}");
    }
    // Année bissextile : le 29 est fêté le 29.
    assert!(noms(&lire(dir, "direction", d(2028, 2, 28)).await.unwrap())
        .0
        .is_empty());
    assert_eq!(
        noms(&lire(dir, "direction", d(2028, 2, 29)).await.unwrap()).0,
        ["Bissextile"]
    );

    // Un professeur sans élève suivi : le personnel seulement ; la case élargit à tous les élèves.
    let vu = lire(prof, "prof", d(2027, 2, 28)).await.unwrap();
    assert_eq!(noms(&vu), (vec![], vec!["Agent".to_string()]));
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: dir,
        role: "direction",
    };
    ent.structure_parametre_definir(
        &acteur,
        "anniversaires.eleves_tout_le_personnel",
        serde_json::json!(true),
        Some(0),
    )
    .await
    .unwrap();
    assert_eq!(
        noms(&lire(prof, "prof", d(2027, 2, 28)).await.unwrap()).0,
        ["Bissextile"]
    );
    // Familles : refus.
    assert!(matches!(
        lire(parent, "parent", d(2027, 2, 28)).await.unwrap_err(),
        EntDbError::Forbidden
    ));

    // Retraits : la scolarité pour un élève, soi-même pour un agent ; un tiers non.
    assert!(matches!(
        ent.retrait_anniversaire_for_actor(etab, prof, "prof", true, parti, Some(true))
            .await
            .unwrap_err(),
        EntDbError::Forbidden
    ));
    assert!(
        ent.retrait_anniversaire_for_actor(etab, prof, "prof", false, a_prof, Some(true))
            .await
            .unwrap()
            .retire
    );
    assert!(noms(&lire(dir, "direction", d(2027, 2, 28)).await.unwrap())
        .1
        .is_empty());
    // Autre établissement : rien, et objet inconnu.
    let ailleurs = Uuid::new_v4();
    let dir_b = compte(ent, ailleurs, "direction").await;
    let b = ent
        .anniversaires_for_actor(ailleurs, dir_b, "direction", Some(d(2027, 2, 28)), 1)
        .await
        .unwrap();
    assert_eq!(noms(&b), (vec![], vec![]));
    assert!(ent
        .retrait_anniversaire_for_actor(ailleurs, dir_b, "direction", true, parti, Some(true))
        .await
        .is_err());
}

#[tokio::test]
async fn anniversaires_import_apercu_puis_confirmation_sans_annee() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let u = compte(&ent, etab, "prof").await;
    let id = agent(&ent, etab, u, "Hélène", "Durand").await;
    let mut corps = ImportAnniversairesBody {
        contenu: "Nom;Prénom;Date\nDURAND;Helene;07/11/1980\nInconnu;Jo;01/01\nDurand;Hélène;31/04"
            .into(),
        confirmer: false,
    };
    let r = ent
        .importer_anniversaires_for_actor(etab, dir, "direction", &corps)
        .await
        .unwrap();
    assert_eq!(
        (r.reconnus.len(), r.refusees.len(), r.enregistre),
        (1, 2, false)
    );
    assert_eq!(
        ent.mon_anniversaire_for_actor(etab, u, "prof")
            .await
            .unwrap()
            .jour,
        None
    );
    corps.confirmer = true;
    assert!(
        ent.importer_anniversaires_for_actor(etab, dir, "direction", &corps)
            .await
            .unwrap()
            .enregistre
    );
    let moi = ent
        .mon_anniversaire_for_actor(etab, u, "prof")
        .await
        .unwrap();
    assert_eq!((moi.jour, moi.mois), (Some(7), Some(11)));
    assert!(matches!(
        ent.regler_anniversaire_for_actor(etab, u, "prof", Some(id), None)
            .await
            .unwrap_err(),
        EntDbError::Forbidden
    ));
    // Agent parti : plus fêté.
    let jour = d(2026, 11, 7);
    assert_eq!(
        noms(
            &ent.anniversaires_for_actor(etab, dir, "direction", Some(jour), 1)
                .await
                .unwrap()
        )
        .1,
        ["Durand"]
    );
    sqlx::query("UPDATE ent_agent_engagement SET au = '2026-01-31' WHERE agent_id = $1")
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(noms(
        &ent.anniversaires_for_actor(etab, dir, "direction", Some(jour), 1)
            .await
            .unwrap()
    )
    .1
    .is_empty());
}

#[tokio::test]
async fn masques_complets_proteges_jamais_nommes_perimetre_refuse() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let prof = compte(&ent, etab, "prof").await;
    let parent = compte(&ent, etab, "parent").await;
    eleve(&ent, etab, "Arnaud", "3A", "2012-01-01", "jour").await;
    let secret = eleve(&ent, etab, "Secret", "3A", "2012-01-02", "jour").await;
    proteger(&ent, etab, secret).await;
    eleve(&ent, etab, "Zoe", "3B", "2012-01-03", "jour").await;

    let p = ent
        .masques_telephones_for_actor(etab, dir, "direction", &[])
        .await
        .unwrap();
    assert_eq!(p.modele, ent_pdf::ModeleBac::default());
    assert_eq!(
        p.classes
            .iter()
            .map(|c| c.classe.as_str())
            .collect::<Vec<_>>(),
        ["3A", "3B"]
    );
    let a = &p.classes[0];
    assert_eq!(a.non_nommes, 1);
    assert_eq!(
        a.eleves,
        [Some(("Arnaud".to_string(), "Lou".to_string())), None]
    );
    assert!(matches!(
        ent.masques_telephones_for_actor(etab, prof, "prof", &["3A".into()])
            .await
            .err()
            .unwrap(),
        EntDbError::Refus(RefusMetier::Interdit, _)
    ));
    assert!(matches!(
        ent.masques_telephones_for_actor(etab, parent, "parent", &[])
            .await
            .err()
            .unwrap(),
        EntDbError::Forbidden
    ));
    let ailleurs = Uuid::new_v4();
    let dir_b = compte(&ent, ailleurs, "direction").await;
    let b = ent
        .masques_telephones_for_actor(ailleurs, dir_b, "direction", &["3A".into()])
        .await
        .unwrap();
    assert!(b.classes.iter().all(|c| c.eleves.is_empty()));
    ent.tracer_masques_imprimes(etab, dir, "direction", &["3A".into()])
        .await
        .unwrap();
}

/// Deux années : 20 élèves en 6e l'an passé (18 montés, 2 partis), 12 nouveaux en 6e cette année.
async fn college(ent: &PgEnt, etab: Uuid, prof: Uuid) -> (Uuid, Uuid, Uuid) {
    let (an1, an2, six, cinq, classe) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    for (id, libelle, du, au, courante) in [
        (an1, "2025-2026", d(2025, 9, 1), d(2026, 8, 31), false),
        (an2, "2026-2027", d(2026, 9, 1), d(2027, 8, 31), true),
    ] {
        sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id).bind(etab).bind(libelle).bind(du).bind(au).bind(courante).execute(ent.pool()).await.unwrap();
    }
    for (id, code, ordre) in [(six, "6E", 1i16), (cinq, "5E", 2i16)] {
        sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle, ordre, cycle) VALUES ($1,$2,$3,$3,$4,3)")
            .bind(id).bind(etab).bind(code).bind(ordre).execute(ent.pool()).await.unwrap();
    }
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau_id) VALUES ($1,$2,$3,'6A','6A',$4)")
        .bind(classe).bind(etab).bind(an2).bind(six).execute(ent.pool()).await.unwrap();
    // Service sans heures propres (cas des services posés depuis la répartition) : ce sont celles de son cours qui comptent.
    let service = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id)
         VALUES ($1,$2,$3,$4,'Mathématiques',$5)",
    )
    .bind(service).bind(etab).bind(an2).bind(prof).bind(classe).execute(ent.pool()).await.unwrap();
    let posees = sqlx::query(
        "UPDATE ent_cours SET heures_hebdo = 26
          WHERE etablissement_id = $1 AND id = (SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab).bind(service).execute(ent.pool()).await.unwrap();
    assert_eq!(posees.rows_affected(), 1, "le service a son cours");
    let inscrire = |eleve: Uuid, scol: Uuid, annee: Uuid, niveau: Uuid| {
        let pool = ent.pool().clone();
        async move {
            sqlx::query(
                "INSERT INTO ent_eleve_inscription (id, etablissement_id, eleve_id, scolarisation_id, annee_id, niveau_id, etat)
                 VALUES (gen_random_uuid(),$1,$2,$3,$4,$5,'en_cours')",
            )
            .bind(etab).bind(eleve).bind(scol).bind(annee).bind(niveau).execute(&pool).await.unwrap();
        }
    };
    for i in 0..32 {
        let e = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1,$2,$3,'Lou','preinscrit')")
            .bind(e).bind(etab).bind(format!("Eleve{i}")).execute(ent.pool()).await.unwrap();
        let scol = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve_scolarisation (id, etablissement_id, eleve_id, date_entree, motif_entree) VALUES ($1,$2,$3,'2025-09-01','premiere_inscription')")
            .bind(scol).bind(etab).bind(e).execute(ent.pool()).await.unwrap();
        if i < 20 {
            inscrire(e, scol, an1, six).await;
            if i < 18 {
                inscrire(e, scol, an2, cinq).await;
            }
        } else {
            inscrire(e, scol, an2, six).await;
        }
    }
    (an2, six, cinq)
}

fn corps(s: &SimScenarioDto) -> ModifierScenarioBody {
    ModifierScenarioBody {
        version: s.resume.version,
        libelle: s.resume.libelle.clone(),
        note: s.note.clone(),
        horizon: s.resume.horizon,
        reference: s.resume.reference,
        heures_poste: s.heures_poste,
        marge_heures_pct: s.marge_heures_pct,
        niveaux: s.niveaux.clone(),
        ajustements: s.ajustements.clone(),
        budget: s.budget,
    }
}

#[tokio::test]
async fn simulateur_taux_scenario_fige_droits_et_version() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let prof = compte(&ent, etab, "prof").await;
    let secretariat = compte(&ent, etab, "administratif").await;
    let (_, six, cinq) = college(&ent, etab, prof).await;

    let s = ent
        .simulateur_creer_for_actor(
            etab,
            dir,
            "direction",
            &CreerScenarioBody {
                libelle: "Si rien ne change".into(),
                annee_id: None,
                horizon: None,
            },
        )
        .await
        .unwrap();
    assert!(s.resume.reference);
    assert_eq!(s.resume.horizon, 5);
    let n6 = s.niveaux.iter().find(|n| n.niveau_id == six).unwrap();
    assert_eq!(
        (
            n6.effectif_base,
            n6.divisions_base,
            n6.heures_base_centiemes
        ),
        (12, 1, 2600)
    );
    assert_eq!(
        (
            n6.taux_montee_bp,
            n6.taux_redoublement_bp,
            n6.entrants_annuels,
            n6.origine.as_str()
        ),
        (9000, 0, 12, "calculee")
    );
    assert_eq!(n6.niveau_suivant_id, Some(cinq));
    let n5 = s.niveaux.iter().find(|n| n.niveau_id == cinq).unwrap();
    assert_eq!((n5.effectif_base, n5.origine.as_str()), (18, "defaut"));
    assert_eq!(s.matieres.len(), 1);
    assert_eq!(s.matieres[0].matiere, "Mathématiques");
    let json = serde_json::to_string(&s).unwrap();
    assert!(
        !json.contains("Eleve1") && !json.contains("eleve_id") && !json.contains("prof_user_id"),
        "{json}"
    );

    // Le même cours, une semaine sur deux : il pèse la moitié.
    sqlx::query("UPDATE ent_cours SET semaines = 'A' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
    let quinzaine = ent
        .simulateur_creer_for_actor(
            etab,
            dir,
            "direction",
            &CreerScenarioBody {
                libelle: "Une semaine sur deux".into(),
                annee_id: None,
                horizon: None,
            },
        )
        .await
        .unwrap();
    let q6 = quinzaine
        .niveaux
        .iter()
        .find(|n| n.niveau_id == six)
        .unwrap();
    assert_eq!(q6.heures_base_centiemes, 1300);
    ent.simulateur_archiver_for_actor(etab, dir, "direction", quinzaine.resume.id)
        .await
        .unwrap();

    // La base bouge : le scénario figé ne bouge pas.
    sqlx::query("DELETE FROM ent_eleve_inscription WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
    let relu = ent
        .simulateur_scenario_for_actor(etab, dir, "direction", s.resume.id)
        .await
        .unwrap();
    assert_eq!(relu, s);

    let mut b = corps(&s);
    b.ajustements.push(SimAjustementDto {
        annee_rang: 1,
        niveau_id: six,
        genre: "eleves".into(),
        valeur: -12,
        libelle: "Moins de 6e".into(),
    });
    b.budget = Some(SimBudgetDto {
        recette_par_eleve_centimes: 100_000,
        ..SimBudgetDto::default()
    });
    let m = ent
        .simulateur_modifier_for_actor(etab, dir, "direction", s.resume.id, &b)
        .await
        .unwrap();
    assert_eq!(
        m.annees[1].niveaux[m.niveaux.iter().position(|n| n.niveau_id == six).unwrap()].effectif,
        0
    );
    assert!(m.argent_visible && m.annees[1].estimation_centimes.is_some());
    let perime = ent
        .simulateur_modifier_for_actor(etab, dir, "direction", s.resume.id, &b)
        .await
        .unwrap_err();
    assert!(matches!(perime, EntDbError::Refus(RefusMetier::Conflit, _)));
    // Boucle refusée.
    let mut boucle = corps(&m);
    for n in &mut boucle.niveaux {
        n.niveau_suivant_id = Some(if n.niveau_id == six { cinq } else { six });
    }
    assert!(matches!(
        ent.simulateur_modifier_for_actor(etab, dir, "direction", m.resume.id, &boucle)
            .await
            .unwrap_err(),
        EntDbError::Refus(RefusMetier::Invalide, _)
    ));
    let copie = ent
        .simulateur_dupliquer_for_actor(etab, dir, "direction", m.resume.id)
        .await
        .unwrap();
    assert!(!copie.resume.reference);
    assert_eq!(copie.ajustements, m.ajustements);
    let csv = ent
        .simulateur_csv_for_actor(etab, dir, "direction", m.resume.id)
        .await
        .unwrap();
    assert!(csv.contains("\"6E\"") && !csv.contains("100000"));
    let liste = ent
        .simulateur_archiver_for_actor(etab, dir, "direction", copie.resume.id)
        .await
        .unwrap();
    assert_eq!(liste.iter().filter(|s| !s.archive).count(), 1);

    for (u, r) in [(prof, "prof"), (secretariat, "administratif")] {
        assert!(
            matches!(
                ent.simulateur_scenarios_for_actor(etab, u, r)
                    .await
                    .unwrap_err(),
                EntDbError::Forbidden
            ),
            "{r}"
        );
    }
    let ailleurs = Uuid::new_v4();
    let dir_b = compte(&ent, ailleurs, "direction").await;
    assert!(matches!(
        ent.simulateur_scenario_for_actor(ailleurs, dir_b, "direction", m.resume.id)
            .await
            .unwrap_err(),
        EntDbError::Domain(domain_eleve::DomainError::NotFound)
    ));
}

#[tokio::test]
async fn simulateur_compte_les_bts_et_les_prepas_sans_les_relier_a_la_terminale() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let an = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1,$2,'2026-2027','2026-09-01','2027-08-31',true)")
        .bind(an).bind(etab).execute(ent.pool()).await.unwrap();
    let classe = |code: &'static str, niveau: &'static str| {
        let pool = ent.pool().clone();
        async move {
            sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau) VALUES (gen_random_uuid(),$1,$2,$3,$3,$4)")
                .bind(etab).bind(an).bind(code).bind(niveau).execute(&pool).await.unwrap();
        }
    };
    classe("TA", "Tle").await;
    classe("SIO2", "BTS").await;
    classe("MPSI", "CPGE").await;
    let a = crate::Acteur {
        etablissement_id: etab,
        user_id: dir,
        role: "direction",
    };
    let (_, liees) = ent.ref_amorcer_niveaux(&a).await.unwrap();
    assert_eq!(liees, 3);
    let depart = ent
        .simulateur_depart_for_actor(etab, dir, "direction", Some(an))
        .await
        .unwrap();
    assert_eq!(depart.classes_sans_niveau, 0);
    let par = |l: &str| {
        depart
            .niveaux
            .iter()
            .find(|n| n.libelle == l)
            .unwrap_or_else(|| panic!("{l} : {:?}", depart.niveaux))
    };
    assert_eq!(par("BTS 2e année").divisions_base, 1);
    assert_eq!(par("Prépa 1re année").divisions_base, 1);
    assert_eq!(par("Terminale").niveau_suivant_id, None);
    assert_eq!(par("BTS 2e année").niveau_suivant_id, None);
    // Étudiant de prépa rattaché par sa seule fiche (sans affectation) : il est inscrit, et compté une fois.
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe_id)
         SELECT gen_random_uuid(), $1, 'Prepa', 'Lou', 'actif', id FROM ent_classe WHERE etablissement_id = $1 AND code = 'MPSI'",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        ent.inscrire_etudiants_postbac_systeme(etab, dir)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.inscrire_etudiants_postbac_systeme(etab, dir)
            .await
            .unwrap(),
        0
    );
    let depart = ent
        .simulateur_depart_for_actor(etab, dir, "direction", Some(an))
        .await
        .unwrap();
    assert_eq!(
        depart
            .niveaux
            .iter()
            .find(|n| n.libelle == "Prépa 1re année")
            .unwrap()
            .effectif_base,
        1
    );
}

#[test]
fn annee_postbac_d_apres_le_code() {
    use crate::referentiel_structure::annee_postbac;
    for (c, a) in [
        ("SIO1", Some(1)),
        ("SIO2", Some(2)),
        ("MPSI", Some(1)),
        ("PSI", Some(2)),
        ("MP", Some(2)),
        ("ATS", None),
    ] {
        assert_eq!(annee_postbac(c), a, "{c}");
    }
}
