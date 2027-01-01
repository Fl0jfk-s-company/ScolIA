//! Paliers des modules récents du jeu de démonstration (fichiers 18b à 95h du générateur), par les services métier :
//! bourses (campagne, dossiers, gestes) et CDI (localisations, notices, exemplaires).
//!
//! Les autres fichiers du jeu (examens, CPGE, conseils de classe, IA, notes de frais, régies, premier degré) sont
//! **contrôlés hors ligne** (`controler_modules`) mais pas encore écrits en base : leurs services ne sont pas tous
//! versés sur `ENT` ou demandent des droits que la démo n'a pas encore. Un fichier absent du jeu est ignoré.
//! Les identifiants du jeu ne sont jamais conservés par les services : les élèves sont retrouvés par leur numéro interne
//! (badge), comme aux autres paliers. Chaque palier est rejouable (rien n'est recréé au second passage).

use crate::{ErreurDemo, Jeu};
use ent_auth::{Action, Portee};
use ent_db::bourses_b0::{
    AccorderDossier, CreerCampagne, InstruireDossier, MotiverDossier, OuvrirDossier,
};
use ent_db::cdi::{
    CreerExemplaires, NoticeSaisie, PoserLocalisationCdi, RechercheNotices, ReglerParametresCdi,
};
use ent_db::{Droit, PgEnt, RoleSaisie};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// Crée (si besoin) un rôle de démonstration avec ces droits d'établissement et l'attribue à l'administrateur.
async fn role_demo(
    ent: &PgEnt,
    etab: Uuid,
    admin: Uuid,
    nom: &'static str,
    actions: Vec<Action>,
) -> Result<usize, ErreurDemo> {
    let roles = ent
        .list_roles_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("rôles"))?;
    let (id, cree) = match roles.iter().find(|r| r.nom == nom) {
        Some(r) => (r.id, 0),
        None => {
            let droits = actions
                .into_iter()
                .map(|action| Droit {
                    action,
                    portee: Portee::Etablissement,
                    cibles: vec![],
                })
                .collect();
            let r = ent
                .creer_role_for_actor(
                    etab,
                    admin,
                    "admin",
                    RoleSaisie {
                        nom: nom.into(),
                        description: Some("Rôle de démonstration".into()),
                        modele: None,
                        droits,
                    },
                )
                .await
                .map_err(etape("création du rôle"))?;
            (r.id, 1)
        }
    };
    // Déjà attribué : l'erreur est sans effet (rejeu).
    let _ = ent
        .attribuer_role_for_actor(etab, admin, "admin", id, admin, None)
        .await;
    Ok(cree)
}

/// Identifiant du jeu → identifiant réel des élèves (par numéro interne, utilisé comme badge).
pub(crate) async fn eleves_reels(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<BTreeMap<String, Uuid>, ErreurDemo> {
    let t = jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let (ids, badges) = (t.colonne("id"), t.colonne("numero_interne"));
    let mut m = BTreeMap::new();
    for i in 0..ids.len() {
        let trouves = ent
            .search_eleves(etab, badges[i], 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'élève"))?;
        if let Some(e) = trouves
            .iter()
            .find(|e| e.numero_badge.as_deref() == Some(badges[i]))
        {
            m.insert(ids[i].to_string(), e.id);
        }
    }
    Ok(m)
}

fn date(v: &str) -> Result<chrono::NaiveDate, ErreurDemo> {
    chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map_err(|e| ErreurDemo::Ecriture(format!("date « {v} » : {e}")))
}

/// Gestes à rejouer sur un dossier de bourse pour atteindre son statut final (le service journalise chacun).
#[derive(Debug, PartialEq, Eq)]
pub enum Geste {
    Instruire,
    Accorder,
    Refuser,
    Annuler,
}

pub fn gestes_pour(statut: &str) -> Option<Vec<Geste>> {
    match statut {
        "demande" => Some(vec![]),
        "instruction" => Some(vec![Geste::Instruire]),
        "accordee" => Some(vec![Geste::Instruire, Geste::Accorder]),
        "refusee" => Some(vec![Geste::Instruire, Geste::Refuser]),
        "annulee" => Some(vec![Geste::Annuler]),
        _ => None,
    }
}

/// Palier bourses : la campagne de l'année, puis chaque dossier avec ses gestes (instruction, accord, refus, annulation).
/// Retourne `(campagne créée ?, dossiers créés)`. Rejouable : une campagne ou un dossier existant est conservé.
pub async fn charger_bourses(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(bool, usize), ErreurDemo> {
    let (Some(camps), Some(doss)) = (
        jeu.tables.get("85_bourses_campagne"),
        jeu.tables.get("85b_bourses_dossiers"),
    ) else {
        return Ok((false, 0));
    };
    role_demo(
        ent,
        etab,
        admin,
        "Bourses (démo)",
        vec![Action::BoursesGerer],
    )
    .await?;
    let existantes = ent
        .bourses_campagnes_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("campagnes"))?;
    let (annee, libelle, ouv, clo) = (
        camps.colonne("annee_scolaire"),
        camps.colonne("libelle"),
        camps.colonne("ouverture"),
        camps.colonne("cloture_prevue"),
    );
    if annee.is_empty() {
        return Ok((false, 0));
    }
    let (campagne, cree) = match existantes.iter().find(|c| c.annee_scolaire == annee[0]) {
        Some(c) => (c.id, false),
        None => {
            let c = ent
                .bourses_campagne_creer_for_actor(
                    etab,
                    admin,
                    "admin",
                    CreerCampagne {
                        annee_scolaire: annee[0].into(),
                        libelle: libelle[0].into(),
                        ouverture: date(ouv[0])?,
                        cloture_prevue: date(clo[0])?,
                    },
                )
                .await
                .map_err(etape("campagne"))?;
            (c.id, true)
        }
    };
    let reels = eleves_reels(ent, jeu, etab).await?;
    let (eleve, statut, ech, mnt, mode, motif, refe) = (
        doss.colonne("eleve_id"),
        doss.colonne("statut"),
        doss.colonne("echelon"),
        doss.colonne("montant_annuel_centimes"),
        doss.colonne("mode_versement"),
        doss.colonne("motif"),
        doss.colonne("reference_externe"),
    );
    let deja: BTreeSet<Uuid> = ent
        .bourses_dossiers_for_actor(etab, admin, "admin", campagne, None)
        .await
        .map_err(etape("dossiers existants"))?
        .into_iter()
        .map(|d| d.eleve_id)
        .collect();
    let mut crees = 0;
    for i in 0..eleve.len() {
        let Some(&eid) = reels.get(eleve[i]) else {
            continue;
        };
        if deja.contains(&eid) {
            continue;
        }
        let gestes = gestes_pour(statut[i]).ok_or_else(|| {
            ErreurDemo::Ecriture(format!("statut de bourse inconnu : {}", statut[i]))
        })?;
        let mut d = ent
            .bourses_dossier_ouvrir_for_actor(
                etab,
                admin,
                "admin",
                OuvrirDossier {
                    campagne_id: campagne,
                    eleve_id: eid,
                    reference_externe: Some(refe[i].to_string()).filter(|r| !r.is_empty()),
                },
            )
            .await
            .map_err(etape("ouverture de dossier"))?;
        for g in gestes {
            d = match g {
                Geste::Instruire => {
                    ent.bourses_dossier_instruire_for_actor(
                        etab,
                        admin,
                        "admin",
                        d.id,
                        InstruireDossier { version: d.version },
                    )
                    .await
                }
                Geste::Accorder => {
                    let cmd = AccorderDossier {
                        version: d.version,
                        echelon: ech[i]
                            .parse()
                            .map_err(|_| ErreurDemo::Ecriture("échelon illisible".into()))?,
                        montant_annuel_centimes: mnt[i]
                            .parse()
                            .map_err(|_| ErreurDemo::Ecriture("montant illisible".into()))?,
                        mode_versement: mode[i].into(),
                    };
                    ent.bourses_dossier_accorder_for_actor(etab, admin, "admin", d.id, cmd)
                        .await
                }
                Geste::Refuser => {
                    ent.bourses_dossier_refuser_for_actor(
                        etab,
                        admin,
                        "admin",
                        d.id,
                        MotiverDossier {
                            version: d.version,
                            motif: motif[i].into(),
                            motif_code: None,
                        },
                    )
                    .await
                }
                Geste::Annuler => {
                    ent.bourses_dossier_annuler_for_actor(
                        etab,
                        admin,
                        "admin",
                        d.id,
                        MotiverDossier {
                            version: d.version,
                            motif: motif[i].into(),
                            motif_code: None,
                        },
                    )
                    .await
                }
            }
            .map_err(etape("geste sur dossier"))?;
        }
        crees += 1;
    }
    Ok((cree, crees))
}

/// Palier CDI : une localisation par genre (« Rayon roman »…), une notice par titre, ses exemplaires (autant que
/// d'ouvrages portant ce titre dans le fichier 60, tous en bon état). Les prêts, cartes et réservations ne sont pas
/// chargés ici (ils passent par le comptoir). Retourne `(notices créées, exemplaires créés)`. Rejouable.
pub async fn charger_cdi(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize), ErreurDemo> {
    let (Some(notices), Some(ouvrages)) = (
        jeu.tables.get("61b_cdi_notices"),
        jeu.tables.get("60_cdi_ouvrages"),
    ) else {
        return Ok((0, 0));
    };
    role_demo(
        ent,
        etab,
        admin,
        "CDI (démo)",
        vec![
            Action::CdiLire,
            Action::CdiParametrer,
            Action::CdiCataloguer,
            Action::CdiExemplaires,
        ],
    )
    .await?;
    // Module ouvert : sinon les élèves voient « le CDI n'est pas ouvert » sur « Mes prêts ».
    let reglage = ent
        .cdi_parametres_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("paramètres CDI"))?;
    if !reglage.actif {
        ent.cdi_parametres_regler_for_actor(
            etab,
            admin,
            "admin",
            ReglerParametresCdi {
                actif: true,
                catalogue_public: reglage.catalogue_public,
                delai_deliement_jours: reglage.delai_deliement_jours,
                mode: reglage.mode,
                version: (reglage.version > 0).then_some(reglage.version),
            },
        )
        .await
        .map_err(etape("ouverture du CDI"))?;
    }
    let locs = ent
        .cdi_localisations_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("localisations"))?;
    let mut loc_de: BTreeMap<String, Uuid> = BTreeMap::new();
    let genres: BTreeSet<&str> = notices.colonne("genre").into_iter().collect();
    for g in genres {
        let libelle = format!("Rayon {g}");
        let id = match locs.iter().find(|l| l.libelle == libelle) {
            Some(l) => l.id,
            None => {
                ent.cdi_localisation_poser_for_actor(
                    etab,
                    admin,
                    "admin",
                    PoserLocalisationCdi {
                        id: None,
                        libelle,
                        site_id: None,
                        salle_id: None,
                        actif: true,
                    },
                )
                .await
                .map_err(etape("localisation"))?
                .id
            }
        };
        loc_de.insert(g.to_string(), id);
    }
    let mut copies: BTreeMap<&str, i32> = BTreeMap::new();
    for t in ouvrages.colonne("titre") {
        *copies.entry(t).or_default() += 1;
    }
    // Catalogue existant, lu en entier par pages (la recherche textuelle normalise les titres : comparaison exacte ici).
    let mut catalogue = Vec::new();
    loop {
        let page = ent
            .cdi_notices_chercher_for_actor(
                etab,
                admin,
                "admin",
                RechercheNotices {
                    q: None,
                    nature: None,
                    avec_retirees: false,
                    limite: Some(100),
                    decalage: Some(catalogue.len() as i64),
                },
            )
            .await
            .map_err(etape("catalogue"))?;
        let n = page.len();
        catalogue.extend(page);
        if n < 100 {
            break;
        }
    }
    let (titres, genre) = (notices.colonne("titre"), notices.colonne("genre"));
    let (mut n_notices, mut n_ex) = (0, 0);
    for i in 0..titres.len() {
        let trouvees = &catalogue;
        let notice = match trouvees.iter().find(|n| n.titre == titres[i]) {
            Some(n) => n.id,
            None => {
                n_notices += 1;
                let saisie = NoticeSaisie {
                    nature: "livre".into(),
                    titre: titres[i].into(),
                    sous_titre: None,
                    serie_id: None,
                    rang_serie: None,
                    editeur: None,
                    collection: None,
                    annee: None,
                    isbn: None,
                    issn: None,
                    langue: Some("fre".into()),
                    pages: None,
                    niveau: None,
                    genre_code: Some(genre[i].into()),
                    resume: None,
                    cote: None,
                    adaptation: None,
                    avertissement: None,
                    lien_ressource: None,
                    origine: None,
                    date_parution: None,
                    auteurs: vec![],
                    sujets: vec![],
                    confirmer_doublon: false,
                    version: None,
                };
                ent.cdi_notice_creer_for_actor(etab, admin, "admin", saisie)
                    .await
                    .map_err(etape("notice"))?
                    .id
            }
        };
        let deja = ent
            .cdi_exemplaires_lister_for_actor(etab, admin, "admin", notice)
            .await
            .map_err(etape("exemplaires"))?
            .len() as i32;
        let voulus = copies.get(titres[i]).copied().unwrap_or(1);
        if voulus > deja {
            let lot = CreerExemplaires {
                notice_id: notice,
                nombre: voulus - deja,
                localisation_id: loc_de[genre[i]],
                etat: None,
                acquisition_mode: None,
                acquis_le: None,
                prix_centimes: None,
                cote: None,
                code_barres: None,
            };
            n_ex += ent
                .cdi_exemplaires_creer_for_actor(etab, admin, "admin", lot)
                .await
                .map_err(etape("création d'exemplaires"))?
                .len();
        }
    }
    Ok((n_notices, n_ex))
}

/// Heure locale de l'établissement (Europe/Paris) lue dans le jeu (`AAAA-MM-JJTHH:MM:SS`) → instant UTC.
/// Heure d'été : du dernier dimanche de mars au dernier dimanche d'octobre (à la date près, sans effet pour des horaires de jour).
pub fn local_vers_utc(v: &str) -> Result<chrono::DateTime<chrono::Utc>, ErreurDemo> {
    use chrono::{Datelike, TimeZone, Weekday};
    let n = chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M:%S")
        .map_err(|e| ErreurDemo::Ecriture(format!("horaire « {v} » : {e}")))?;
    let dernier_dimanche = |mois: u32| {
        let mut d = chrono::NaiveDate::from_ymd_opt(n.year(), mois, 31).unwrap_or_default();
        while d.weekday() != Weekday::Sun {
            d -= chrono::Duration::days(1);
        }
        d
    };
    let ete = n.date() > dernier_dimanche(3) && n.date() < dernier_dimanche(10);
    let decalage = if ete { 2 } else { 1 };
    Ok(chrono::Utc.from_utc_datetime(&(n - chrono::Duration::hours(decalage))))
}

/// Contexte commun : année du jeu, classes, matières, salles (par code).
pub(crate) struct Contexte {
    annee: Uuid,
    pub(crate) classes: BTreeMap<String, Uuid>,
    matieres: BTreeMap<String, Uuid>,
    salles: BTreeMap<String, Uuid>,
}

pub(crate) async fn contexte(ent: &PgEnt, jeu: &Jeu, etab: Uuid) -> Result<Contexte, ErreurDemo> {
    let acteur = ent_db::Acteur {
        etablissement_id: etab,
        user_id: Uuid::nil(),
        role: "admin",
    };
    let libelle = jeu
        .colonne("02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027")
        .to_string();
    let annee = ent
        .ref_annees(&acteur)
        .await
        .map_err(etape("années"))?
        .into_iter()
        .find(|a| a.libelle == libelle)
        .ok_or(ErreurDemo::Manifeste)?;
    let classes = ent
        .referentiel_classes(
            "admin",
            etab,
            Some(annee.id),
            chrono::Utc::now().date_naive(),
        )
        .await
        .map_err(etape("classes"))?
        .into_iter()
        .map(|c| (c.code, c.id))
        .collect();
    let matieres = ent
        .list_matieres(etab)
        .await
        .map_err(etape("matières"))?
        .into_iter()
        .map(|m| (m.code, m.id))
        .collect();
    let salles = ent
        .list_salles_for_actor(etab, "admin")
        .await
        .map_err(etape("salles"))?
        .into_iter()
        .map(|s| (s.code, s.id))
        .collect();
    Ok(Contexte {
        annee: annee.id,
        classes,
        matieres,
        salles,
    })
}

/// Palier examens : sessions, épreuves avec leur public (classes) et inscriptions DNB et bac. Les inscriptions « confirmée »
/// et « déposée » du jeu sont chargées « saisie » (la confirmation Cyclades est un fichier signé : déposée en séance de démo).
/// Les aménagements, placements, surveillances et certifications restent contrôlés hors ligne. Retourne
/// `(sessions, épreuves, inscriptions)` créées. Rejouable.
pub async fn charger_examens(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize, usize), ErreurDemo> {
    use ent_db::examens_ex12::{NouvelleInscription, OptionInscription};
    use ent_db::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession, Version};
    let (Some(sessions), Some(epreuves)) = (
        jeu.tables.get("80b_exa_sessions"),
        jeu.tables.get("80c_exa_epreuves"),
    ) else {
        return Ok((0, 0, 0));
    };
    role_demo(
        ent,
        etab,
        admin,
        "Examens (démo)",
        vec![Action::ExamensSessionGerer, Action::ExamensParametrer],
    )
    .await?;
    let ctx = contexte(ent, jeu, etab).await?;
    let existantes = ent
        .examens_sessions_for_actor(etab, admin, "admin", Some(ctx.annee))
        .await
        .map_err(etape("sessions"))?;
    let (mut n_s, mut n_e, mut n_i) = (0, 0, 0);
    let (sid, nat, gab, titre, du, au, regle, etat) = (
        sessions.colonne("id"),
        sessions.colonne("nature"),
        sessions.colonne("gabarit_code"),
        sessions.colonne("titre"),
        sessions.colonne("du"),
        sessions.colonne("au"),
        sessions.colonne("regle_notes"),
        sessions.colonne("etat"),
    );
    let mut reel: BTreeMap<&str, Uuid> = BTreeMap::new();
    for i in 0..sid.len() {
        let id = match existantes.iter().find(|s| s.titre == titre[i]) {
            Some(s) => s.id,
            None => {
                n_s += 1;
                ent.examens_session_creer_for_actor(
                    etab,
                    admin,
                    "admin",
                    NouvelleSession {
                        annee_id: Some(ctx.annee),
                        nature: nat[i].into(),
                        gabarit_code: Some(gab[i].to_string()).filter(|g| !g.is_empty()),
                        titre: titre[i].into(),
                        du: date(du[i])?,
                        au: date(au[i])?,
                        responsable_user_id: None,
                        regle_notes: Some(regle[i].into()),
                    },
                )
                .await
                .map_err(etape("session d'examen"))?
            }
        };
        reel.insert(sid[i], id);
    }
    let (eid_s, mat, lib, nat_e, debut, duree, anon, classes) = (
        epreuves.colonne("session_id"),
        epreuves.colonne("matiere"),
        epreuves.colonne("libelle"),
        epreuves.colonne("nature"),
        epreuves.colonne("debut"),
        epreuves.colonne("duree_minutes"),
        epreuves.colonne("anonymat"),
        epreuves.colonne("classes"),
    );
    for i in 0..eid_s.len() {
        let Some(&session) = reel.get(eid_s[i]) else {
            continue;
        };
        let detail = ent
            .examens_session_for_actor(etab, admin, "admin", session)
            .await
            .map_err(etape("détail de session"))?;
        let epreuve = match detail.epreuves.iter().find(|e| e.libelle == lib[i]) {
            Some(e) => e.id,
            None => {
                n_e += 1;
                ent.examens_epreuve_ajouter_for_actor(
                    etab,
                    admin,
                    "admin",
                    session,
                    NouvelleEpreuve {
                        matiere_id: ctx.matieres.get(mat[i]).copied(),
                        libelle: lib[i].into(),
                        nature: nat_e[i].into(),
                        debut: local_vers_utc(debut[i])?,
                        duree_minutes: duree[i]
                            .parse()
                            .map_err(|_| ErreurDemo::Ecriture("durée illisible".into()))?,
                        materiel: None,
                        anonymat: Some(anon[i] == "1"),
                    },
                )
                .await
                .map_err(etape("épreuve"))?
            }
        };
        let publics = ent
            .examens_public_for_actor(etab, admin, "admin", epreuve)
            .await
            .map_err(etape("public"))?;
        for code in classes[i].split('|').filter(|c| !c.is_empty()) {
            let Some(&classe) = ctx.classes.get(code) else {
                continue;
            };
            if publics.iter().any(|p| p.classe_id == Some(classe)) {
                continue;
            }
            ent.examens_public_ajouter_for_actor(
                etab,
                admin,
                "admin",
                epreuve,
                CiblePublic {
                    niveau_id: None,
                    classe_id: Some(classe),
                    groupe_id: None,
                    eleve_id: None,
                },
            )
            .await
            .map_err(etape("public d'épreuve"))?;
        }
    }
    // Planification des sessions « planifiée » du jeu : un refus (session passée, par exemple) est signalé sans arrêter le palier.
    for i in 0..sid.len() {
        if etat[i] != "planifiee" {
            continue;
        }
        let s = ent
            .examens_session_for_actor(etab, admin, "admin", reel[sid[i]])
            .await
            .map_err(etape("session"))?
            .session;
        if s.etat == "brouillon" {
            if let Err(e) = ent
                .examens_session_planifier_for_actor(
                    etab,
                    admin,
                    "admin",
                    s.id,
                    Version { version: s.version },
                )
                .await
            {
                eprintln!("session « {} » laissée en brouillon : {e}", titre[i]);
            }
        }
    }
    // Inscriptions DNB et bac.
    if let Some(t) = jeu.tables.get("81_exa_inscriptions") {
        let eleves = eleves_reels(ent, jeu, etab).await?;
        let deja = ent
            .examens_inscriptions_for_actor(etab, admin, "admin", Some(ctx.annee), None)
            .await
            .map_err(etape("inscriptions"))?;
        let (el, ex, serie, et, motif, opts) = (
            t.colonne("eleve_id"),
            t.colonne("examen"),
            t.colonne("serie"),
            t.colonne("etat"),
            t.colonne("motif_retrait"),
            t.colonne("options"),
        );
        for i in 0..el.len() {
            let Some(&eleve) = eleves.get(el[i]) else {
                continue;
            };
            if deja
                .iter()
                .any(|d| d.eleve_id == eleve && d.examen == ex[i])
            {
                continue;
            }
            let options = opts[i]
                .split('|')
                .filter_map(|o| o.split_once(':'))
                .map(|(nature, code)| OptionInscription {
                    nature: nature.into(),
                    code: code.into(),
                })
                .collect();
            let id = ent
                .examens_inscription_preparer_for_actor(
                    etab,
                    admin,
                    "admin",
                    NouvelleInscription {
                        eleve_id: eleve,
                        examen: ex[i].into(),
                        serie: Some(serie[i].to_string()).filter(|s| !s.is_empty()),
                        annee_id: Some(ctx.annee),
                        options,
                    },
                )
                .await
                .map_err(etape("inscription à l'examen"))?;
            match et[i] {
                "saisie" | "confirmee" | "deposee" => ent
                    .examens_inscription_saisie_declarer_for_actor(etab, admin, "admin", id)
                    .await
                    .map_err(etape("saisie déclarée"))?,
                "retiree" => ent
                    .examens_inscription_retirer_for_actor(
                        etab,
                        admin,
                        "admin",
                        id,
                        motif[i].into(),
                    )
                    .await
                    .map_err(etape("retrait"))?,
                _ => {}
            }
            n_i += 1;
        }
    }
    Ok((n_s, n_e, n_i))
}

/// Palier conseils de classe : types de mentions, puis un conseil par classe et par trimestre (président et secrétaire
/// retrouvés par leur compte du fichier 14). Un conseil refusé par les règles de dates (déjà passé, hors horaires) est signalé
/// et ignoré. Retourne `(mentions créées, conseils planifiés)`. Rejouable.
pub async fn charger_conseils(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize), ErreurDemo> {
    use ent_types::conseils::{ConseilSaisieDto, MentionTypeSaisieDto};
    let (Some(mentions), Some(seances)) = (
        jeu.tables.get("18b_conseils_mentions"),
        jeu.tables.get("18c_conseils_seances"),
    ) else {
        return Ok((0, 0));
    };
    role_demo(
        ent,
        etab,
        admin,
        "Conseils de classe (démo)",
        vec![
            Action::ConseilsParametrer,
            Action::ConseilsPlanifier,
            Action::ConseilsDeleguer,
        ],
    )
    .await?;
    let now = chrono::Utc::now();
    let existants = ent
        .lister_mentions_types_a(etab, admin, "admin")
        .await
        .map_err(etape("mentions"))?;
    let (code, lib, nat, mmin, sous, abs) = (
        mentions.colonne("code"),
        mentions.colonne("libelle"),
        mentions.colonne("nature"),
        mentions.colonne("regle_moyenne_min"),
        mentions.colonne("regle_aucune_sous"),
        mentions.colonne("regle_absences_nj_max"),
    );
    let mut n_m = 0;
    for i in 0..code.len() {
        if existants.iter().any(|m| m.code == code[i]) {
            continue;
        }
        let f = |v: &str| v.parse::<f64>().ok();
        let b = MentionTypeSaisieDto {
            code: code[i].into(),
            libelle: lib[i].into(),
            nature: nat[i].into(),
            imprimee: true,
            ordre: i as i16,
            regle_moyenne_min: f(mmin[i]),
            regle_aucune_sous: f(sous[i]),
            regle_absences_nj_max: abs[i].parse().ok(),
        };
        ent.creer_mention_type_a(etab, admin, "admin", &b, now)
            .await
            .map_err(etape("type de mention"))?;
        n_m += 1;
    }
    let ctx = contexte(ent, jeu, etab).await?;
    let acteur = ent_db::Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let periodes = ent
        .ref_periodes(&acteur, ctx.annee, None)
        .await
        .map_err(etape("périodes"))?;
    // Comptes du personnel : identifiant du jeu → utilisateur réel (connexion avec le mot de passe du jeu).
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let mut users: BTreeMap<String, Uuid> = BTreeMap::new();
    let (cl, pe, deb, fin, sa, pr, se) = (
        seances.colonne("classe"),
        seances.colonne("periode"),
        seances.colonne("debut"),
        seances.colonne("fin"),
        seances.colonne("salle"),
        seances.colonne("president_id"),
        seances.colonne("secretaire_id"),
    );
    let mut n_c = 0;
    for i in 0..cl.len() {
        let (Some(&classe), Some(periode)) = (
            ctx.classes.get(cl[i]),
            periodes.iter().find(|p| p.code == pe[i]),
        ) else {
            continue;
        };
        let existants = ent
            .lister_conseils_a(etab, admin, "admin", Some(periode.id), Some(classe))
            .await
            .map_err(etape("conseils"))?;
        if !existants.is_empty() {
            continue;
        }
        let utilisateur = |pid: &str| -> Option<(String, String)> {
            let j = cs.iter().position(|s| *s == pid)?;
            Some((cm[j].to_string(), cw[j].to_string()))
        };
        let mut ids = [Uuid::nil(); 2];
        for (k, pid) in [pr[i], se[i]].into_iter().enumerate() {
            if let Some(&u) = users.get(pid) {
                ids[k] = u;
            } else if let Some((mel, mdp)) = utilisateur(pid) {
                let u = ent
                    .login(&mel, &mdp, etab)
                    .await
                    .map_err(etape("connexion du personnel"))?
                    .user_id;
                users.insert(pid.to_string(), u);
                ids[k] = u;
            }
        }
        if ids[0].is_nil() {
            continue;
        }
        let b = ConseilSaisieDto {
            classe_id: classe,
            periode_id: periode.id,
            serie_id: None,
            debut: local_vers_utc(deb[i])?,
            fin: Some(local_vers_utc(fin[i])?),
            salle_id: ctx.salles.get(sa[i]).copied(),
            president_user_id: ids[0],
            secretaire_user_id: Some(ids[1]).filter(|u| !u.is_nil()),
        };
        match ent.planifier_conseil_a(etab, admin, "admin", &b, now).await {
            // Les professeurs sont convoqués tout de suite : ils voient leurs conseils dès le premier jour.
            Ok(c) => {
                n_c += 1;
                if let Err(e) = ent.calculer_participants_a(etab, admin, "admin", c.id, now).await {
                    eprintln!("conseil {} {} sans participants : {e}", cl[i], pe[i]);
                }
            }
            Err(e) => eprintln!("conseil {} {} non planifié : {e}", cl[i], pe[i]),
        }
    }
    Ok((n_m, n_c))
}

/// Compte de connexion d'un étudiant de BTS ou de CPGE (mot de passe unique de la démo), rattaché à sa fiche. Rejouable :
/// un compte qui ouvre déjà est laissé tel quel.
async fn compte_etudiant(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    eleve: Uuid,
    courriel: &str,
    nom: &str,
) -> Result<(), ErreurDemo> {
    let Some(mdp) = jeu
        .colonne("14_comptes", "mot_de_passe_demo")
        .first()
        .copied()
    else {
        return Ok(());
    };
    if courriel.is_empty() {
        return Ok(());
    }
    let compte = match ent.login(courriel, mdp, etab).await {
        Ok(session) => session.user_id,
        Err(_) => {
            ent.register_user(courriel, mdp, Some(nom), etab, "eleve")
                .await
                .map_err(etape("compte étudiant"))?
                .id
        }
    };
    // Un chargement interrompu entre la création du compte et son rattachement se répare au passage suivant.
    if ent
        .eleve_id_for_compte(etab, compte)
        .await
        .map_err(etape("compte étudiant"))?
        .is_some()
    {
        return Ok(());
    }
    ent.link_eleve_compte(etab, eleve, compte)
        .await
        .map_err(etape("rattachement du compte étudiant"))?;
    Ok(())
}

/// BTS (fichiers 70 à 74) : section, référentiel publié et ses épreuves, habilitations, classes, étudiants avec leur compte,
/// candidats et modes d'épreuve déduits. Rejouable. Retourne `(étudiants, candidats, épreuves)` créés.
pub async fn charger_bts(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize, usize), ErreurDemo> {
    use ent_db::postbac_bts::{
        NouveauCandidatBts, NouveauReferentiel, NouvelleClasseBts, NouvelleEpreuveBts,
        NouvelleHabilitationBts,
    };
    use ent_db::postbac_pba2::NouvelleUnite;
    let (Some(unites), Some(refs), Some(epr), Some(habs), Some(classes), Some(etuds), Some(cands)) = (
        jeu.tables.get("70_bts_unite"),
        jeu.tables.get("70b_bts_referentiel"),
        jeu.tables.get("70c_bts_epreuves"),
        jeu.tables.get("70d_bts_habilitations"),
        jeu.tables.get("71_bts_classes"),
        jeu.tables.get("72_bts_etudiants"),
        jeu.tables.get("73_bts_candidats"),
    ) else {
        return Ok((0, 0, 0));
    };
    const NOM: &str = "BTS (démo)";
    role_demo(
        ent,
        etab,
        admin,
        NOM,
        vec![
            Action::PostbacUnites,
            Action::PostbacBts,
            Action::PostbacCredits,
        ],
    )
    .await?;
    // La cheffe d'établissement tient aussi les écrans des BTS.
    let comptes = (
        jeu.colonne("14_comptes", "courriel"),
        jeu.colonne("14_comptes", "mot_de_passe_demo"),
    );
    if let Some(j) = comptes
        .0
        .iter()
        .position(|m| m.starts_with("helene.vasseur@"))
    {
        let chef = ent
            .login(comptes.0[j], comptes.1[j], etab)
            .await
            .map_err(etape("connexion direction"))?
            .user_id;
        let role = ent
            .list_roles_for_actor(etab, admin, "admin")
            .await
            .map_err(etape("rôles"))?
            .into_iter()
            .find(|r| r.nom == NOM)
            .ok_or(ErreurDemo::Manifeste)?
            .id;
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", role, chef, None)
            .await;
    }
    // Unité (section de BTS).
    let code = unites.colonne("code")[0];
    let existantes = ent
        .unite_lister(etab, admin, "admin")
        .await
        .map_err(etape("unités"))?;
    let unite = match existantes.iter().find(|u| u.code == code) {
        Some(u) => u.id,
        None => ent
            .unite_creer(
                etab,
                admin,
                "admin",
                &NouvelleUnite {
                    nature: unites.colonne("nature")[0].into(),
                    code: code.into(),
                    libelle: unites.colonne("libelle")[0].into(),
                    formation_code: None,
                    modele: None,
                    cfa_partenaire_id: None,
                    numero_declaration_activite: None,
                    du: date(unites.colonne("debut")[0])?,
                },
            )
            .await
            .map_err(etape("unité BTS"))?,
    };
    // Référentiel : créé en brouillon avec ses épreuves puis publié (il faut 120 crédits).
    let spec = refs.colonne("specialite_code")[0];
    let session: i16 = refs.colonne("premiere_session")[0]
        .parse()
        .map_err(|_| ErreurDemo::Lecture("70b_bts_referentiel".into()))?;
    let connus = ent
        .bts_referentiels(etab, admin, "admin", Some(unite))
        .await
        .map_err(etape("référentiels"))?;
    let mut epreuves = 0;
    let referentiel = match connus.iter().find(|r| r.specialite_code == spec) {
        Some(r) => r.id,
        None => {
            let id = ent
                .bts_referentiel_creer(
                    etab,
                    admin,
                    "admin",
                    &NouveauReferentiel {
                        unite_id: unite,
                        specialite_code: spec.into(),
                        libelle: refs.colonne("libelle")[0].into(),
                        arrete_reference: "Arrêté fictif (démonstration)".into(),
                        premiere_session: session,
                    },
                )
                .await
                .map_err(etape("référentiel BTS"))?;
            let col = |n: &str| epr.colonne(n);
            let (c, u, lib, coef, cred, fac, forme, nat, disc) = (
                col("code"),
                col("unite_code"),
                col("libelle"),
                col("coefficient_centiemes"),
                col("credits"),
                col("facultative"),
                col("forme_voies_ccf"),
                col("nature"),
                col("discipline"),
            );
            for i in 0..c.len() {
                let nombre = |v: &str| {
                    v.parse::<i32>()
                        .map_err(|_| ErreurDemo::Lecture("70c_bts_epreuves".into()))
                };
                ent.bts_epreuve_ajouter(
                    etab,
                    admin,
                    "admin",
                    id,
                    &NouvelleEpreuveBts {
                        code: c[i].into(),
                        unite_code: u[i].into(),
                        libelle: lib[i].into(),
                        coefficient_centiemes: nombre(coef[i])?,
                        credits: nombre(cred[i])? as i16,
                        facultative: matches!(fac[i], "1" | "true"),
                        forme_voies_ccf: forme[i].into(),
                        nature: nat[i].into(),
                        discipline: disc[i].into(),
                        annee_formation: None,
                        ordre: i as i16,
                    },
                )
                .await
                .map_err(etape("épreuve BTS"))?;
                epreuves += 1;
            }
            ent.bts_referentiel_publier(etab, admin, "admin", id)
                .await
                .map_err(etape("publication du référentiel"))?;
            id
        }
    };
    // Habilitations au contrôle en cours de formation.
    let deja = ent
        .bts_habilitations(etab, admin, "admin", Some(unite))
        .await
        .map_err(etape("habilitations"))?;
    let (voie, fond, du) = (
        habs.colonne("voie"),
        habs.colonne("fondement"),
        habs.colonne("du"),
    );
    for i in 0..voie.len() {
        if deja.iter().any(|h| h.voie == voie[i]) {
            continue;
        }
        ent.bts_habilitation_declarer(
            etab,
            admin,
            "admin",
            &NouvelleHabilitationBts {
                unite_id: unite,
                specialite_code: spec.into(),
                voie: voie[i].into(),
                fondement: fond[i].into(),
                du: date(du[i])?,
                au: None,
                arrete_objet_id: None,
            },
        )
        .await
        .map_err(etape("habilitation"))?;
    }
    // Classes de 1re et 2e année, rattachées au référentiel.
    let libelle_annee = jeu
        .colonne("02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027");
    let annee = ent
        .ref_annees(&ent_db::Acteur {
            etablissement_id: etab,
            user_id: admin,
            role: "admin",
        })
        .await
        .map_err(etape("années"))?
        .into_iter()
        .find(|a| a.libelle == libelle_annee)
        .ok_or(ErreurDemo::Manifeste)?;
    let rattachees = ent
        .bts_classes(etab, admin, "admin", Some(unite))
        .await
        .map_err(etape("classes de BTS"))?;
    let (cid, clib, cannee) = (
        classes.colonne("id"),
        classes.colonne("libelle"),
        classes.colonne("annee_formation"),
    );
    let mut classe_de: BTreeMap<&str, Uuid> = BTreeMap::new();
    let mut code_de: BTreeMap<&str, String> = BTreeMap::new();
    // Les classes existent déjà si l'emploi du temps a été chargé (voir `charger_edt`).
    let du_referentiel = ent
        .referentiel_classes(
            "admin",
            etab,
            Some(annee.id),
            chrono::Utc::now().date_naive(),
        )
        .await
        .map_err(etape("classes"))?;
    for i in 0..cid.len() {
        let rang: i16 = cannee[i]
            .parse()
            .map_err(|_| ErreurDemo::Lecture("71_bts_classes".into()))?;
        let code = format!("SIO{rang}");
        code_de.insert(cid[i], code.clone());
        if let Some(c) = rattachees.iter().find(|c| c.annee_formation == rang) {
            classe_de.insert(cid[i], c.classe_id);
            continue;
        }
        let classe_id = match du_referentiel.iter().find(|c| c.code == code) {
            Some(c) => c.id,
            None => {
                ent.referentiel_creer_classe(
                    "admin",
                    etab,
                    Some(annee.id),
                    &code,
                    Some(clib[i]),
                    Some("BTS"),
                )
                .await
                .map_err(etape("classe de BTS"))?
                .id
            }
        };
        ent.bts_classe_rattacher(
            etab,
            admin,
            "admin",
            &NouvelleClasseBts {
                unite_id: unite,
                annee_id: annee.id,
                classe_id,
                annee_formation: rang,
                referentiel_id: referentiel,
            },
        )
        .await
        .map_err(etape("rattachement de la classe de BTS"))?;
        classe_de.insert(cid[i], classe_id);
    }
    // Étudiants : fiche (badge BTS00001…), classe, compte.
    let col = |n: &str| etuds.colonne(n);
    let (eid, nom, pre, sexe, nais, cla, courriel) = (
        col("eleve_id"),
        col("nom"),
        col("prenom"),
        col("sexe"),
        col("naissance"),
        col("classe_bts_id"),
        col("courriel"),
    );
    let mut reel: BTreeMap<&str, Uuid> = BTreeMap::new();
    let mut nouveaux = 0;
    for i in 0..eid.len() {
        let badge = format!("BTS{:05}", i + 1);
        let deja = ent
            .search_eleves(etab, &badge, 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'étudiant"))?;
        let id = match deja
            .iter()
            .find(|e| e.numero_badge.as_deref() == Some(badge.as_str()))
        {
            Some(e) => e.id,
            None => {
                let e = ent
                    .create_eleve(domain_eleve::CreateEleve {
                        etablissement_id: etab,
                        nom: nom[i].into(),
                        prenom: pre[i].into(),
                        ine: None,
                        sexe: Some(sexe[i].to_string()).filter(|x| !x.is_empty()),
                        date_naissance: Some(date(nais[i])?),
                        numero_badge: Some(badge),
                        redoublant: false,
                        classe: code_de.get(cla[i]).cloned(),
                        regime: None,
                        mef: None,
                        site: None,
                        date_entree: Some(annee.date_debut),
                        date_sortie: None,
                        motif_sortie: None,
                        actor_user_id: Some(admin.to_string()),
                    })
                    .await
                    .map_err(etape("étudiant de BTS"))?;
                if let Some(&c) = classe_de.get(cla[i]) {
                    ent.referentiel_affecter_eleve_classe(
                        "admin",
                        etab,
                        c,
                        e.id,
                        Some(annee.date_debut),
                    )
                    .await
                    .map_err(etape("affectation à la classe de BTS"))?;
                }
                nouveaux += 1;
                e.id
            }
        };
        reel.insert(eid[i], id);
        compte_etudiant(
            ent,
            jeu,
            etab,
            id,
            courriel[i],
            &format!("{} {}", pre[i], nom[i]),
        )
        .await?;
    }
    // Candidats à la session, puis modes d'épreuve déduits de la voie et de l'habilitation.
    let inscrits = ent
        .bts_candidats(etab, admin, "admin", Some(referentiel), Some(session))
        .await
        .map_err(etape("candidats"))?;
    let (ce, cs, cv, cf) = (
        cands.colonne("eleve_id"),
        cands.colonne("session"),
        cands.colonne("voie"),
        cands.colonne("forme"),
    );
    let jour = date(du[0])?.max(chrono::Utc::now().date_naive());
    let mut candidats = 0;
    for i in 0..ce.len() {
        let Some(&e) = reel.get(ce[i]) else { continue };
        if inscrits.iter().any(|c| c.eleve_id == e) {
            continue;
        }
        let id = ent
            .bts_candidat_creer(
                etab,
                admin,
                "admin",
                &NouveauCandidatBts {
                    eleve_id: e,
                    referentiel_id: referentiel,
                    session: cs[i]
                        .parse()
                        .map_err(|_| ErreurDemo::Lecture("73_bts_candidats".into()))?,
                    voie: cv[i].into(),
                    forme: Some(cf[i].to_string()).filter(|x| !x.is_empty()),
                    derogation_forme_objet_id: None,
                },
            )
            .await
            .map_err(etape("candidat BTS"))?;
        ent.bts_modes_appliquer(etab, admin, "admin", id, jour)
            .await
            .map_err(etape("modes d'épreuve"))?;
        candidats += 1;
    }
    Ok((nouveaux, candidats, epreuves))
}

/// Palier CPGE : unité, convention universitaire, étudiants (fiches élèves, badge `CPGE00001`…), inscriptions
/// parallèles, trinômes, colloscope publié et notes de colles. Les attestations CVEC (documents) ne sont pas chargées.
/// Les étudiants déjà présents (badge) ne sont pas recréés ni leurs inscriptions ; trinômes, colloscope et notes ne
/// sont posés que si l'unité n'a aucun trinôme : le palier est rejouable. Retourne `(étudiants créés, trinômes, colles, notes)`.
pub async fn charger_cpge(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize, usize, usize), ErreurDemo> {
    use ent_db::postbac_pba2::NouvelleUnite;
    use ent_db::postbac_pba4::{DeclarationInscription, NouvelleColle, NouvelleConvention};
    let (Some(unites), Some(convs), Some(etuds)) = (
        jeu.tables.get("75_cpge_unite"),
        jeu.tables.get("75b_cpge_conventions"),
        jeu.tables.get("75d_cpge_etudiants"),
    ) else {
        return Ok((0, 0, 0, 0));
    };
    role_demo(
        ent,
        etab,
        admin,
        "Post-bac (démo)",
        vec![
            Action::PostbacUnites,
            Action::PostbacCpge,
            Action::PostbacCrous,
            Action::PostbacCrousSigner,
        ],
    )
    .await?;
    let ctx = contexte(ent, jeu, etab).await?;
    // Unité.
    let code = unites.colonne("code")[0];
    let existantes = ent
        .unite_lister(etab, admin, "admin")
        .await
        .map_err(etape("unités"))?;
    let unite = match existantes.iter().find(|u| u.code == code) {
        Some(u) => u.id,
        None => ent
            .unite_creer(
                etab,
                admin,
                "admin",
                &NouvelleUnite {
                    nature: unites.colonne("nature")[0].into(),
                    code: code.into(),
                    libelle: unites.colonne("libelle")[0].into(),
                    formation_code: None,
                    modele: None,
                    cfa_partenaire_id: None,
                    numero_declaration_activite: None,
                    du: date(unites.colonne("debut")[0])?,
                },
            )
            .await
            .map_err(etape("unité CPGE"))?,
    };
    // Convention.
    let conventions = ent
        .cpge_conventions(etab, admin, "admin", unite)
        .await
        .map_err(etape("conventions"))?;
    let convention = match conventions.first() {
        Some(c) => c.id,
        None => ent
            .cpge_convention_enregistrer(
                etab,
                admin,
                "admin",
                &NouvelleConvention {
                    unite_id: unite,
                    universite_libelle: convs.colonne("universite_libelle")[0].into(),
                    universite_uai: Some(convs.colonne("universite_uai")[0].to_string())
                        .filter(|u| !u.is_empty()),
                    du: date(convs.colonne("du")[0])?,
                    au: None,
                    objet_id: None,
                },
            )
            .await
            .map_err(etape("convention universitaire"))?,
    };
    // Étudiants (fiches élèves, badge CPGE00001…), puis inscriptions parallèles pour les nouveaux seulement.
    let debut_annee = jeu
        .colonne("02_annees_periodes", "debut")
        .into_iter()
        .min()
        .map(date)
        .transpose()?;
    let insc = jeu.tables.get("75e_cpge_inscriptions_paralleles");
    let (eid, nom, pre, sexe, nais) = (
        etuds.colonne("eleve_id"),
        etuds.colonne("nom"),
        etuds.colonne("prenom"),
        etuds.colonne("sexe"),
        etuds.colonne("naissance"),
    );
    let classe_de: BTreeMap<&str, &str> = jeu
        .colonne("75c_cpge_classes", "id")
        .into_iter()
        .zip(jeu.colonne("75c_cpge_classes", "libelle"))
        .collect();
    let classe_cpge = etuds.colonne("classe_cpge_id");
    let mut reel: BTreeMap<&str, Uuid> = BTreeMap::new();
    let mut nouveaux: BTreeSet<&str> = BTreeSet::new();
    for i in 0..eid.len() {
        let badge = format!("CPGE{:05}", i + 1);
        let deja = ent
            .search_eleves(etab, &badge, 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'étudiant"))?;
        if let Some(e) = deja
            .iter()
            .find(|e| e.numero_badge.as_deref() == Some(badge.as_str()))
        {
            reel.insert(eid[i], e.id);
            continue;
        }
        let cmd = domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: nom[i].into(),
            prenom: pre[i].into(),
            ine: None,
            sexe: Some(sexe[i].to_string()).filter(|x| !x.is_empty()),
            date_naissance: Some(date(nais[i])?),
            numero_badge: Some(badge),
            redoublant: false,
            classe: classe_cpge
                .get(i)
                .and_then(|c| classe_de.get(c))
                .map(|c| c.to_string()),
            regime: None,
            mef: None,
            site: None,
            date_entree: debut_annee,
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: Some(admin.to_string()),
        };
        let e = ent
            .create_eleve(cmd)
            .await
            .map_err(etape("étudiant de CPGE"))?;
        reel.insert(eid[i], e.id);
        nouveaux.insert(eid[i]);
    }
    let courriels = etuds.colonne("courriel");
    for i in 0..eid.len() {
        if let Some(&e) = reel.get(eid[i]) {
            compte_etudiant(
                ent,
                jeu,
                etab,
                e,
                courriels[i],
                &format!("{} {}", pre[i], nom[i]),
            )
            .await?;
        }
    }
    if let Some(t) = insc {
        let (el, ins, num) = (
            t.colonne("eleve_id"),
            t.colonne("inscrit_le"),
            t.colonne("numero_etudiant"),
        );
        for i in 0..el.len() {
            let (true, Some(&eleve)) = (nouveaux.contains(el[i]), reel.get(el[i])) else {
                continue;
            };
            ent.cpge_inscription_declarer(
                etab,
                admin,
                "admin",
                &DeclarationInscription {
                    eleve_id: eleve,
                    annee_id: ctx.annee,
                    convention_id: convention,
                    inscrit_le: Some(ins[i])
                        .filter(|d| !d.is_empty())
                        .map(date)
                        .transpose()?,
                    numero_etudiant: Some(num[i].to_string()).filter(|n| !n.is_empty()),
                    attestation_cvec_objet_id: None,
                },
            )
            .await
            .map_err(etape("inscription parallèle"))?;
        }
    }
    // Trinômes, colloscope et notes : seulement si l'unité n'a encore aucun trinôme (premier passage ou reprise après échec).
    let deja_trinomes = ent
        .cpge_trinomes(
            etab,
            admin,
            "admin",
            unite,
            ctx.annee,
            chrono::Utc::now().date_naive(),
        )
        .await
        .map_err(etape("trinômes existants"))?;
    let Some(colles) = jeu
        .tables
        .get("75f_cpge_colles")
        .filter(|_| deja_trinomes.is_empty())
    else {
        return Ok((nouveaux.len(), 0, 0, 0));
    };
    let (c_id, c_date, c_heure, c_mat, c_colleur, c_trinome) = (
        colles.colonne("id"),
        colles.colonne("date"),
        colles.colonne("heure"),
        colles.colonne("matiere"),
        colles.colonne("colleur_id"),
        colles.colonne("trinome"),
    );
    let mut trinomes: BTreeMap<String, Uuid> = BTreeMap::new();
    for t in c_trinome.iter() {
        if trinomes.contains_key(*t) {
            continue;
        }
        let membres: Vec<Uuid> = t.split('|').filter_map(|m| reel.get(m).copied()).collect();
        let id = ent
            .cpge_trinome_creer(
                etab,
                admin,
                "admin",
                unite,
                ctx.annee,
                trinomes.len() as i16 + 1,
                &membres,
                debut_annee.unwrap_or_default(),
            )
            .await
            .map_err(etape("trinôme"))?;
        trinomes.insert(t.to_string(), id);
    }
    // Colleurs : compte du fichier 14 → utilisateur → agent.
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    role_demo(
        ent,
        etab,
        admin,
        "Colleur CPGE (démo)",
        vec![Action::PostbacColles],
    )
    .await?;
    let role_colleur = ent
        .list_roles_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("rôles"))?
        .into_iter()
        .find(|r| r.nom == "Colleur CPGE (démo)")
        .ok_or(ErreurDemo::Manifeste)?
        .id;
    // La cheffe d'établissement aussi : sans ce rôle, la page des boursiers et de la liste CROUS n'est ouverte à personne
    // d'autre que l'administrateur.
    if let Some(j) = cm.iter().position(|m| m.starts_with("helene.vasseur@")) {
        let chef = ent
            .login(cm[j], cw[j], etab)
            .await
            .map_err(etape("connexion direction"))?
            .user_id;
        let postbac = ent
            .list_roles_for_actor(etab, admin, "admin")
            .await
            .map_err(etape("rôles"))?
            .into_iter()
            .find(|r| r.nom == "Post-bac (démo)")
            .ok_or(ErreurDemo::Manifeste)?
            .id;
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", postbac, chef, None)
            .await;
    }
    let mut agents: BTreeMap<&str, Uuid> = BTreeMap::new();
    let jour_ref = chrono::Utc::now().date_naive();
    for c in c_colleur.iter() {
        if agents.contains_key(*c) {
            continue;
        }
        let Some(j) = cs.iter().position(|s| s == c) else {
            continue;
        };
        let u = ent
            .login(cm[j], cw[j], etab)
            .await
            .map_err(etape("connexion du colleur"))?
            .user_id;
        if let Some(a) = ent
            .agent_du_compte(etab, u, jour_ref)
            .await
            .map_err(etape("agent colleur"))?
        {
            agents.insert(c, a.agent_id);
        }
        // Le colleur voit « Mes colles » et y saisit ses notes (ses colles seulement).
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", role_colleur, u, None)
            .await;
    }
    let mut nouvelles = Vec::new();
    let mut cle_vers_csv: BTreeMap<(Uuid, Uuid, chrono::DateTime<chrono::Utc>), usize> =
        BTreeMap::new();
    for i in 0..c_id.len() {
        let (Some(&tri), Some(&mat), Some(&ag)) = (
            trinomes.get(c_trinome[i]),
            ctx.matieres.get(c_mat[i]),
            agents.get(c_colleur[i]),
        ) else {
            continue;
        };
        let debut = local_vers_utc(&format!("{}T{}:00", c_date[i], c_heure[i]))?;
        cle_vers_csv.insert((tri, mat, debut), i);
        nouvelles.push(NouvelleColle {
            trinome_id: tri,
            matiere_id: mat,
            colleur_agent_id: ag,
            creneau_debut: debut,
            duree_minutes: 60,
            salle_id: None,
        });
    }
    if nouvelles.is_empty() {
        return Ok((nouveaux.len(), trinomes.len(), 0, 0));
    }
    let (du, au) = (
        c_date.iter().min().copied().unwrap_or_default(),
        c_date.iter().max().copied().unwrap_or_default(),
    );
    let colloscope = ent
        .cpge_colloscope_proposer(
            etab,
            admin,
            "admin",
            unite,
            ctx.annee,
            (date(du)?, date(au)?),
            "saisie",
            &nouvelles,
        )
        .await
        .map_err(etape("colloscope"))?;
    ent.cpge_colloscope_publier(etab, admin, "admin", colloscope)
        .await
        .map_err(etape("publication du colloscope"))?;
    // Notes : on retrouve chaque colle publiée par jour, trinôme, matière et horaire.
    let notes = jeu.tables.get("75g_cpge_colles_notes");
    let mut par_colle: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    if let Some(t) = notes {
        for (k, c) in t.colonne("colle_id").into_iter().enumerate() {
            par_colle.entry(c).or_default().push(k);
        }
    }
    let (mut n_colles, mut n_notes) = (0, 0);
    let jours: BTreeSet<&str> = c_date.iter().copied().collect();
    for j in jours {
        for v in ent
            .cpge_colles_du_jour(etab, admin, "admin", date(j)?)
            .await
            .map_err(etape("colles du jour"))?
        {
            let Some(&i) = cle_vers_csv.get(&(v.trinome_id, v.matiere_id, v.creneau_debut)) else {
                continue;
            };
            n_colles += 1;
            let (Some(t), Some(lignes)) = (notes, par_colle.get(c_id[i])) else {
                continue;
            };
            let (et, no, st) = (
                t.colonne("etudiant_id"),
                t.colonne("note"),
                t.colonne("statut"),
            );
            for &k in lignes {
                let Some(&eleve) = reel.get(et[k]) else {
                    continue;
                };
                let absent = st[k] == "absent";
                let note = if absent {
                    None
                } else {
                    no[k].parse::<f64>().ok()
                };
                ent.cpge_colle_noter(etab, admin, "admin", v.id, eleve, note, absent, None)
                    .await
                    .map_err(etape("note de colle"))?;
                n_notes += 1;
            }
        }
    }
    Ok((nouveaux.len(), trinomes.len(), n_colles, n_notes))
}

/// Contrôles hors ligne des fichiers des modules récents : clés étrangères vers le socle et règles propres à chaque
/// module (même esprit que `controler`). Un fichier absent n'est pas une anomalie.
pub fn controler_modules(jeu: &Jeu) -> Vec<String> {
    let mut a = Vec::new();
    let ids = |f: &str, c: &str| -> BTreeSet<&str> { jeu.colonne(f, c).into_iter().collect() };
    let eleves = ids("11_eleves", "id");
    let mut vers_eleves = |fichier: &str, col: &str| {
        if !jeu.tables.contains_key(fichier) {
            return;
        }
        let n = jeu
            .colonne(fichier, col)
            .into_iter()
            .filter(|v| !eleves.contains(v))
            .count();
        if n > 0 {
            a.push(format!(
                "{fichier}.{col} : {n} valeur(s) absente(s) de 11_eleves.id"
            ));
        }
    };
    for (f, c) in [
        ("81_exa_inscriptions", "eleve_id"),
        ("80d_exa_amenagements", "eleve_id"),
        ("80e_exa_placements", "eleve_id"),
        ("82_exa_certifications", "eleve_id"),
        ("85b_bourses_dossiers", "eleve_id"),
        ("85d_bourses_fonds_social", "eleve_id"),
        ("18d_conseils_delegues", "eleve_id"),
        ("18e_conseils_orientation", "eleve_id"),
        ("61f_cdi_reservations", "eleve_id"),
        ("90d_ia_brouillons_appreciation", "eleve_id"),
    ] {
        vers_eleves(f, c);
    }
    // Bourses : un dossier accordé porte échelon, montant et mode ; un refus ou une annulation, un motif.
    if let Some(t) = jeu.tables.get("85b_bourses_dossiers") {
        let (st, ec, mo, mv, mt) = (
            t.colonne("statut"),
            t.colonne("echelon"),
            t.colonne("montant_annuel_centimes"),
            t.colonne("mode_versement"),
            t.colonne("motif"),
        );
        for i in 0..st.len() {
            let accorde = st[i] == "accordee";
            if accorde != (!ec[i].is_empty() && !mo[i].is_empty() && !mv[i].is_empty()) {
                a.push(format!("85b_bourses_dossiers ligne {} : échelon, montant et mode exigés si et seulement si accordée", i + 2));
            }
            if matches!(st[i], "refusee" | "annulee") && mt[i].is_empty() {
                a.push(format!(
                    "85b_bourses_dossiers ligne {} : motif obligatoire",
                    i + 2
                ));
            }
            if gestes_pour(st[i]).is_none() {
                a.push(format!(
                    "85b_bourses_dossiers ligne {} : statut inconnu « {} »",
                    i + 2,
                    st[i]
                ));
            }
        }
    }
    // Examens : chaque épreuve appartient à une session du jeu.
    if jeu.tables.contains_key("80c_exa_epreuves") {
        let sessions = ids("80b_exa_sessions", "id");
        let n = jeu
            .colonne("80c_exa_epreuves", "session_id")
            .into_iter()
            .filter(|s| !sessions.contains(s))
            .count();
        if n > 0 {
            a.push(format!(
                "80c_exa_epreuves.session_id : {n} valeur(s) absente(s) de 80b_exa_sessions.id"
            ));
        }
    }
    // CDI : chaque exemplaire vise une notice et un ouvrage du jeu.
    if jeu.tables.contains_key("61c_cdi_exemplaires") {
        let (notices, ouvrages) = (ids("61b_cdi_notices", "id"), ids("60_cdi_ouvrages", "id"));
        let n = jeu
            .colonne("61c_cdi_exemplaires", "notice_id")
            .into_iter()
            .filter(|v| !notices.contains(v))
            .count();
        let o = jeu
            .colonne("61c_cdi_exemplaires", "ouvrage_id")
            .into_iter()
            .filter(|v| !ouvrages.contains(v))
            .count();
        if n + o > 0 {
            a.push(format!(
                "61c_cdi_exemplaires : {n} notice(s) et {o} ouvrage(s) absents du jeu"
            ));
        }
    }
    // Premier degré : chaque élève vise une classe de l'école et un foyer de l'école ou du collège-lycée.
    if jeu.tables.contains_key("95f_pd_eleves") {
        let classes = ids("95c_pd_classes", "code");
        let mut foyers = ids("95d_pd_foyers", "id");
        foyers.extend(ids("09_foyers", "id"));
        let c = jeu
            .colonne("95f_pd_eleves", "classe")
            .into_iter()
            .filter(|v| !classes.contains(v))
            .count();
        let f = jeu
            .colonne("95f_pd_eleves", "foyer_id")
            .into_iter()
            .filter(|v| !foyers.contains(v))
            .count();
        if c + f > 0 {
            a.push(format!(
                "95f_pd_eleves : {c} classe(s) et {f} foyer(s) inconnus"
            ));
        }
    }
    // Régies : le régisseur et son suppléant sont deux personnes.
    if let Some(t) = jeu.tables.get("92_regies") {
        let (r, s) = (t.colonne("regisseur_id"), t.colonne("suppleant_id"));
        if (0..r.len()).any(|i| r[i] == s[i]) {
            a.push("92_regies : le régisseur est son propre suppléant".into());
        }
    }
    a
}

/// BTS et prépas : rattache leurs classes aux niveaux post-bac et inscrit leurs étudiants pour l'année, sans quoi
/// les effectifs du pilotage et du simulateur restent à zéro. Rejouable.
pub async fn inscrire_postbac(ent: &PgEnt, etab: Uuid, admin: Uuid) -> Result<usize, ErreurDemo> {
    let amorceur = ent_db::Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
    ent.ref_amorcer_niveaux(&amorceur).await.map_err(etape("niveaux post-bac"))?;
    ent.inscrire_etudiants_postbac_systeme(etab, admin).await.map_err(etape("inscription de l'année"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Table;

    fn t(s: &str) -> Table {
        Table::lire_texte(s).unwrap()
    }

    fn jeu() -> Jeu {
        let mut j = Jeu::default();
        j.tables
            .insert("11_eleves".into(), t("id;prenom\ne1;Léa\ne2;Tom\n"));
        j.tables.insert(
            "85b_bourses_dossiers".into(),
            t("id;eleve_id;statut;echelon;montant_annuel_centimes;mode_versement;motif\nd1;e1;accordee;2;29100;famille;\nd2;e2;refusee;;;;Revenus au-dessus du plafond\n"),
        );
        j
    }

    #[test]
    fn heure_locale_vers_utc() {
        // Hiver : UTC+1 ; été : UTC+2 (juin) ; la bascule d'octobre est le dernier dimanche (2026-10-25).
        assert_eq!(
            local_vers_utc("2026-12-08T17:30:00").unwrap().to_rfc3339(),
            "2026-12-08T16:30:00+00:00"
        );
        assert_eq!(
            local_vers_utc("2027-06-25T09:00:00").unwrap().to_rfc3339(),
            "2027-06-25T07:00:00+00:00"
        );
        assert_eq!(
            local_vers_utc("2026-10-24T09:00:00").unwrap().to_rfc3339(),
            "2026-10-24T07:00:00+00:00"
        );
        assert_eq!(
            local_vers_utc("2026-10-26T09:00:00").unwrap().to_rfc3339(),
            "2026-10-26T08:00:00+00:00"
        );
        assert!(local_vers_utc("demain").is_err());
    }

    #[test]
    fn gestes_par_statut() {
        assert_eq!(gestes_pour("demande"), Some(vec![]));
        assert_eq!(
            gestes_pour("accordee"),
            Some(vec![Geste::Instruire, Geste::Accorder])
        );
        assert_eq!(gestes_pour("annulee"), Some(vec![Geste::Annuler]));
        assert_eq!(gestes_pour("inconnu"), None);
    }

    #[test]
    fn jeu_sain_sans_anomalie() {
        assert_eq!(controler_modules(&jeu()), Vec::<String>::new());
        assert_eq!(
            controler_modules(&Jeu::default()),
            Vec::<String>::new(),
            "fichiers absents ignorés"
        );
    }

    #[test]
    fn anomalies_detectees() {
        let mut j = jeu();
        j.tables.insert(
            "85b_bourses_dossiers".into(),
            t("id;eleve_id;statut;echelon;montant_annuel_centimes;mode_versement;motif\nd1;eX;accordee;;;;\nd2;e2;refusee;;;;\nd3;e1;bizarre;;;;\n"),
        );
        j.tables.insert(
            "92_regies".into(),
            t("id;regisseur_id;suppleant_id\nr1;p1;p1\n"),
        );
        let a = controler_modules(&j);
        assert!(
            a.iter().any(|l| l.contains("absente(s) de 11_eleves")),
            "{a:?}"
        );
        assert!(
            a.iter()
                .any(|l| l.contains("ligne 2") && l.contains("échelon")),
            "{a:?}"
        );
        assert!(
            a.iter()
                .any(|l| l.contains("ligne 3") && l.contains("motif")),
            "{a:?}"
        );
        assert!(a.iter().any(|l| l.contains("statut inconnu")), "{a:?}");
        assert!(a.iter().any(|l| l.contains("propre suppléant")), "{a:?}");
    }

    #[test]
    fn exemplaires_et_premier_degre() {
        let mut j = Jeu::default();
        j.tables.insert("61b_cdi_notices".into(), t("id\nn1\n"));
        j.tables.insert("60_cdi_ouvrages".into(), t("id\no1\n"));
        j.tables.insert(
            "61c_cdi_exemplaires".into(),
            t("notice_id;ouvrage_id\nn1;o1\nn2;o9\n"),
        );
        j.tables.insert("95c_pd_classes".into(), t("code\nCP\n"));
        j.tables.insert("95d_pd_foyers".into(), t("id\nf1\n"));
        j.tables.insert(
            "95f_pd_eleves".into(),
            t("classe;foyer_id\nCP;f1\nCE9;fX\n"),
        );
        let a = controler_modules(&j);
        assert!(
            a.iter().any(|l| l.contains("1 notice(s) et 1 ouvrage(s)")),
            "{a:?}"
        );
        assert!(
            a.iter().any(|l| l.contains("1 classe(s) et 1 foyer(s)")),
            "{a:?}"
        );
    }
}

/// Ce qu'un essai à la main attend et que les paliers ne posaient pas : demi-pensionnaires inscrits à la cantine,
/// documentaliste, rôle CFA et un apprenti sous contrat. Sans eux, la démo montre de faux défauts.
pub async fn charger_complements_essais(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize), ErreurDemo> {
    let Some(comptes) = jeu.tables.get("14_comptes") else {
        return Ok((0, 0));
    };
    let (sujets, courriels, mots) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let compte = |debut: &str| -> Option<usize> { sujets.iter().position(|s| s.starts_with(debut)) };
    let mut personnes = Vec::new();
    // Documentaliste (Thierry Aubry) et cheffe d'établissement (Hélène Vasseur), par leur identifiant stable du jeu.
    for sujet in ["21201591-", "fb42813c-"] {
        let i = compte(sujet).ok_or(ErreurDemo::Manifeste)?;
        personnes.push(
            ent.login(courriels[i], mots[i], etab)
                .await
                .map_err(etape("connexion du personnel"))?
                .user_id,
        );
    }
    let (documentaliste, chef) = (personnes[0], personnes[1]);
    let roles: [(&'static str, Vec<Action>, Uuid); 2] = [
        (
            "Documentaliste (démo)",
            vec![
                Action::CdiLire,
                Action::CdiPreter,
                Action::CdiCataloguer,
                Action::CdiExemplaires,
                Action::CdiParametrer,
            ],
            documentaliste,
        ),
        (
            "CFA (démo)",
            vec![
                Action::ApprentissageContrats,
                Action::ApprentissageCalendrier,
                Action::ApprentissageFinancement,
                Action::ApprentissageLivret,
                Action::ApprentissageCertifier,
                Action::ApprentissageDerogations,
                Action::InteropCfa,
            ],
            chef,
        ),
    ];
    for (nom, actions, personne) in roles {
        role_demo(ent, etab, admin, nom, actions).await?;
        let id = ent
            .list_roles_for_actor(etab, admin, "admin")
            .await
            .map_err(etape("rôles"))?
            .into_iter()
            .find(|r| r.nom == nom)
            .ok_or(ErreurDemo::Manifeste)?
            .id;
        // Déjà attribué : sans effet au rejeu.
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", id, personne, None)
            .await;
    }

    // Cantine : toutes les classes, les externes sont écartés par le service.
    let mut inscrits = 0;
    let midi = ent
        .list_repas_activites(etab)
        .await
        .map_err(etape("services de restauration"))?
        .into_iter()
        .find(|a| a.code == "MIDI");
    if let (Some(midi), Some(eleves)) = (midi, jeu.tables.get("11_eleves")) {
        let classes: BTreeSet<&str> = eleves.colonne("classe").into_iter().filter(|c| !c.is_empty()).collect();
        let semaine = [true, true, false, true, true, false, false];
        for classe in classes {
            // Classe inconnue ou déjà inscrite : le lot est simplement vide.
            if let Ok(lot) = ent
                .repas_inscrire_classe_for_actor(etab, admin, "admin", classe, midi.id, semaine, crate::charger::ent_demo_jour(), false)
                .await
            {
                inscrits += lot.inscrits;
            }
        }
    }

    // Apprenti : le premier étudiant de BTS (badge posé par le palier BTS), chez un employeur fictif.
    let mut apprentis = 0;
    if jeu.tables.contains_key("72_bts_etudiants") {
        let premier = ent
            .search_eleves(etab, "BTS00001", 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche de l'étudiant"))?
            .into_iter()
            .find(|e| e.numero_badge.as_deref() == Some("BTS00001"));
        if let Some(eleve) = premier.map(|e| e.id) {
            let jour = crate::charger::ent_demo_jour();
            let employeur = ent
                .creer_entreprise_for_actor(
                    "direction",
                    domain_eleve::CreerEntreprise {
                        etablissement_id: etab,
                        raison_sociale: "Société Fictive Numérique".into(),
                        siret: None,
                        adresse: "4 quai des Essais, 76000 Rouen".into(),
                        actor_user_id: chef,
                    },
                )
                .await;
            if let Ok(e) = employeur {
                let contrat = ent_db::postbac_pba7::NouveauContrat {
                    eleve_id: eleve,
                    source: "scolia".into(),
                    reference_source: None,
                    employeur_entreprise_id: e.id,
                    siret_execution: "12345678200002".into(),
                    diplome_code: "BTS SIO".into(),
                    rncp_code: None,
                    opco_code: None,
                    debut: jour - chrono::Duration::days(90),
                    fin: jour + chrono::Duration::days(600),
                    debut_formation: None,
                    numero_depot: Some("DEMO-2026-0001".into()),
                    etat_initial: "en_cours".into(),
                    duree_derogatoire: false,
                };
                match ent.contrat_enregistrer(etab, chef, "direction", &contrat).await {
                    Ok(_) => apprentis += 1,
                    Err(e) => eprintln!("  contrat d'apprentissage non créé : {e}"),
                }
            }
        }
    }
    Ok((inscrits, apprentis))
}
