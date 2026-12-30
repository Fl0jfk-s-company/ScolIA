//! Socle 13, lot D4 : exécution des sanctions, éprouvée contre PostgreSQL (labo).
//!
//! Une sanction notifiée produit ses effets et une sanction annulée les retire : jours d'exclusion programmés en
//! jours de classe, états attendus publiés sans motif, situation d'appel « exclusion » (jamais une absence). Puis la
//! révocation d'un sursis par une **autre** procédure, la mesure de responsabilisation (accord, convention, heures,
//! attestation), la mesure alternative (respectée ou non), l'accueil des exclus de la classe, la suspension de
//! l'accès, la liste du jour de l'accueil et la remise contrôlée d'un élève. Chaque test travaille dans un
//! **établissement supplémentaire**.

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use crate::discipline_d2::NouvelleSeance;
use crate::discipline_d3::{Decision, EmettrePiece, EngagerProcedure, MesureConservatoire, Remise};
use crate::discipline_d4::{
    GesteResponsabilisation, IssueAlternativeCmd, NouvelleStructure, PrevoirResponsabilisation,
    RemettreEleve, RevoquerSursis, SuspendreAcces,
};
use chrono::{Duration, NaiveDate, NaiveTime, Utc};
use ent_discipline::{
    CategorieSanction, EtatAttendu, EtatRemise, FondementMesure, Gravite, IssueAlternative,
    LieuType, ModeRemise, MotifRemiseEleve, MotifSuspension, NaturePieceProcedure, NatureStructure,
    Origine, PorteeMesure, Precision, PresenceAccueil, QualiteSuspendu, RoleImplique, Sursis,
};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some(ent)
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

const FAITS: &str =
    "Bousculade volontaire d'un camarade dans l'escalier, à l'interclasse de dix heures.";
const MOTIVATION: &str =
    "Les faits sont établis et reconnus ; ils ont mis en danger un camarade et appellent une réponse proportionnée.";

async fn incident(ent: &PgEnt, cast: &LaboCast, eleve: Uuid) -> Uuid {
    incident_le(ent, cast, eleve, Utc::now() - Duration::minutes(5)).await
}

/// Incident survenu à l'instant donné (faits anciens poursuivis plus tard).
async fn incident_le(
    ent: &PgEnt,
    cast: &LaboCast,
    eleve: Uuid,
    survenu_le: chrono::DateTime<Utc>,
) -> Uuid {
    ent.discipline_declarer_incident_for_actor(
        cast.cpe.user_id,
        "cpe",
        DeclarerIncidentD1 {
            etablissement_id: cast.etablissement_id,
            survenu_le,
            precision: Precision::Heure,
            lieu_type: LieuType::Cour,
            lieu_texte: None,
            seance_ref: None,
            faits_internes: FAITS.into(),
            mesures_immediates: None,
            gravite: Gravite::Ordinaire,
            categories: vec![],
            personnes: vec![PersonneDeclaree {
                eleve_id: Some(eleve),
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
    .id
}

fn decision(
    categorie: CategorieSanction,
    duree: Option<i16>,
    debut: Option<NaiveDate>,
) -> Decision {
    Decision {
        categorie,
        service: None,
        duree_jours: duree,
        debut,
        heures: None,
        sursis: Sursis::Aucun,
        sursis_jours: None,
        revocable_jusqu_au: None,
        alternative_proposee: false,
        motivation: MOTIVATION.into(),
    }
}

fn remise() -> Remise {
    Remise {
        etat: EtatRemise::Distribuee,
        le: None,
        numero_envoi: None,
        preuve_document_id: None,
        temoin_user_id: None,
    }
}

/// Émet une pièce remise en main propre à tous ses destinataires, et la distribue.
async fn piece_remise(ent: &PgEnt, cast: &LaboCast, procedure: Uuid, nature: NaturePieceProcedure) {
    let etab = cast.etablissement_id;
    let p = ent
        .discipline_emettre_piece_for_actor(
            etab,
            cast.direction.user_id,
            "direction",
            procedure,
            EmettrePiece {
                nature,
                mode: ModeRemise::RemiseMainPropre,
                modes: vec![],
                proteges: vec![],
            },
        )
        .await
        .expect("pièce");
    for x in &p.exemplaires {
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            x.id,
            remise(),
        )
        .await
        .expect("remise");
    }
}

/// Procédure engagée sur un incident, information préalable remise, délai de défense écoulé : prête à décider.
async fn procedure_prete(ent: &PgEnt, cast: &LaboCast, eleve: Uuid) -> Uuid {
    let inc = incident(ent, cast, eleve).await;
    procedure_prete_sur(ent, cast, eleve, inc).await
}

async fn procedure_prete_sur(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, inc: Uuid) -> Uuid {
    let p = ent
        .discipline_engager_procedure_for_actor(
            cast.direction.user_id,
            "direction",
            EngagerProcedure {
                etablissement_id: cast.etablissement_id,
                eleve_id: eleve,
                incident_ids: vec![inc],
                faits_reproches: FAITS.into(),
                demande_id: None,
                origine: Origine::Ecran,
            },
        )
        .await
        .expect("engagement");
    piece_remise(ent, cast, p.id, NaturePieceProcedure::InformationPrealable).await;
    sqlx::query("UPDATE ent_dis_procedure SET decision_possible_le = ent_aujourdhui_etab(etablissement_id) - 1 WHERE id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    p.id
}

/// Sanction décidée puis notifiée (notification remise à tous les destinataires) ; rend (procédure, sanction).
async fn sanction_notifiee(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, d: Decision) -> (Uuid, Uuid) {
    let p = procedure_prete(ent, cast, eleve).await;
    let s = ent
        .discipline_decider_for_actor(
            cast.etablissement_id,
            cast.direction.user_id,
            "direction",
            p,
            d,
        )
        .await
        .expect("décision")
        .sanction;
    piece_remise(ent, cast, p, NaturePieceProcedure::NotificationSanction).await;
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_dis_sanction WHERE id = $1")
        .bind(s.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "notifiee");
    (p, s.id)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    ent.register_user(
        &format!("d4-{role}-{}@ent.local", Uuid::new_v4().simple()),
        "Labo-D4-mot-de-passe!",
        Some(&format!("Nom {role}")),
        etab,
        role,
    )
    .await
    .expect("compte")
    .id
}

async fn titres_famille(ent: &PgEnt, etab: Uuid, parent: Uuid, eleve: Uuid) -> Vec<String> {
    ent.chronologie_eleve_for_actor(etab, parent, "parent", eleve, 500)
        .await
        .map(|v| v.into_iter().map(|e| e.titre).collect())
        .unwrap_or_default()
}

async fn personne_du_parent(ent: &PgEnt, etab: Uuid, parent: Uuid, eleve: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3")
        .bind(etab)
        .bind(parent)
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .expect("personne du parent")
}

// ─── T1. Exclusion de l'établissement : effets publiés, exécutés, puis retirés par l'annulation ─────────────

#[tokio::test]
async fn d4_exclusion_effets_executes_et_retires() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let demain = ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(1);
    // Un service de midi existe : l'exclusion doit en retirer les repas.
    sqlx::query(
        "INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind)
         VALUES (gen_random_uuid(), $1, 'D4-MIDI', 'Déjeuner', 'midi')",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let (p, s) = sanction_notifiee(
        &ent,
        &cast,
        lea,
        decision(
            CategorieSanction::ExclusionEtablissement,
            Some(3),
            Some(demain),
        ),
    )
    .await;
    const REPAS_RETIRES: &str = "SELECT count(*) FROM ent_repas_non_repas
          WHERE eleve_id = $1 AND source_socle = 'discipline' AND cause = 'exclusion' AND annule_le IS NULL";
    assert!(
        compter(&ent, REPAS_RETIRES, lea).await >= 3,
        "les jours d'exclusion ne sont pas servis"
    );

    // Trois jours de classe programmés, un état attendu « exclu de l'établissement » sans motif.
    let v = ent
        .discipline_execution_for_actor(etab, cpe.0, cpe.1, s)
        .await
        .expect("suivi de la vie scolaire");
    assert_eq!(v.jours.len(), 3, "{:?}", v.jours);
    assert!(v
        .jours
        .iter()
        .all(|j| j.origine == "decision" && !j.executee && j.jour >= demain));
    assert_eq!(v.jours_fermes, 3);
    assert!(!v.etats_attendus.is_empty());
    assert!(v
        .etats_attendus
        .iter()
        .all(|e| e.etat == "exclu_etablissement" && e.situation_id.is_some()));
    let premier = v.jours[0].jour;
    let du_jour = ent
        .discipline_etats_attendus_for_actor(etab, cpe.0, cpe.1, premier)
        .await
        .unwrap();
    assert!(
        du_jour.iter().any(|e| e.eleve_id == lea
            && e.etat == EtatAttendu::ExcluEtablissement
            && e.acces_interdit),
        "{du_jour:?}"
    );
    // L'appel voit une exclusion, jamais une absence (R-DS19).
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_asd_situation WHERE eleve_id = $1 AND nature = 'exclusion_temporaire' AND etat = 'active'", lea).await,
        v.etats_attendus.len() as i64
    );
    // Événement sans motif.
    let payload: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE type = 'discipline.exclusion_effet' AND aggregate_id = $1",
    )
    .bind(v.etats_attendus[0].id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        payload.get("motif").is_none() && payload.get("categorie").is_none(),
        "{payload}"
    );

    // Droits : le professeur, la famille et un autre établissement ne lisent pas le suivi.
    assert!(interdit(
        ent.discipline_execution_for_actor(etab, cast.prof.user_id, "prof", s)
            .await
    ));
    assert!(interdit(
        ent.discipline_execution_for_actor(etab, cast.parent_lea.user_id, "parent", s)
            .await
    ));
    let autre = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    assert!(ent
        .discipline_execution_for_actor(autre.etablissement_id, autre.cpe.user_id, "cpe", s)
        .await
        .is_err());

    // La tâche quotidienne marque exécutés les jours passés, une seule fois.
    let r = ent
        .discipline_execution_quotidienne(etab, premier + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(r.jours_executes, 1);
    assert_eq!(
        ent.discipline_execution_quotidienne(etab, premier + Duration::days(1))
            .await
            .unwrap()
            .jours_executes,
        0
    );

    // Annulation : les jours non exécutés s'annulent, les états et la situation d'appel sont retirés.
    ent.discipline_annuler_sanction_d3_for_actor(
        etab,
        dir.0,
        dir.1,
        s,
        "Erreur matérielle sur la personne de l'élève, décision retirée.",
    )
    .await
    .expect("annulation");
    let v = ent
        .discipline_execution_for_actor(etab, dir.0, dir.1, s)
        .await
        .unwrap();
    assert_eq!(
        v.jours.iter().filter(|j| !j.annule).count(),
        1,
        "le jour exécuté reste : {:?}",
        v.jours
    );
    assert!(v.etats_attendus.is_empty(), "{:?}", v.etats_attendus);
    assert_eq!(
        compter(&ent, REPAS_RETIRES, lea).await,
        0,
        "les repas reviennent avec l'annulation"
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_asd_situation WHERE eleve_id = $1 AND nature = 'exclusion_temporaire' AND etat = 'active'", lea).await,
        0
    );
    assert!(ent
        .discipline_etats_attendus_for_actor(etab, cpe.0, cpe.1, premier)
        .await
        .unwrap()
        .iter()
        .all(|e| e.eleve_id != lea));
    // Contre-revue D3 (M4) : la notification de la sanction annulée n'est plus servie à la famille (R-DS26).
    let fam = ent
        .discipline_procedure_famille_for_actor(etab, cast.parent_lea.user_id, "parent", p)
        .await
        .unwrap();
    assert!(fam.sanction.is_none());
    assert!(
        fam.pieces
            .iter()
            .all(|x| x.nature != "notification_sanction"),
        "{:?}",
        fam.pieces
    );
}

// ─── T2. Sursis : rien ne s'exécute, puis révocation par une autre procédure ────────────────────────────────

#[tokio::test]
async fn d4_sursis_puis_revocation() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let demain = ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(1);
    let mut d = decision(
        CategorieSanction::ExclusionEtablissement,
        Some(2),
        Some(demain),
    );
    d.sursis = Sursis::Total;
    let (p1, s) = sanction_notifiee(&ent, &cast, lea, d).await;

    let v = ent
        .discipline_execution_for_actor(etab, dir.0, dir.1, s)
        .await
        .unwrap();
    assert!(
        v.jours.is_empty() && v.etats_attendus.is_empty(),
        "sursis total : rien ne s'exécute"
    );
    assert_eq!(v.jours_avec_sursis, 2);
    let suivi = ent
        .discipline_execution_a_suivre_for_actor(etab, cast.cpe.user_id, "cpe")
        .await
        .unwrap();
    assert!(
        suivi.sursis_en_cours.iter().any(|x| x.sanction_id == s),
        "{:?}",
        suivi.sursis_en_cours
    );

    let revoquer = |procedure_id, niveau| {
        RevoquerSursis {
        procedure_id,
        nouvelle_sanction_id: None,
        niveau_nouveaux_faits: niveau,
        motivation: "Nouveaux faits de même nature commis pendant le sursis, établis après une procédure contradictoire.".into(),
        debut: Some(demain),
    }
    };
    // La même procédure ne révoque pas son propre sursis.
    assert!(refuse(
        ent.discipline_revoquer_sursis_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            revoquer(p1, CategorieSanction::ExclusionEtablissement)
        )
        .await
    ));
    // Contre-revue D4 (M1) : des faits antérieurs à la sanction (poursuivis plus tard) ne révoquent pas son sursis.
    let ancien = incident_le(&ent, &cast, lea, Utc::now() - Duration::days(3)).await;
    let p_ancien = procedure_prete_sur(&ent, &cast, lea, ancien).await;
    assert!(
        refuse(
            ent.discipline_revoquer_sursis_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                revoquer(p_ancien, CategorieSanction::ExclusionEtablissement)
            )
            .await
        ),
        "faits antérieurs à la décision révoquée"
    );
    // Déterminisme (minuit Paris) : les nouveaux faits sont survenus **après** la décision, à l'instant même, et non
    // « il y a cinq minutes » qui, passé minuit, tomberait la veille de la décision.
    let nouveaux_faits = incident_le(&ent, &cast, lea, Utc::now()).await;
    let p2 = procedure_prete_sur(&ent, &cast, lea, nouveaux_faits).await;
    assert!(
        refuse(
            ent.discipline_revoquer_sursis_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                revoquer(p2, CategorieSanction::Avertissement)
            )
            .await
        ),
        "niveau inférieur"
    );
    assert!(interdit(
        ent.discipline_revoquer_sursis_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            s,
            revoquer(p2, CategorieSanction::ExclusionEtablissement)
        )
        .await
    ));
    let v = ent
        .discipline_revoquer_sursis_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            revoquer(p2, CategorieSanction::ExclusionEtablissement),
        )
        .await
        .expect("révocation");
    assert!(v.revocation.is_some());
    assert_eq!(v.jours.len(), 2);
    assert!(v.jours.iter().all(|j| j.origine == "revocation"));
    assert!(v
        .etats_attendus
        .iter()
        .all(|e| e.etat == "exclu_etablissement"));
    assert!(
        refuse(
            ent.discipline_revoquer_sursis_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                revoquer(p2, CategorieSanction::ExclusionEtablissement)
            )
            .await
        ),
        "un sursis ne se révoque qu'une fois"
    );
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE type = 'discipline.sursis_revoque' AND aggregate_id = $1", s).await, 1);
}

// ─── T3. Mesure de responsabilisation dans une structure, hors temps scolaire ───────────────────────────────

#[tokio::test]
async fn d4_responsabilisation_conditions_heures_attestation() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let tom = cast.eleve_tom_id;
    let cpe = (cast.cpe.user_id, "cpe");
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mut d = decision(CategorieSanction::Responsabilisation, None, None);
    d.heures = Some(10);
    let (_, s) = sanction_notifiee(&ent, &cast, tom, d).await;
    let suivi = ent
        .discipline_execution_a_suivre_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(
        suivi.responsabilisations_a_prevoir.contains(&s),
        "{suivi:?}"
    );

    // Annuaire des structures : paramétré par la direction.
    let structure = NouvelleStructure {
        nom: "Restos du cœur, antenne de la ville".into(),
        nature: NatureStructure::Association,
        contact_professionnel: Some("Accueil de l'antenne".into()),
    };
    assert!(interdit(
        ent.discipline_enregistrer_structure_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            structure.clone()
        )
        .await
    ));
    let st = ent
        .discipline_enregistrer_structure_for_actor(
            etab,
            cast.direction.user_id,
            "direction",
            structure,
        )
        .await
        .expect("structure");

    let prevoir = |heures| PrevoirResponsabilisation {
        structure_id: Some(st.id),
        activite: "Aide à la préparation des colis alimentaires".into(),
        lieu: Some("Local de l'association".into()),
        referent_user_id: Some(cpe.0),
        hors_temps_scolaire: true,
        heures_prevues: Some(heures),
        debut: aujourdhui,
        fin: aujourdhui + Duration::days(30),
    };
    assert!(
        refuse(
            ent.discipline_prevoir_responsabilisation_for_actor(etab, cpe.0, cpe.1, s, prevoir(12))
                .await
        ),
        "au plus les heures décidées"
    );
    let referent_parent = PrevoirResponsabilisation {
        referent_user_id: Some(cast.parent_lea.user_id),
        ..prevoir(10)
    };
    assert!(
        refuse(
            ent.discipline_prevoir_responsabilisation_for_actor(
                etab,
                cpe.0,
                cpe.1,
                s,
                referent_parent
            )
            .await
        ),
        "référent hors personnel"
    );
    assert!(interdit(
        ent.discipline_prevoir_responsabilisation_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            s,
            prevoir(10)
        )
        .await
    ));
    let r = ent
        .discipline_prevoir_responsabilisation_for_actor(etab, cpe.0, cpe.1, s, prevoir(10))
        .await
        .expect("prévue");
    assert!(r.accord_requis);
    assert!(
        refuse(
            ent.discipline_prevoir_responsabilisation_for_actor(etab, cpe.0, cpe.1, s, prevoir(10))
                .await
        ),
        "une seule ouverte"
    );

    let geste = |g| ent.discipline_responsabilisation_geste_for_actor(etab, cpe.0, cpe.1, r.id, g);
    assert!(
        refuse(geste(GesteResponsabilisation::Commencer).await),
        "hors temps scolaire : l'accord d'abord"
    );
    geste(GesteResponsabilisation::Accord { le: aujourdhui })
        .await
        .expect("accord");
    assert!(
        refuse(geste(GesteResponsabilisation::Commencer).await),
        "dans une structure : la convention d'abord"
    );
    geste(GesteResponsabilisation::Convention { le: aujourdhui })
        .await
        .expect("convention");
    geste(GesteResponsabilisation::Commencer)
        .await
        .expect("commencée");
    geste(GesteResponsabilisation::Heures {
        jour: aujourdhui,
        heures: 6,
    })
    .await
    .expect("heures");
    assert!(
        refuse(
            geste(GesteResponsabilisation::Heures {
                jour: aujourdhui,
                heures: 5
            })
            .await
        ),
        "au-delà des heures prévues"
    );
    geste(GesteResponsabilisation::Heures {
        jour: aujourdhui,
        heures: 4,
    })
    .await
    .expect("heures");
    assert!(
        refuse(geste(GesteResponsabilisation::Realisee).await),
        "l'attestation de la structure manque"
    );
    geste(GesteResponsabilisation::Attestation { le: aujourdhui })
        .await
        .expect("attestation");
    let fin = geste(GesteResponsabilisation::Realisee)
        .await
        .expect("réalisée");
    assert_eq!(fin.etat, "realisee");
    assert_eq!(fin.heures_realisees, 10);
    // Les heures pointées sont en ajout seul.
    assert!(sqlx::query(
        "DELETE FROM ent_dis_responsabilisation_heure WHERE responsabilisation_id = $1"
    )
    .bind(r.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
}

// ─── T4. Mesure alternative : respectée (effacement avancé) ou non respectée (l'exclusion s'exécute) ────────

#[tokio::test]
async fn d4_alternative_respectee_ou_non() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();
    let demain = aujourdhui + Duration::days(1);
    let mut d = decision(
        CategorieSanction::ExclusionEtablissement,
        Some(2),
        Some(demain),
    );
    d.alternative_proposee = true;

    // Léa : l'alternative proposée suspend l'exclusion, l'engagement est signé, la mesure est faite.
    let (_, s) = sanction_notifiee(&ent, &cast, cast.eleve_lea_id, d.clone()).await;
    let v = ent
        .discipline_execution_for_actor(etab, dir.0, dir.1, s)
        .await
        .unwrap();
    assert!(
        v.jours.is_empty(),
        "l'exclusion attend l'issue de l'alternative"
    );
    assert_eq!(v.alternative.as_ref().unwrap().issue, "proposee");
    let issue = |issue, le, motif: Option<&str>| IssueAlternativeCmd {
        issue,
        engagement_signe_le: le,
        motif: motif.map(Into::into),
        debut: Some(demain),
    };
    assert!(
        refuse(
            ent.discipline_issue_alternative_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                issue(IssueAlternative::Acceptee, None, None)
            )
            .await
        ),
        "engagement signé exigé"
    );
    ent.discipline_issue_alternative_for_actor(
        etab,
        dir.0,
        dir.1,
        s,
        issue(IssueAlternative::Acceptee, Some(aujourdhui), None),
    )
    .await
    .expect("acceptée");
    let r = ent
        .discipline_prevoir_responsabilisation_for_actor(
            etab,
            cpe.0,
            cpe.1,
            s,
            PrevoirResponsabilisation {
                structure_id: None,
                activite: "Aide au rangement du CDI".into(),
                lieu: None,
                referent_user_id: None,
                hors_temps_scolaire: false,
                heures_prevues: Some(4),
                debut: aujourdhui,
                fin: aujourdhui + Duration::days(15),
            },
        )
        .await
        .expect("mesure de l'alternative");
    assert!(
        refuse(
            ent.discipline_issue_alternative_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                issue(IssueAlternative::Respectee, None, None)
            )
            .await
        ),
        "respectée seulement quand la mesure est réalisée"
    );
    for g in [
        GesteResponsabilisation::Commencer,
        GesteResponsabilisation::Heures {
            jour: aujourdhui,
            heures: 4,
        },
        GesteResponsabilisation::Realisee,
    ] {
        ent.discipline_responsabilisation_geste_for_actor(etab, cpe.0, cpe.1, r.id, g)
            .await
            .expect("geste");
    }
    let avant: NaiveDate =
        sqlx::query_scalar("SELECT efface_prevu_le FROM ent_dis_sanction WHERE id = $1")
            .bind(s)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let v = ent
        .discipline_issue_alternative_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            issue(IssueAlternative::Respectee, None, None),
        )
        .await
        .expect("respectée");
    let apres = v.alternative.as_ref().unwrap().efface_prevu_le.unwrap();
    assert!(apres <= avant, "effacement avancé : {apres} / {avant}");
    assert!(v.jours.is_empty() && v.etats_attendus.is_empty());
    // Contre-revue D4 : l'issue de l'alternative entre au dossier de la famille, et en sort avec la sanction
    // (annulée ici ; effacée, même filtre).
    let titres = || titres_famille(&ent, etab, cast.parent_lea.user_id, cast.eleve_lea_id);
    assert!(titres()
        .await
        .iter()
        .any(|t| t == "Mesure alternative respectée"));
    ent.discipline_annuler_sanction_d3_for_actor(
        etab,
        dir.0,
        dir.1,
        s,
        "Décision retirée après un recours gracieux de la famille.",
    )
    .await
    .expect("annulation");
    assert!(
        !titres()
            .await
            .iter()
            .any(|t| t == "Mesure alternative respectée"),
        "sanction annulée : plus d'entrée"
    );

    // Tom : alternative non respectée, décidée par la direction et motivée, l'exclusion s'exécute.
    let (_, s2) = sanction_notifiee(&ent, &cast, cast.eleve_tom_id, d).await;
    ent.discipline_issue_alternative_for_actor(
        etab,
        dir.0,
        dir.1,
        s2,
        issue(IssueAlternative::Acceptee, Some(aujourdhui), None),
    )
    .await
    .unwrap();
    let motif =
        Some("L'élève ne s'est présenté à aucune des séances prévues malgré deux rappels écrits.");
    assert!(interdit(
        ent.discipline_issue_alternative_for_actor(
            etab,
            cpe.0,
            cpe.1,
            s2,
            issue(IssueAlternative::NonRespectee, None, motif)
        )
        .await
    ));
    assert!(
        refuse(
            ent.discipline_issue_alternative_for_actor(
                etab,
                dir.0,
                dir.1,
                s2,
                issue(IssueAlternative::NonRespectee, None, None)
            )
            .await
        ),
        "motivation exigée"
    );
    let v = ent
        .discipline_issue_alternative_for_actor(
            etab,
            dir.0,
            dir.1,
            s2,
            issue(IssueAlternative::NonRespectee, None, motif),
        )
        .await
        .expect("non respectée");
    assert_eq!(v.jours.len(), 2);
    assert!(v
        .etats_attendus
        .iter()
        .all(|e| e.etat == "exclu_etablissement"));
}

// ─── T5. Exclusion de la classe : accueil des exclus sur une séance dédiée ──────────────────────────────────

#[tokio::test]
async fn d4_accueil_des_exclus_de_la_classe() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let cpe = (cast.cpe.user_id, "cpe");
    let demain = ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(1);
    let (_, s) = sanction_notifiee(
        &ent,
        &cast,
        lea,
        decision(CategorieSanction::ExclusionClasse, Some(2), Some(demain)),
    )
    .await;
    let v = ent
        .discipline_execution_for_actor(etab, cpe.0, cpe.1, s)
        .await
        .unwrap();
    assert!(v.etats_attendus.iter().all(|e| e.etat == "exclu_classe"));
    assert!(
        compter(&ent, "SELECT count(*) FROM ent_asd_situation WHERE eleve_id = $1 AND nature = 'exclusion_inclusion' AND etat = 'active'", lea).await >= 1,
        "exclusion-inclusion : présent dans l'établissement, hors de la classe"
    );
    let jour = v.jours[0].jour;
    let seance = ent
        .discipline_creer_seance_accueil_for_actor(
            etab,
            cpe.0,
            cpe.1,
            NouvelleSeance {
                jour,
                heure_debut: NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
                heure_fin: NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
                salle_id: None,
                lieu_texte: Some("Salle d'étude".into()),
                surveillant_user_id: Some(cpe.0),
                capacite: 4,
            },
        )
        .await
        .expect("séance d'accueil");
    assert_eq!(seance.jour, jour);
    // Une séance d'accueil n'est pas une séance de retenue.
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_retenue_seance WHERE id = $1 AND usage = 'accueil_exclusion'", seance.id).await, 1);
    let liste = ent
        .discipline_affecter_accueil_for_actor(etab, cpe.0, cpe.1, seance.id, s, true)
        .await
        .expect("affectation");
    assert_eq!(liste.eleves.len(), 1);
    assert!(liste.eleves[0].travail_prevu);
    assert!(
        ent.discipline_affecter_accueil_for_actor(etab, cpe.0, cpe.1, seance.id, s, true)
            .await
            .is_err(),
        "une seule fois"
    );
    assert!(interdit(
        ent.discipline_affecter_accueil_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            seance.id,
            s,
            true
        )
        .await
    ));
    let pointee = ent
        .discipline_pointer_accueil_for_actor(
            etab,
            cpe.0,
            cpe.1,
            liste.eleves[0].id,
            PresenceAccueil::Present,
        )
        .await
        .expect("pointage");
    assert_eq!(pointee.eleves[0].presence.as_deref(), Some("present"));
    let seances = ent
        .discipline_seances_accueil_for_actor(etab, cpe.0, cpe.1, jour, jour)
        .await
        .unwrap();
    assert!(seances
        .iter()
        .any(|x| x.id == seance.id && x.accueillis == 1));
}

// ─── T6. Suspension de l'accès, liste du jour de l'accueil, remise contrôlée ────────────────────────────────

#[tokio::test]
async fn d4_suspension_liste_du_jour_et_remise() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let dir = (cast.direction.user_id, "direction");
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();
    let accueil = (compte(&ent, etab, "accueil").await, "accueil");

    // Mesure conservatoire d'aujourd'hui sur Tom : il est sur la liste du jour, sans motif.
    let p = ent
        .discipline_engager_procedure_for_actor(
            dir.0,
            dir.1,
            EngagerProcedure {
                etablissement_id: etab,
                eleve_id: tom,
                incident_ids: vec![],
                faits_reproches: FAITS.into(),
                demande_id: None,
                origine: Origine::Ecran,
            },
        )
        .await
        .unwrap();
    ent.discipline_prononcer_mesure_for_actor(
        etab,
        dir.0,
        dir.1,
        p.id,
        MesureConservatoire {
            fondement: FondementMesure::DelaiDefense,
            fin: aujourdhui,
            motif: "Protéger un camarade le temps de la procédure.".into(),
            mode: ModeRemise::RemiseMainPropre,
            portee: PorteeMesure::Etablissement,
        },
    )
    .await
    .expect("mesure conservatoire");
    let liste = ent
        .discipline_liste_du_jour_for_actor(etab, accueil.0, accueil.1)
        .await
        .expect("liste de l'accueil");
    assert!(liste.eleves.iter().any(|e| e.id == tom), "{liste:?}");
    assert!(interdit(
        ent.discipline_liste_du_jour_for_actor(etab, cast.prof.user_id, "prof")
            .await
    ));
    assert!(interdit(
        ent.discipline_liste_du_jour_for_actor(etab, cast.parent_tom.user_id, "parent")
            .await
    ));

    // Remise contrôlée : jamais seul pour un mineur, jamais à une personne non autorisée (refus tracé).
    let remettre = |eleve, personne| RemettreEleve {
        eleve_id: eleve,
        motif: MotifRemiseEleve::MesureConservatoire,
        personne_id: personne,
        sortie_id: None,
    };
    assert!(refuse(
        ent.discipline_remettre_eleve_for_actor(etab, accueil.0, accueil.1, remettre(tom, None))
            .await
    ));
    assert!(refuse(
        ent.discipline_remettre_eleve_for_actor(
            etab,
            accueil.0,
            accueil.1,
            remettre(tom, Some(Uuid::new_v4()))
        )
        .await
    ));
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_journal WHERE objet_type = 'remise_eleve' AND objet_id = $1 AND action = 'remise_refusee'", tom).await,
        1
    );
    let parent_tom = personne_du_parent(&ent, etab, cast.parent_tom.user_id, tom).await;
    let r = ent
        .discipline_remettre_eleve_for_actor(
            etab,
            accueil.0,
            accueil.1,
            remettre(tom, Some(parent_tom)),
        )
        .await
        .expect("remise au représentant légal");
    assert!(!r.seul_majeur);
    assert_eq!(r.source_type.as_deref(), Some("mesure_conservatoire"));
    assert!(
        refuse(
            ent.discipline_remettre_eleve_for_actor(
                etab,
                accueil.0,
                accueil.1,
                remettre(lea, None)
            )
            .await
        ),
        "aucune mesure ce jour"
    );
    assert!(
        sqlx::query("UPDATE ent_dis_remise_eleve SET motif = 'exclusion' WHERE id = $1")
            .bind(r.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "remise en ajout seul"
    );

    // Suspension de l'accès : cinq jours au plus, par la direction ; un parent suspendu est sur la liste du jour.
    let parent_lea = personne_du_parent(&ent, etab, cast.parent_lea.user_id, lea).await;
    let suspendre = |qualite, personne, fin| SuspendreAcces {
        qualite,
        eleve_id: lea,
        personne_id: personne,
        debut: aujourdhui,
        fin,
        motif: MotifSuspension::Menaces,
        saisine_dasen_le: None,
    };
    assert!(refuse(
        ent.discipline_suspendre_acces_for_actor(
            etab,
            dir.0,
            dir.1,
            suspendre(
                QualiteSuspendu::Parent,
                Some(parent_lea),
                aujourdhui + Duration::days(6)
            )
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_suspendre_acces_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            suspendre(QualiteSuspendu::Parent, Some(parent_lea), aujourdhui)
        )
        .await
    ));
    ent.discipline_suspendre_acces_for_actor(
        etab,
        dir.0,
        dir.1,
        suspendre(
            QualiteSuspendu::Parent,
            Some(parent_lea),
            aujourdhui + Duration::days(2),
        ),
    )
    .await
    .expect("suspension d'un parent");
    let liste = ent
        .discipline_liste_du_jour_for_actor(etab, accueil.0, accueil.1)
        .await
        .unwrap();
    assert!(!liste.parents.is_empty(), "{liste:?}");
    assert!(
        liste.eleves.iter().all(|e| e.id != lea),
        "la suspension d'un parent ne touche pas la journée de l'élève"
    );

    // Suspension de l'élève : état « accès suspendu », levée qui le retire.
    let su = ent
        .discipline_suspendre_acces_for_actor(
            etab,
            dir.0,
            dir.1,
            suspendre(QualiteSuspendu::Eleve, None, aujourdhui + Duration::days(1)),
        )
        .await
        .expect("suspension de l'élève");
    let etats = ent
        .discipline_etats_attendus_for_actor(etab, dir.0, dir.1, aujourdhui)
        .await
        .unwrap();
    assert!(etats
        .iter()
        .any(|e| e.eleve_id == lea && e.etat == EtatAttendu::AccesSuspendu && e.acces_interdit));
    let en_cours = ent
        .discipline_suspensions_en_cours_for_actor(etab, dir.0, dir.1)
        .await
        .expect("lecture");
    assert!(en_cours.iter().any(|s| s.id == su.id));
    assert!(interdit(
        ent.discipline_suspensions_en_cours_for_actor(etab, cast.cpe.user_id, "cpe")
            .await
    ));
    ent.discipline_suspension_geste_for_actor(etab, dir.0, dir.1, su.id, Some(aujourdhui), false)
        .await
        .expect("saisine du DASEN");
    let levee = ent
        .discipline_suspension_geste_for_actor(etab, dir.0, dir.1, su.id, None, true)
        .await
        .expect("levée");
    assert!(levee.levee_le.is_some());
    let en_cours = ent
        .discipline_suspensions_en_cours_for_actor(etab, dir.0, dir.1)
        .await
        .expect("lecture");
    assert!(
        en_cours.iter().all(|s| s.id != su.id),
        "une suspension levée sort de la liste"
    );
    let etats = ent
        .discipline_etats_attendus_for_actor(etab, dir.0, dir.1, aujourdhui)
        .await
        .unwrap();
    assert!(etats
        .iter()
        .all(|e| !(e.eleve_id == lea && e.etat == EtatAttendu::AccesSuspendu)));
}
