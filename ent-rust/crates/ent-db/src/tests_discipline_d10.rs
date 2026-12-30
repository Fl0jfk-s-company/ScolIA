//! Socle 13, lot D10 : vigilance et pilotage, éprouvés contre PostgreSQL (labo).
//!
//! Les règles de vigilance restent inactives tant qu'on ne les active pas ; trois punitions en quinze jours créent une
//! alerte, une seule, avec ses raisons ; l'évaluation est idempotente et ne recompte pas un fait déjà compté ; ni la
//! famille ni le professeur ne lisent l'alerte, qui ne crée aucune sanction ; un adulte suit un élève 90 jours au
//! plus ; la synthèse du conseil de classe ne donne que des comptes ; le tableau de bord masque les tuiles réservées ;
//! le pilotage est sans nom et sous secret statistique ; un incident grave appelle le rappel « Faits établissement »
//! jusqu'à ce que la direction trace le signalement. Chaque test travaille dans un **établissement supplémentaire**.

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use crate::discipline_d10::{ReglerVigilance, TracerSignalementExterne};
use crate::discipline_d2::DonnerPunitions;
use chrono::{Datelike, Duration, Utc};
use ent_discipline::{
    ClotureAlerte, DestinataireExterne, Gravite, IndicateurVigilance, LieuType, NaturePunition,
    ObjetSignalementExterne, Origine, Precision, RoleImplique, SensibiliteVigilance,
};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some(ent)
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Forbidden) | Err(EntDbError::Refus(RefusMetier::Interdit, _))
    )
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn type_carnet(ent: &PgEnt, etab: Uuid, cpe: Uuid) -> Uuid {
    ent.discipline_types_punition_for_actor(etab, cpe, "cpe")
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.nature == NaturePunition::InscriptionCarnet.code())
        .expect("type inscription au carnet")
        .id
}

async fn punir(ent: &PgEnt, etab: Uuid, cpe: Uuid, type_id: Uuid, eleve: Uuid) {
    ent.discipline_donner_punitions_for_actor(
        cpe,
        "cpe",
        DonnerPunitions {
            etablissement_id: etab,
            type_id,
            eleves: vec![(eleve, "Bavardages répétés en cours.".into())],
            motif_interne: None,
            travail: None,
            echeance: None,
            duree_minutes: None,
            incident_id: None,
            seance_id: None,
            origine: Origine::Ecran,
        },
    )
    .await
    .expect("punition");
}

#[tokio::test]
async fn d10_vigilance_alertes_suivi_synthese() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let prof = (cast.prof.user_id, "prof");
    let parent = (cast.parent_lea.user_id, "parent");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let carnet = type_carnet(&ent, etab, cpe.0).await;
    let sanctions_avant = compter(
        &ent,
        "SELECT count(*) FROM ent_dis_sanction WHERE eleve_id = $1",
        lea,
    )
    .await;

    // Inactives tant qu'on ne les active pas.
    assert!(ent
        .discipline_vigilance_regles_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .is_empty());
    for _ in 0..3 {
        punir(&ent, etab, cpe.0, carnet, lea).await;
    }
    assert_eq!(
        ent.discipline_vigilance_evaluer_systeme(etab)
            .await
            .unwrap(),
        0,
        "aucune règle active"
    );

    // Réglage : la vie scolaire ; jamais le professeur ; bornes.
    assert!(interdit(
        ent.discipline_vigilance_sensibilite_for_actor(
            etab,
            prof.0,
            prof.1,
            SensibiliteVigilance::Haute
        )
        .await
    ));
    let regles = ent
        .discipline_vigilance_sensibilite_for_actor(
            etab,
            cpe.0,
            cpe.1,
            SensibiliteVigilance::Normale,
        )
        .await
        .unwrap();
    assert_eq!(regles.len(), IndicateurVigilance::TOUS.len());
    let p = regles.iter().find(|r| r.indicateur == "punitions").unwrap();
    assert_eq!(
        (p.seuil, p.fenetre_jours, p.libelle.as_str()),
        (3, 15, "3 punitions en 15 jours")
    );
    assert!(refuse(
        ent.discipline_vigilance_regler_for_actor(
            etab,
            cpe.0,
            cpe.1,
            ReglerVigilance {
                indicateur: IndicateurVigilance::Punitions,
                seuil: 1,
                fenetre_jours: 15,
                actif: true,
            }
        )
        .await
    ));
    let r = ent
        .discipline_vigilance_regler_for_actor(
            etab,
            cpe.0,
            cpe.1,
            ReglerVigilance {
                indicateur: IndicateurVigilance::ObservationsNegatives,
                seuil: 6,
                fenetre_jours: 30,
                actif: false,
            },
        )
        .await
        .unwrap();
    assert!(!r.actif && r.sensibilite.is_none());

    // Automatisme coupé : le passage planifié ne crée aucune alerte chez cet établissement.
    ent.regler_automatisme_for_actor(
        etab,
        dir.0,
        "direction",
        "discipline.vigilance",
        &ent_types::automatismes::ReglerAutomatismeBody {
            actif: Some(false),
            params: vec![],
        },
    )
    .await
    .unwrap();
    ent.discipline_vigilance_tache().await.unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_alerte WHERE etablissement_id = $1",
            etab
        )
        .await,
        0
    );
    ent.regler_automatisme_for_actor(
        etab,
        dir.0,
        "direction",
        "discipline.vigilance",
        &ent_types::automatismes::ReglerAutomatismeBody {
            actif: Some(true),
            params: vec![],
        },
    )
    .await
    .unwrap();
    // Évaluation : une alerte pour Léa ; idempotente.
    assert_eq!(
        ent.discipline_vigilance_evaluer_systeme(etab)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.discipline_vigilance_evaluer_systeme(etab)
            .await
            .unwrap(),
        0,
        "idempotente"
    );
    assert!(
        interdit(
            ent.discipline_alertes_for_actor(etab, parent.0, parent.1, false, None)
                .await
        ),
        "jamais la famille"
    );
    assert!(interdit(
        ent.discipline_alertes_for_actor(etab, prof.0, prof.1, false, None)
            .await
    ));
    let alertes = ent
        .discipline_alertes_for_actor(etab, cpe.0, cpe.1, false, Some(lea))
        .await
        .unwrap();
    assert_eq!(alertes.len(), 1);
    let a = &alertes[0];
    assert!(
        a.eleve_nom.as_deref().is_some_and(|n| !n.is_empty()),
        "le lecteur des alertes a le nom"
    );
    let jm = format!("{}/{}", jour.day(), jour.month());
    assert_eq!(a.raisons, format!("3 punitions : {jm}, {jm}, {jm}"));
    assert_eq!(a.regle, "3 punitions en 15 jours");
    let d = ent
        .discipline_alerte_for_actor(etab, cpe.0, cpe.1, a.id)
        .await
        .unwrap();
    assert_eq!(d.faits.len(), 3);
    assert!(d
        .faits
        .iter()
        .all(|f| f.objet_type == "punition" && f.fait_le == jour));
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1 AND action = 'lecture'",
            a.id
        )
        .await,
        1
    );
    let evt = compter(
        &ent,
        "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1
                              AND type = 'discipline.vigilance_alerte'",
        a.id,
    )
    .await;
    assert_eq!(evt, 1);
    // Avis à l'adulte qui peut traiter l'alerte : un seul, sans nom ; jamais la famille.
    let avis = "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'discipline.vigilance_alerte'";
    assert_eq!(compter(&ent, avis, cpe.0).await, 1);
    assert_eq!(compter(&ent, avis, parent.0).await, 0);

    // Prise en charge et clôture par une suite fermée ; une alerte close ne se rouvre pas.
    ent.discipline_alerte_prendre_en_charge_for_actor(etab, cpe.0, cpe.1, a.id)
        .await
        .unwrap();
    ent.discipline_alerte_clore_for_actor(etab, cpe.0, cpe.1, a.id, ClotureAlerte::EntretienEleve)
        .await
        .unwrap();
    assert!(refuse(
        ent.discipline_alerte_clore_for_actor(etab, cpe.0, cpe.1, a.id, ClotureAlerte::SansSuite)
            .await
    ));
    assert!(refuse(
        ent.discipline_alerte_prendre_en_charge_for_actor(etab, cpe.0, cpe.1, a.id)
            .await
    ));
    assert!(ent
        .discipline_alertes_for_actor(etab, cpe.0, cpe.1, false, Some(lea))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.discipline_alertes_for_actor(etab, cpe.0, cpe.1, true, Some(lea))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        sqlx::query("UPDATE ent_dis_alerte SET valeur = 9 WHERE id = $1")
            .bind(a.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "figée en base"
    );
    // Un fait déjà compté ne l'est plus : une quatrième punition ne suffit pas à une nouvelle alerte.
    punir(&ent, etab, cpe.0, carnet, lea).await;
    assert_eq!(
        ent.discipline_vigilance_evaluer_systeme(etab)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_sanction WHERE eleve_id = $1",
            lea
        )
        .await,
        sanctions_avant,
        "aucune sanction"
    );

    // Suivre un élève : 90 jours au plus, une fois.
    assert!(refuse(
        ent.discipline_suivre_eleve_for_actor(etab, cpe.0, cpe.1, lea, Some(91))
            .await
    ));
    let s = ent
        .discipline_suivre_eleve_for_actor(etab, cpe.0, cpe.1, lea, None)
        .await
        .unwrap();
    assert_eq!(s.fin, jour + Duration::days(30));
    assert!(
        refuse(
            ent.discipline_suivre_eleve_for_actor(etab, cpe.0, cpe.1, lea, Some(10))
                .await
        ),
        "déjà suivi"
    );
    assert!(interdit(
        ent.discipline_suivre_eleve_for_actor(etab, parent.0, parent.1, lea, None)
            .await
    ));
    let suivis = ent
        .discipline_eleves_suivis_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert_eq!(suivis.len(), 1);
    assert_eq!(
        (suivis[0].punitions, suivis[0].dernier_fait_le),
        (4, Some(jour))
    );
    assert!(
        ent.discipline_arreter_suivi_eleve_for_actor(etab, dir.0, dir.1, s.id)
            .await
            .is_err(),
        "le sien seulement"
    );
    ent.discipline_arreter_suivi_eleve_for_actor(etab, cpe.0, cpe.1, s.id)
        .await
        .unwrap();
    assert!(ent
        .discipline_eleves_suivis_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .is_empty());

    // Synthèse du conseil de classe : des comptes, aucun texte ; jamais la famille.
    assert!(interdit(
        ent.discipline_synthese_conseil_for_actor(etab, parent.0, parent.1, lea, jour, jour)
            .await
    ));
    assert!(refuse(
        ent.discipline_synthese_conseil_for_actor(
            etab,
            cpe.0,
            cpe.1,
            lea,
            jour,
            jour - Duration::days(1)
        )
        .await
    ));
    let syn = ent
        .discipline_synthese_conseil_for_actor(
            etab,
            cpe.0,
            cpe.1,
            lea,
            jour - Duration::days(30),
            jour,
        )
        .await
        .unwrap();
    assert_eq!(syn.punitions.len(), 1);
    assert_eq!(
        (syn.punitions[0].code.as_str(), syn.punitions[0].n),
        ("inscription_carnet", 4)
    );
    assert!(syn.sanctions.is_empty());
    let json = serde_json::to_string(&syn).unwrap();
    assert!(!json.contains("Bavardages"), "aucun motif");
    assert!(compter(&ent, "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1 AND action = 'synthese_conseil'",
                    lea).await >= 1);

    // L'adulte qui suit l'élève est prévenu d'une punition de plus ; pas celui qui la donne.
    let suite = "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'discipline.suivi_fait'";
    ent.discipline_suivre_eleve_for_actor(etab, dir.0, dir.1, lea, None)
        .await
        .unwrap();
    ent.discipline_suivre_eleve_for_actor(etab, cpe.0, cpe.1, lea, None)
        .await
        .unwrap();
    punir(&ent, etab, cpe.0, carnet, lea).await;
    assert_eq!(compter(&ent, suite, dir.0).await, 1);
    assert_eq!(compter(&ent, suite, cpe.0).await, 0, "l'auteur");

    // Tableau de bord : tuiles réservées selon les droits.
    assert!(interdit(
        ent.discipline_tableau_de_bord_for_actor(etab, prof.0, prof.1)
            .await
    ));
    let t = ent
        .discipline_tableau_de_bord_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert_eq!(
        (t.jour, t.alertes_ouvertes, t.rappels_faits_etablissement),
        (jour, Some(0), None)
    );
    let t = ent
        .discipline_tableau_de_bord_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(t.alertes_ouvertes.is_some() && t.rappels_faits_etablissement.is_some());
}

#[tokio::test]
async fn d10_pilotage_sans_nom_et_faits_etablissement() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let dir = (cast.direction.user_id, "direction");
    let admin = (cast.admin.user_id, "admin");
    let cpe = (cast.cpe.user_id, "cpe");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let carnet = type_carnet(&ent, etab, cpe.0).await;

    // Rappel « Faits établissement » : un incident grave sans trace.
    let inc = ent
        .discipline_declarer_incident_for_actor(
            cpe.0,
            cpe.1,
            DeclarerIncidentD1 {
                etablissement_id: etab,
                survenu_le: Utc::now() - Duration::hours(1),
                precision: Precision::Heure,
                lieu_type: LieuType::Cour,
                lieu_texte: None,
                seance_ref: None,
                faits_internes: "Bagarre violente dans la cour, un élève blessé.".into(),
                mesures_immediates: None,
                gravite: Gravite::Immediate,
                categories: vec![],
                personnes: vec![PersonneDeclaree {
                    eleve_id: Some(tom),
                    personne_id: None,
                    externe: None,
                    role: RoleImplique::AuteurPresume,
                    anonymat_motif: None,
                }],
                origine: Origine::Ecran,
            },
        )
        .await
        .expect("incident")
        .id;
    assert!(interdit(
        ent.discipline_rappels_faits_etablissement_for_actor(etab, cpe.0, cpe.1)
            .await
    ));
    let rap = ent
        .discipline_rappels_faits_etablissement_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(rap.iter().any(|r| r.incident_id == inc));
    assert!(
        !serde_json::to_string(&rap).unwrap().contains("Bagarre"),
        "pas les faits internes"
    );

    let tracer = |le, reference: Option<&str>| TracerSignalementExterne {
        destinataire: DestinataireExterne::FaitsEtablissement,
        objet: ObjetSignalementExterne::Incident,
        objet_id: Some(inc),
        signale_le: le,
        reference: reference.map(Into::into),
    };
    assert!(interdit(
        ent.discipline_tracer_signalement_externe_for_actor(etab, cpe.0, cpe.1, tracer(jour, None))
            .await
    ));
    assert!(
        ent.discipline_tracer_signalement_externe_for_actor(
            etab,
            admin.0,
            admin.1,
            tracer(jour, None)
        )
        .await
        .is_err(),
        "profil direction"
    );
    assert!(
        refuse(
            ent.discipline_tracer_signalement_externe_for_actor(
                etab,
                dir.0,
                dir.1,
                tracer(jour + Duration::days(1), None)
            )
            .await
        ),
        "jamais dans le futur"
    );
    assert!(
        refuse(
            ent.discipline_tracer_signalement_externe_for_actor(
                etab,
                dir.0,
                dir.1,
                tracer(jour, Some("ligne\nautre"))
            )
            .await
        ),
        "une référence, pas un texte"
    );
    assert!(
        ent.discipline_tracer_signalement_externe_for_actor(
            etab,
            dir.0,
            dir.1,
            TracerSignalementExterne {
                objet_id: Some(Uuid::new_v4()),
                ..tracer(jour, None)
            }
        )
        .await
        .is_err(),
        "objet inconnu"
    );
    let s = ent
        .discipline_tracer_signalement_externe_for_actor(
            etab,
            dir.0,
            dir.1,
            tracer(jour, Some("FE-2026-118")),
        )
        .await
        .unwrap();
    assert_eq!(s.reference.as_deref(), Some("FE-2026-118"));
    assert!(
        !ent.discipline_rappels_faits_etablissement_for_actor(etab, dir.0, dir.1)
            .await
            .unwrap()
            .iter()
            .any(|r| r.incident_id == inc),
        "le rappel tombe"
    );
    assert_eq!(
        ent.discipline_signalements_externes_for_actor(etab, admin.0, admin.1, Some(inc))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        sqlx::query("UPDATE ent_dis_signalement_externe SET reference = 'x' WHERE id = $1")
            .bind(s.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "ajout seul"
    );

    // Pilotage sans nom : direction et administration ; jamais la vie scolaire.
    for _ in 0..2 {
        punir(&ent, etab, cpe.0, carnet, lea).await;
    }
    assert!(interdit(
        ent.discipline_bilan_ca_for_actor(etab, cpe.0, cpe.1, None)
            .await
    ));
    assert!(interdit(
        ent.discipline_registre_sanctions_for_actor(etab, cpe.0, cpe.1, None)
            .await
    ));
    let b = ent
        .discipline_bilan_ca_for_actor(etab, dir.0, dir.1, None)
        .await
        .unwrap();
    assert_eq!(
        b.punitions, None,
        "deux punitions : case masquée (secret statistique)"
    );
    assert_eq!(b.sanctions, Some(0), "zéro s'affiche");
    for _ in 0..3 {
        punir(&ent, etab, cpe.0, carnet, lea).await;
    }
    let b = ent
        .discipline_bilan_ca_for_actor(etab, dir.0, dir.1, None)
        .await
        .unwrap();
    // Contre-revue D10 (M4) : cinq punitions, toutes d'un seul élève, restent masquées au bilan comme aux indicateurs
    // (le total ne dit pas ce que la case cache).
    assert_eq!(
        b.punitions, None,
        "cinq punitions d'un seul élève : total masqué"
    );
    let ind = ent
        .discipline_indicateurs_for_actor(etab, admin.0, admin.1, jour - Duration::days(30), jour)
        .await
        .unwrap();
    let c = ind
        .punitions_par_nature
        .iter()
        .find(|c| c.cle == "inscription_carnet")
        .unwrap();
    assert_eq!(c.n, None, "cinq punitions d'un seul élève : case masquée");
    assert!(ind
        .incidents_par_lieu
        .iter()
        .all(|c| c.n.is_none() || c.n == Some(0)));
    assert!(refuse(
        ent.discipline_indicateurs_for_actor(etab, dir.0, dir.1, jour, jour - Duration::days(1))
            .await
    ));
    let reg = ent
        .discipline_registre_sanctions_for_actor(etab, dir.0, dir.1, None)
        .await
        .unwrap();
    assert!(!serde_json::to_string(&reg)
        .unwrap()
        .contains(&lea.to_string()));
    let h = ent
        .discipline_bilan_harcelement_for_actor(etab, dir.0, dir.1, None)
        .await
        .unwrap();
    assert_eq!((h.situations, h.transmissions), (Some(0), Some(0)));
    assert!(compter(&ent, "SELECT count(*) FROM ent_dis_journal WHERE etablissement_id = $1 AND objet_type = 'pilotage'",
                    etab).await >= 4);
}

#[tokio::test]
async fn d10_export_nominatif_des_punitions_eteint_par_defaut_et_journalise() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, jour) = (
        cast.eleve_lea_id,
        ent.aujourdhui_etablissement(etab).await.unwrap(),
    );
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let carnet = type_carnet(&ent, etab, cpe.0).await;
    punir(&ent, etab, cpe.0, carnet, lea).await;
    let export = |u: (Uuid, &'static str)| {
        ent.discipline_punitions_export_for_actor(etab, u.0, u.1, jour, jour)
    };
    assert!(interdit(export(dir).await), "aucun rôle ne l'a par défaut");
    crate::tests_paie_rh1::donner(&ent, etab, dir.0, &["discipline.exporter"]).await;
    let csv = export(dir).await.unwrap();
    assert!(csv.starts_with("\u{feff}numero;date;eleve;classe;punition;etat"));
    assert_eq!(csv.lines().count(), 2);
    assert!(!csv.contains("Bavardages"), "aucun motif");
    assert!(compter(&ent, "SELECT count(*) FROM ent_dis_journal WHERE etablissement_id = $1 AND action = 'export_nominatif'", etab)
        .await >= 1);
    // Jamais un professeur, même avec le droit.
    crate::tests_paie_rh1::donner(&ent, etab, cast.prof.user_id, &["discipline.exporter"]).await;
    assert!(interdit(export((cast.prof.user_id, "prof")).await));
}
