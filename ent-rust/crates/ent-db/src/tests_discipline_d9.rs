//! Socle 13, lot D9 : harcèlement, éprouvé contre PostgreSQL (labo).
//!
//! Un élève signale (accusé de réception neutre, débit par compte, anonymat vis-à-vis des référents) ; la direction
//! ouvre la situation avec ses référents, ses personnes et les étapes préréglées du protocole ; personne d'autre ne
//! la lit ; les faits établis ouvrent la suite due contre chaque auteur, qui bloque la clôture tant qu'elle n'est pas
//! liée ; l'éloignement est publié sans motif, devient une consigne pour le professeur et ferme la messagerie de
//! l'auteur vers la cible ; la protection qui contraint la cible exige son accord ; la famille de la cible lit les
//! mesures pour son enfant et jamais le nom de l'auteur ; la transmission est tracée ; la clôture fige la situation.
//! Chaque test travaille dans un **établissement supplémentaire**.

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use crate::discipline_d9::{OuvrirSituation, PoserEloignement, PoserProtection, Signaler};
use crate::msg_matrice::{Cible, Decision, Refus as RefusMsg};
use chrono::{Duration, Utc};
use ent_discipline::{
    CadreSignalement, DestinataireTransmission, EtapeSituation, Gravite, IssueSituation,
    LienSituation, LieuType, NatureSituation, Origine, PorteeEloignement, Precision, RoleImplique,
    RoleSituation, SourceSignalement, TypeProtection,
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

async fn compte(ent: &PgEnt, etab: Uuid, role: &str, nom: &str) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
         VALUES ($1, $2, 'x', $3, now(), now())",
    )
    .bind(user)
    .bind(format!("d9-{user}@labo.invalid"))
    .bind(nom)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, $3, now())")
        .bind(user)
        .bind(etab)
        .bind(role)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    user
}

/// Compte face élève relié à sa fiche.
async fn compte_eleve(ent: &PgEnt, etab: Uuid, eleve: Uuid, nom: &str) -> Uuid {
    let user = compte(ent, etab, "eleve", nom).await;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)
                 ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    user
}

fn signaler(recit: &str, eleve: Option<Uuid>, anonyme: bool) -> Signaler {
    Signaler {
        nature: NatureSituation::Harcelement,
        cadre: CadreSignalement::Etablissement,
        recit: recit.into(),
        eleve_id: eleve,
        anonyme,
        temoin: false,
    }
}

#[tokio::test]
async fn d9_harcelement_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let prof = (cast.prof.user_id, "prof");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let lea_u = compte_eleve(&ent, etab, lea, "Léa").await;
    let tom_u = compte_eleve(&ent, etab, tom, "Tom").await;

    // Recueil : tout compte signale ; accusé neutre ; anonymat vis-à-vis des référents ; débit par compte.
    let acc = ent
        .discipline_signaler_for_actor(etab, lea_u, "eleve",
            signaler("Des élèves se moquent de moi tous les jours à la cantine et sur un groupe de messages.", Some(lea), true))
        .await
        .expect("signalement");
    assert!(acc.numero.starts_with("SIG-") && acc.texte.contains("3018"));
    assert!(!acc.texte.contains("Tom"));
    // DI24 : la direction (référents par défaut) est prévenue, sans nom ni récit ; personne d'autre.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let avis: Vec<(uuid::Uuid, String)> = sqlx::query_as(
        "SELECT destinataire_user_id, corps FROM ent_notification WHERE etablissement_id = $1 AND kind = 'discipline.signalement_recu'",
    )
    .bind(etab)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    drop(tx);
    assert!(avis.iter().any(|(u, _)| *u == dir.0));
    assert!(avis
        .iter()
        .all(|(u, c)| *u != lea_u && *u != prof.0 && !c.contains("cantine")));
    let mes = ent
        .discipline_mes_signalements_for_actor(etab, lea_u, "eleve")
        .await
        .unwrap();
    assert_eq!(mes.len(), 1);
    let autre = compte(&ent, etab, "parent", "Parent pressé").await;
    for i in 0..5 {
        ent.discipline_signaler_for_actor(
            etab,
            autre,
            "parent",
            signaler(&format!("Signalement numéro {i}."), None, false),
        )
        .await
        .unwrap();
    }
    assert!(
        refuse(
            ent.discipline_signaler_for_actor(
                etab,
                autre,
                "parent",
                signaler("Encore un.", None, false)
            )
            .await
        ),
        "débit"
    );
    assert!(
        interdit(
            ent.discipline_signalements_for_actor(etab, cpe.0, cpe.1, false)
                .await
        ),
        "la direction par défaut"
    );
    let file = ent
        .discipline_signalements_for_actor(etab, dir.0, dir.1, false)
        .await
        .unwrap();
    let sig = file
        .iter()
        .find(|s| s.numero == acc.numero)
        .expect("dans la file");
    assert!(
        sig.anonyme && sig.signalant_nom.is_none(),
        "le nom du signalant anonyme ne sort pas"
    );
    let bidon = file
        .iter()
        .find(|s| s.recit == "Signalement numéro 0.")
        .unwrap()
        .id;
    ent.discipline_signalement_non_fonde_for_actor(etab, dir.0, dir.1, bidon, "Aucun élément.")
        .await
        .unwrap();
    assert!(refuse(
        ent.discipline_signalement_non_fonde_for_actor(etab, dir.0, dir.1, bidon, "Encore.")
            .await
    ));

    // Ouverture : la direction, avec un référent personnel ; étapes préréglées ; personne d'autre ne lit.
    let ouvrir = |referents: Vec<Uuid>| OuvrirSituation {
        signalement_id: Some(sig.id),
        source: SourceSignalement::Autre,
        nature: NatureSituation::Harcelement,
        protocole_phare: true,
        referents,
        cibles: vec![lea],
        auteurs: vec![tom],
        temoins: vec![],
    };
    assert!(interdit(
        ent.discipline_ouvrir_situation_for_actor(etab, cpe.0, cpe.1, ouvrir(vec![cpe.0]))
            .await
    ));
    assert!(
        refuse(
            ent.discipline_ouvrir_situation_for_actor(etab, dir.0, dir.1, ouvrir(vec![]))
                .await
        ),
        "référent"
    );
    assert!(
        refuse(
            ent.discipline_ouvrir_situation_for_actor(
                etab,
                dir.0,
                dir.1,
                ouvrir(vec![cast.parent_lea.user_id])
            )
            .await
        ),
        "un parent n'est pas référent"
    );
    let d = ent
        .discipline_ouvrir_situation_for_actor(etab, dir.0, dir.1, ouvrir(vec![cpe.0]))
        .await
        .expect("ouverte");
    let sit = d.situation.id;
    assert!(d.situation.numero.starts_with("SIT-"));
    assert_eq!(
        d.situation.source, "eleve",
        "la source vient du signalement"
    );
    assert_eq!(d.etapes.len(), 7);
    assert!(d.signalement.as_ref().unwrap().signalant_nom.is_none());
    assert!(
        refuse(
            ent.discipline_ouvrir_situation_for_actor(etab, dir.0, dir.1, ouvrir(vec![cpe.0]))
                .await
        ),
        "un signalement se rattache une fois"
    );
    // La CPE référente lit et agit ; le professeur, non.
    ent.discipline_situation_for_actor(etab, cpe.0, cpe.1, sit)
        .await
        .expect("référente");
    assert!(interdit(
        ent.discipline_situation_for_actor(etab, prof.0, prof.1, sit)
            .await
    ));
    assert!(ent
        .discipline_situations_for_actor(etab, prof.0, prof.1, true)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.discipline_situations_for_actor(etab, cpe.0, cpe.1, false)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1 AND action = 'lecture'",
            sit
        )
        .await
            >= 1
    );
    assert!(
        refuse(
            ent.discipline_situation_designer_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                tom,
                RoleSituation::AuteurPresume
            )
            .await
        ),
        "déjà auteur"
    );
    // CD-57 : la cible peut aussi être auteur dans un conflit réciproque.
    let reciproque = ent
        .discipline_situation_designer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            lea,
            RoleSituation::AuteurPresume,
        )
        .await
        .unwrap();
    ent.discipline_situation_retirer_personne_for_actor(etab, cpe.0, cpe.1, reciproque)
        .await
        .unwrap();
    // Un référent ne se retire pas s'il est le dernier ; un suppléant s'ajoute (CD-59).
    assert!(refuse(
        ent.discipline_situation_retirer_referent_for_actor(etab, dir.0, dir.1, sit, cpe.0)
            .await
    ));
    let cpe_b = compte(&ent, etab, "cpe", "CPE suppléante").await;
    ent.discipline_situation_ajouter_referent_for_actor(etab, dir.0, dir.1, sit, cpe_b)
        .await
        .unwrap();

    // Étapes : accueil de la cible, l'état avance ; une étape se prévoit, pas dans le passé.
    let d = ent
        .discipline_situation_faire_etape_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            EtapeSituation::AccueilCible,
            Some("Entretien avec Léa, récit recueilli une seule fois."),
        )
        .await
        .unwrap();
    assert_eq!(d.situation.etat, "evaluation");
    assert!(refuse(
        ent.discipline_situation_prevoir_etape_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            EtapeSituation::PointSuivi,
            jour - Duration::days(1)
        )
        .await
    ));
    ent.discipline_situation_prevoir_etape_for_actor(
        etab,
        cpe.0,
        cpe.1,
        sit,
        EtapeSituation::PointSuivi,
        jour + Duration::days(14),
    )
    .await
    .unwrap();

    // Éloignement : sans motif, deux élèves de la situation ; consigne au professeur ; messagerie fermée à l'auteur.
    let avant = ent
        .peut_ecrire_for_actor(etab, tom_u, "eleve", Cible::AutreEleve, lea, None, true)
        .await
        .unwrap();
    assert!(!matches!(
        avant,
        Decision::Refuse(RefusMsg::DestinataireExclu)
    ));
    assert!(
        refuse(
            ent.discipline_poser_eloignement_for_actor(
                etab,
                cpe.0,
                cpe.1,
                PoserEloignement {
                    situation_id: sit,
                    eleve_x: tom,
                    eleve_y: tom,
                    portee: PorteeEloignement::Classe,
                    debut: jour,
                    fin: None,
                }
            )
            .await
        ),
        "deux élèves différents"
    );
    let el = ent
        .discipline_poser_eloignement_for_actor(
            etab,
            cpe.0,
            cpe.1,
            PoserEloignement {
                situation_id: sit,
                eleve_x: tom,
                eleve_y: lea,
                portee: PorteeEloignement::Classe,
                debut: jour,
                fin: None,
            },
        )
        .await
        .expect("éloignement");
    assert!(el.eleve_a_id < el.eleve_b_id);
    assert!(
        refuse(
            ent.discipline_poser_eloignement_for_actor(
                etab,
                cpe.0,
                cpe.1,
                PoserEloignement {
                    situation_id: sit,
                    eleve_x: lea,
                    eleve_y: tom,
                    portee: PorteeEloignement::Classe,
                    debut: jour,
                    fin: None,
                }
            )
            .await
        ),
        "déjà posé"
    );
    ent.discipline_poser_eloignement_for_actor(
        etab,
        cpe.0,
        cpe.1,
        PoserEloignement {
            situation_id: sit,
            eleve_x: lea,
            eleve_y: tom,
            portee: PorteeEloignement::Messagerie,
            debut: jour,
            fin: None,
        },
    )
    .await
    .unwrap();
    let ev: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.eloignement_pose'",
    )
    .bind(el.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        ev.get("situation_id").is_none() && ev.get("motif").is_none(),
        "publié sans motif : {ev}"
    );
    let consignes = ent
        .discipline_consignes_eleve_for_actor(etab, cpe.0, cpe.1, lea)
        .await
        .unwrap();
    assert_eq!(
        consignes.len(),
        1,
        "la portée seulement numérique n'est pas une consigne de placement"
    );
    assert!(consignes[0].texte.contains("ne pas placer") && !consignes[0].texte.contains("harc"));
    let apres = ent
        .peut_ecrire_for_actor(etab, tom_u, "eleve", Cible::AutreEleve, lea, None, true)
        .await
        .unwrap();
    assert!(
        matches!(apres, Decision::Refuse(RefusMsg::DestinataireExclu)),
        "R-DS39 : {apres:?}"
    );

    // Protection : une mesure qui contraint la cible exige son accord ; elle concerne une cible.
    let protection = |t, eleve, accord| PoserProtection {
        situation_id: sit,
        eleve_id: eleve,
        type_mesure: t,
        precision: Some("Récréations au CDI si elle le souhaite.".into()),
        responsable_user_id: cpe.0,
        accord_recueilli_le: accord,
        debut: jour,
        fin: None,
    };
    assert!(
        refuse(
            ent.discipline_poser_protection_for_actor(
                etab,
                cpe.0,
                cpe.1,
                protection(TypeProtection::AmenagementHoraires, lea, None)
            )
            .await
        ),
        "R-DS38"
    );
    assert!(
        refuse(
            ent.discipline_poser_protection_for_actor(
                etab,
                cpe.0,
                cpe.1,
                protection(TypeProtection::AdulteReferent, tom, None)
            )
            .await
        ),
        "pas une cible"
    );
    ent.discipline_poser_protection_for_actor(
        etab,
        cpe.0,
        cpe.1,
        protection(TypeProtection::LieuRefuge, lea, None),
    )
    .await
    .unwrap();
    ent.discipline_poser_protection_for_actor(
        etab,
        cpe.0,
        cpe.1,
        protection(TypeProtection::AmenagementHoraires, lea, Some(jour)),
    )
    .await
    .unwrap();

    // Famille de la cible : rien avant l'information ; puis ses mesures, jamais le nom de l'auteur.
    let parent_lea = (cast.parent_lea.user_id, "parent");
    assert!(ent
        .discipline_situations_famille_for_actor(etab, parent_lea.0, parent_lea.1, lea)
        .await
        .unwrap()
        .is_empty());
    let info = ent
        .discipline_informer_famille_cible_for_actor(etab, cpe.0, cpe.1, sit, lea)
        .await
        .unwrap();
    assert!(info.texte.contains("Lieu refuge") && !info.texte.contains("Tom"));
    let vue = ent
        .discipline_situations_famille_for_actor(etab, parent_lea.0, parent_lea.1, lea)
        .await
        .unwrap();
    assert_eq!(vue.len(), 1);
    assert_eq!(vue[0].mesures.len(), 2);
    let json = serde_json::to_string(&vue).unwrap();
    assert!(
        !json.contains(&tom.to_string()) && !json.contains("Tom"),
        "{json}"
    );
    let parent_tom = (cast.parent_tom.user_id, "parent");
    let r = ent
        .discipline_situations_famille_for_actor(etab, parent_tom.0, parent_tom.1, tom)
        .await;
    assert!(
        matches!(&r, Err(EntDbError::Forbidden)) || r.unwrap().is_empty(),
        "la famille de l'auteur ne lit rien ici"
    );

    // Faits établis : la suite contre Tom est due et bloque la clôture « résolue ».
    assert!(refuse(
        ent.discipline_situation_faits_etablis_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            jour + Duration::days(1)
        )
        .await
    ));
    let d = ent
        .discipline_situation_faits_etablis_for_actor(etab, cpe.0, cpe.1, sit, jour)
        .await
        .unwrap();
    assert_eq!(d.suites_dues, vec![tom]);
    assert!(
        refuse(
            ent.discipline_situation_faits_etablis_for_actor(etab, cpe.0, cpe.1, sit, jour)
                .await
        ),
        "une fois"
    );
    assert!(
        refuse(
            ent.discipline_clore_situation_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                IssueSituation::Resolue,
                "Situation apaisée.",
                jour + Duration::days(30)
            )
            .await
        ),
        "suite due"
    );
    assert!(
        refuse(
            ent.discipline_clore_situation_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                IssueSituation::NonConfirmee,
                "Rien.",
                jour + Duration::days(30)
            )
            .await
        ),
        "faits établis"
    );
    let inc = ent
        .discipline_declarer_incident_for_actor(
            cpe.0,
            cpe.1,
            DeclarerIncidentD1 {
                etablissement_id: etab,
                survenu_le: Utc::now() - Duration::hours(2),
                precision: Precision::Heure,
                lieu_type: LieuType::Cour,
                lieu_texte: None,
                seance_ref: None,
                faits_internes: "Moqueries répétées envers une camarade à la cantine et en ligne."
                    .into(),
                mesures_immediates: None,
                gravite: Gravite::Ordinaire,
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
    assert!(
        refuse(
            ent.discipline_situation_lier_suite_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                LienSituation::Incident,
                inc,
                lea
            )
            .await
        ),
        "Léa n'est pas auteur"
    );
    // Contre-revue D9 (M2) : un incident où Tom n'est que témoin n'est pas une suite contre lui.
    let inc_temoin = ent
        .discipline_declarer_incident_for_actor(
            cpe.0,
            cpe.1,
            DeclarerIncidentD1 {
                etablissement_id: etab,
                survenu_le: Utc::now() - Duration::hours(3),
                precision: Precision::Heure,
                lieu_type: LieuType::Cour,
                lieu_texte: None,
                seance_ref: None,
                faits_internes: "Bousculade dans la cour, plusieurs élèves présents.".into(),
                mesures_immediates: None,
                gravite: Gravite::Ordinaire,
                categories: vec![],
                personnes: vec![PersonneDeclaree {
                    eleve_id: Some(tom),
                    personne_id: None,
                    externe: None,
                    role: RoleImplique::Temoin,
                    anonymat_motif: None,
                }],
                origine: Origine::Ecran,
            },
        )
        .await
        .expect("incident témoin")
        .id;
    assert!(
        refuse(
            ent.discipline_situation_lier_suite_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                LienSituation::Incident,
                inc_temoin,
                tom
            )
            .await
        ),
        "Tom n'y est que témoin : la suite reste due"
    );
    let d = ent
        .discipline_situation_lier_suite_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            LienSituation::Incident,
            inc,
            tom,
        )
        .await
        .unwrap();
    assert!(d.suites_dues.is_empty());

    // Transmission : direction seule, tracée ; « transmise » exige une transmission.
    assert!(interdit(
        ent.discipline_transmettre_situation_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            DestinataireTransmission::InformationPreoccupante,
            jour,
            None,
            None
        )
        .await
    ));
    let d = ent
        .discipline_transmettre_situation_for_actor(
            etab,
            dir.0,
            dir.1,
            sit,
            DestinataireTransmission::InformationPreoccupante,
            jour,
            Some("IP-2026-17"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(d.transmissions.len(), 1);

    // Autres situations de l'auteur (DIS-315) : rien d'autre ici.
    assert!(ent
        .discipline_autres_situations_auteur_for_actor(etab, cpe.0, cpe.1, sit, tom)
        .await
        .unwrap()
        .is_empty());

    // Clôture : point de suivi borné ; puis figée.
    assert!(
        refuse(
            ent.discipline_clore_situation_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                IssueSituation::Transmise,
                "Transmise à la CRIP.",
                jour + Duration::days(2)
            )
            .await
        ),
        "point de suivi trop proche"
    );
    let d = ent
        .discipline_clore_situation_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            IssueSituation::Transmise,
            "Transmise à la CRIP.",
            jour + Duration::days(30),
        )
        .await
        .expect("close");
    assert_eq!(d.situation.etat, "close");
    assert!(
        refuse(
            ent.discipline_situation_faire_etape_for_actor(
                etab,
                cpe.0,
                cpe.1,
                sit,
                EtapeSituation::Evaluation,
                None
            )
            .await
        ),
        "close"
    );
    assert!(
        sqlx::query("UPDATE ent_dis_situation SET bilan = 'autre' WHERE id = $1")
            .bind(sit)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "figée en base"
    );
    ent.discipline_point_suivi_fait_for_actor(etab, cpe.0, cpe.1, sit)
        .await
        .unwrap();
    assert!(refuse(
        ent.discipline_point_suivi_fait_for_actor(etab, cpe.0, cpe.1, sit)
            .await
    ));
    // L'éloignement se lève avec un motif ; la messagerie se rouvre aux règles ordinaires.
    ent.discipline_lever_eloignement_for_actor(
        etab,
        cpe.0,
        cpe.1,
        el.id,
        "Les élèves ne sont plus dans la même classe.",
    )
    .await
    .unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_eloignement WHERE origine_id = $1 AND leve_le IS NULL",
            sit
        )
        .await,
        1
    );
    // Aucune sanction n'est née de la situation elle-même.
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_sanction WHERE eleve_id = $1",
            tom
        )
        .await,
        0
    );
}

#[tokio::test]
async fn d9_situation_sensible_et_non_information() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let admin = (cast.admin.user_id, "admin");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Une violence sexiste ou sexuelle : ouverte par le profil direction ; l'administrateur qui gère ne la lit pas.
    let ouvrir = OuvrirSituation {
        signalement_id: None,
        source: SourceSignalement::Personnel,
        nature: NatureSituation::ViolenceSexisteSexuelle,
        protocole_phare: false,
        referents: vec![cpe.0],
        cibles: vec![lea],
        auteurs: vec![tom],
        temoins: vec![],
    };
    assert!(interdit(
        ent.discipline_ouvrir_situation_for_actor(etab, admin.0, admin.1, ouvrir.clone())
            .await
    ));
    let d = ent
        .discipline_ouvrir_situation_for_actor(etab, dir.0, dir.1, ouvrir)
        .await
        .unwrap();
    let sit = d.situation.id;
    assert!(d.situation.sensible);
    assert!(interdit(
        ent.discipline_situation_for_actor(etab, admin.0, admin.1, sit)
            .await
    ));
    assert!(ent
        .discipline_situations_for_actor(etab, admin.0, admin.1, false)
        .await
        .unwrap()
        .is_empty());
    ent.discipline_situation_for_actor(etab, cpe.0, cpe.1, sit)
        .await
        .expect("référente");

    // Contre-revue D9 (M1) : un signalement de violence sexiste ou sexuelle ne s'ouvre pas en situation ordinaire
    // par un compte qui gère sans le profil direction, ni ne se classe non fondé par lui ; ouvert par la direction
    // sous une autre nature, il reste sensible.
    let parent_u = cast.parent_lea.user_id;
    ent.discipline_signaler_for_actor(
        etab,
        parent_u,
        "parent",
        Signaler {
            nature: NatureSituation::ViolenceSexisteSexuelle,
            cadre: CadreSignalement::Etablissement,
            recit: "Ma fille a subi des gestes déplacés dans le vestiaire.".into(),
            eleve_id: Some(lea),
            anonyme: false,
            temoin: false,
        },
    )
    .await
    .expect("signalement sensible");
    let vss = ent
        .discipline_signalements_for_actor(etab, dir.0, dir.1, false)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.recit.contains("vestiaire"))
        .expect("dans la file de la direction")
        .id;
    let depuis = OuvrirSituation {
        signalement_id: Some(vss),
        source: SourceSignalement::Autre,
        nature: NatureSituation::Harcelement,
        protocole_phare: true,
        referents: vec![cpe.0],
        cibles: vec![lea],
        auteurs: vec![tom],
        temoins: vec![],
    };
    assert!(
        interdit(
            ent.discipline_ouvrir_situation_for_actor(etab, admin.0, admin.1, depuis.clone())
                .await
        ),
        "nature maquillée par l'administrateur"
    );
    assert!(interdit(
        ent.discipline_signalement_non_fonde_for_actor(etab, admin.0, admin.1, vss, "Rien.")
            .await
    ));
    let d2 = ent
        .discipline_ouvrir_situation_for_actor(etab, dir.0, dir.1, depuis)
        .await
        .unwrap();
    assert!(
        d2.situation.sensible,
        "le signalement sensible fait la situation sensible"
    );
    assert!(interdit(
        ent.discipline_situation_for_actor(etab, admin.0, admin.1, d2.situation.id)
            .await
    ));

    // CD-54 : non-information de la famille, décision motivée de la direction ; l'information est ensuite refusée.
    assert!(interdit(
        ent.discipline_famille_non_informee_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            "Demande de l'élève."
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_famille_non_informee_for_actor(etab, dir.0, dir.1, sit, "  ")
            .await
    ));
    ent.discipline_famille_non_informee_for_actor(
        etab,
        dir.0,
        dir.1,
        sit,
        "L'élève craint pour sa sécurité à la maison ; transmission au service social en cours.",
    )
    .await
    .unwrap();
    assert!(refuse(
        ent.discipline_informer_famille_cible_for_actor(etab, cpe.0, cpe.1, sit, lea)
            .await
    ));
    assert!(ent
        .discipline_situations_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap()
        .is_empty());

    // Non confirmée tant que les faits ne sont pas établis.
    let d = ent
        .discipline_clore_situation_for_actor(
            etab,
            cpe.0,
            cpe.1,
            sit,
            IssueSituation::NonConfirmee,
            "Les faits n'ont pas pu être établis ; vigilance maintenue.",
            jour + Duration::days(60),
        )
        .await
        .unwrap();
    assert_eq!(d.situation.issue.as_deref(), Some("non_confirmee"));
}
