//! Socle 13, lot D7 : effacement, gel, archives et droits, éprouvés contre PostgreSQL (labo).
//!
//! Un gel reporte l'effacement ; levé, la sanction s'efface en profondeur et ses textes partent dans l'archive
//! chiffrée, que seule la direction ouvre sur motif tracé. Une demande d'effacement au changement d'établissement se
//! refuse avec motif ou s'accepte, et le silence de deux mois vaut acceptation. Le terme de la scolarité efface tout,
//! sauf gel. L'extraction pour un droit d'accès ne livre jamais un autre élève ni un témoin ; la contestation des
//! faits s'annexe sans modifier les faits ; observations et punitions se purgent à leur durée. Chaque test travaille
//! dans un **établissement supplémentaire**.

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use crate::discipline_d2::DonnerPunitions;
use crate::discipline_d3::{Decision, EmettrePiece, EngagerProcedure, Remise};
use crate::discipline_d7::{DemanderEffacement, GelerDossier, GesteGel};
use chrono::{Duration, Months, NaiveDate, Utc};
use ent_discipline::{
    CategorieSanction, EtatRemise, Gravite, LieuType, ModeRemise, MotifConsultation, MotifGel,
    NaturePieceProcedure, NaturePunition, Origine, Precision, QualiteDemandeur, RoleImplique,
    SensObservation, Sursis,
};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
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
    "Insultes répétées envers un surveillant dans la cour, à la récréation de dix heures.";
const MOTIVATION: &str =
    "Les faits sont établis et reconnus ; ils portent atteinte au respect dû aux personnels et appellent une sanction.";
const MOTIF_GEL: &str =
    "Recours gracieux déposé par la famille contre la sanction, en cours d'instruction.";
const CONTESTATION: &str =
    "Nous contestons la présentation des faits : notre fils répondait à une provocation.";

async fn incident(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, temoin: Option<Uuid>) -> Uuid {
    let mut personnes = vec![PersonneDeclaree {
        eleve_id: Some(eleve),
        personne_id: None,
        externe: None,
        role: RoleImplique::AuteurPresume,
        anonymat_motif: None,
    }];
    if let Some(t) = temoin {
        personnes.push(PersonneDeclaree {
            eleve_id: Some(t),
            personne_id: None,
            externe: None,
            role: RoleImplique::Temoin,
            anonymat_motif: None,
        });
    }
    ent.discipline_declarer_incident_for_actor(
        cast.cpe.user_id,
        "cpe",
        DeclarerIncidentD1 {
            etablissement_id: cast.etablissement_id,
            survenu_le: Utc::now() - Duration::hours(2),
            precision: Precision::Heure,
            lieu_type: LieuType::Cour,
            lieu_texte: None,
            seance_ref: None,
            faits_internes: FAITS.into(),
            mesures_immediates: None,
            gravite: Gravite::Ordinaire,
            categories: vec![],
            personnes,
            origine: Origine::Ecran,
        },
    )
    .await
    .expect("incident")
    .id
}

fn avertissement() -> Decision {
    Decision {
        categorie: CategorieSanction::Avertissement,
        service: None,
        duree_jours: None,
        debut: None,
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

/// Avertissement décidé puis notifié ; rend (procédure, sanction, échéance d'effacement).
async fn avertissement_notifie(
    ent: &PgEnt,
    cast: &LaboCast,
    eleve: Uuid,
    temoin: Option<Uuid>,
) -> (Uuid, Uuid, NaiveDate) {
    let inc = incident(ent, cast, eleve, temoin).await;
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
        .expect("engagement")
        .id;
    piece_remise(ent, cast, p, NaturePieceProcedure::InformationPrealable).await;
    sqlx::query("UPDATE ent_dis_procedure SET decision_possible_le = ent_aujourdhui_etab(etablissement_id) - 1 WHERE id = $1")
        .bind(p)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s = ent
        .discipline_decider_for_actor(
            cast.etablissement_id,
            cast.direction.user_id,
            "direction",
            p,
            avertissement(),
        )
        .await
        .expect("décision")
        .sanction;
    piece_remise(ent, cast, p, NaturePieceProcedure::NotificationSanction).await;
    let due: NaiveDate =
        sqlx::query_scalar("SELECT efface_prevu_le FROM ent_dis_sanction WHERE id = $1")
            .bind(s.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    (p, s.id, due)
}

async fn etat_sanction(ent: &PgEnt, s: Uuid) -> String {
    sqlx::query_scalar("SELECT etat FROM ent_dis_sanction WHERE id = $1")
        .bind(s)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn gel(eleve: Uuid) -> GelerDossier {
    GelerDossier {
        eleve_id: eleve,
        motif: MotifGel::Recours,
        reference: Some("Recours du 12 novembre".into()),
        motivation: MOTIF_GEL.into(),
        debut: None,
        revue_le: None,
    }
}

async fn majeur(ent: &PgEnt, etab: Uuid, eleve: Uuid) {
    // Projection de l'identité (comme les autres tests) : l'écriture directe est sinon refusée.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_eleve SET date_naissance = (ent_aujourdhui_etab(etablissement_id) - INTERVAL '19 years')::date
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

// ─── T1. Gel : l'effacement attend la levée ; puis archive chiffrée, consultation tracée, attestation ─────────

#[tokio::test]
async fn d7_gel_archive_attestation() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let (p, s, due) = avertissement_notifie(&ent, &cast, lea, None).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Le gel est une décision de la direction, motivée, revue dans les douze mois.
    assert!(interdit(
        ent.discipline_geler_for_actor(etab, cast.cpe.user_id, "cpe", gel(lea))
            .await
    ));
    assert!(
        interdit(
            ent.discipline_geler_for_actor(etab, cast.admin.user_id, "admin", gel(lea))
                .await
        ),
        "profil direction"
    );
    assert!(refuse(
        ent.discipline_geler_for_actor(
            etab,
            dir.0,
            dir.1,
            GelerDossier {
                motivation: "Recours.".into(),
                ..gel(lea)
            }
        )
        .await
    ));
    let trop_loin = jour.checked_add_months(Months::new(13)).unwrap();
    assert!(refuse(
        ent.discipline_geler_for_actor(
            etab,
            dir.0,
            dir.1,
            GelerDossier {
                revue_le: Some(trop_loin),
                ..gel(lea)
            }
        )
        .await
    ));
    let g = ent
        .discipline_geler_for_actor(etab, dir.0, dir.1, gel(lea))
        .await
        .expect("gel");
    assert_eq!(g.revue_le, jour.checked_add_months(Months::new(6)).unwrap());

    // À l'échéance, la sanction gelée ne s'efface pas.
    let r = ent
        .discipline_effacer_echues_d3(etab, due, None)
        .await
        .unwrap();
    assert_eq!(r.gelees, 1, "{r:?}");
    assert!(!r.effacees.contains(&s));
    assert_eq!(etat_sanction(&ent, s).await, "notifiee");
    let t = ent
        .discipline_effacements_for_actor(etab, dir.0, dir.1, Some(due))
        .await
        .expect("tableau");
    assert!(
        t.a_venir.iter().any(|a| a.sanction_id == s && a.gele),
        "{:?}",
        t.a_venir
    );
    assert_eq!(t.gels_actifs.len(), 1);
    assert!(interdit(
        ent.discipline_effacements_for_actor(etab, cast.prof.user_id, "prof", None)
            .await
    ));

    // Revue reportée, puis levée motivée : l'effacement reprend.
    let revue = jour + Duration::days(30);
    let g = ent
        .discipline_gel_geste_for_actor(
            etab,
            dir.0,
            dir.1,
            g.id,
            GesteGel::Revoir { revue_le: revue },
        )
        .await
        .unwrap();
    assert_eq!(g.revue_le, revue);
    assert!(refuse(
        ent.discipline_gel_geste_for_actor(
            etab,
            dir.0,
            dir.1,
            g.id,
            GesteGel::Lever {
                motif: "Fini.".into()
            }
        )
        .await
    ));
    ent.discipline_gel_geste_for_actor(
        etab,
        dir.0,
        dir.1,
        g.id,
        GesteGel::Lever {
            motif: "Recours rejeté par décision du recteur, notifiée à la famille.".into(),
        },
    )
    .await
    .expect("levée");
    assert!(refuse(
        ent.discipline_gel_geste_for_actor(
            etab,
            dir.0,
            dir.1,
            g.id,
            GesteGel::Revoir { revue_le: revue }
        )
        .await
    ));
    // L'attestation n'existe que pour une sanction effacée.
    assert!(refuse(
        ent.discipline_attestation_effacement_for_actor(etab, dir.0, dir.1, s)
            .await
    ));
    let r = ent
        .discipline_effacer_echues_d3(etab, due, None)
        .await
        .unwrap();
    assert!(r.effacees.contains(&s), "{r:?}");
    assert_eq!(etat_sanction(&ent, s).await, "effacee");

    // Les textes ont été déplacés dans l'archive, scellés : jamais en clair en base.
    assert!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_archive_texte WHERE sanction_id = $1",
            s
        )
        .await
            >= 3
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_archive_texte WHERE sanction_id = $1 AND texte NOT LIKE 'enc:v1:%'", s).await,
        0
    );
    let clair: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_dis_archive_texte WHERE texte LIKE '%' || $1 || '%'",
    )
    .bind("surveillant")
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(clair, 0);
    let faits: String =
        sqlx::query_scalar("SELECT faits_reproches FROM ent_dis_procedure WHERE id = $1")
            .bind(p)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(faits, "Contenu effacé (R511-13 IV).");
    // L'archive est figée.
    assert!(sqlx::query(
        "UPDATE ent_dis_archive_texte SET colonne = 'autre_col' WHERE sanction_id = $1"
    )
    .bind(s)
    .execute(ent.pool_verif())
    .await
    .is_err());

    // Consultation : la direction, sur motif tracé ; ni la vie scolaire ni un professeur.
    assert!(interdit(
        ent.discipline_consulter_archive_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            lea,
            MotifConsultation::Contentieux
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_consulter_archive_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            lea,
            MotifConsultation::Contentieux
        )
        .await
    ));
    let a = ent
        .discipline_consulter_archive_for_actor(
            etab,
            dir.0,
            dir.1,
            lea,
            MotifConsultation::Contentieux,
        )
        .await
        .expect("archive");
    assert!(
        a.iter()
            .any(|x| x.objet_type == "sanction" && x.texte.as_deref() == Some(MOTIVATION)),
        "{a:?}"
    );
    assert!(a
        .iter()
        .any(|x| x.objet_type == "procedure" && x.texte.as_deref() == Some(FAITS)));
    assert!(a
        .iter()
        .all(|x| x.sort_final_le > jour.checked_add_months(Months::new(119)).unwrap()));
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1 AND action = 'archive_consultee' AND motif_code = 'contentieux'", lea).await,
        1
    );
    // Un autre établissement n'ouvre rien.
    let autre = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    assert!(ent
        .discipline_consulter_archive_for_actor(
            autre.etablissement_id,
            autre.direction.user_id,
            "direction",
            lea,
            MotifConsultation::Contentieux
        )
        .await
        .is_err());

    // Attestation : catégorie, dates et motif, jamais un texte.
    let att = ent
        .discipline_attestation_effacement_for_actor(etab, dir.0, dir.1, s)
        .await
        .expect("attestation");
    assert_eq!(att.motif, "delai_reglementaire");
    assert!(
        !att.texte.contains("surveillant") && att.texte.contains("R511-13 IV"),
        "{}",
        att.texte
    );
    let t = ent
        .discipline_effacements_for_actor(etab, dir.0, dir.1, None)
        .await
        .unwrap();
    assert!(t
        .faits
        .iter()
        .any(|f| f.sanction_id == s && f.motif == "delai_reglementaire"));

    // Sort final : dix ans plus tard, le texte est éliminé, la ligne reste.
    let r = ent
        .discipline_d7_quotidienne(etab, jour.checked_add_months(Months::new(121)).unwrap())
        .await
        .unwrap();
    assert!(r.archives_eliminees >= 3, "{r:?}");
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_archive_texte WHERE sanction_id = $1 AND texte IS NOT NULL", s).await, 0);
    let a = ent
        .discipline_consulter_archive_for_actor(
            etab,
            dir.0,
            dir.1,
            lea,
            MotifConsultation::ControleDpo,
        )
        .await
        .unwrap();
    assert!(
        !a.is_empty()
            && a.iter()
                .all(|x| x.texte.is_none() && x.elimine_le.is_some())
    );
}

// ─── T2. Demande d'effacement : titulaire, refus motivé, puis silence de deux mois ───────────────────────────

#[tokio::test]
async fn d7_demande_effacement_refus_puis_silence() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let parent = (cast.parent_lea.user_id, "parent");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let demande = |eleve: Option<Uuid>| DemanderEffacement {
        eleve_id: eleve,
        qualite: None,
        demandee_le: None,
        nouvel_etablissement: Some("Lycée Victor-Hugo".into()),
    };

    // Rien à effacer : refusé.
    assert!(refuse(
        ent.discipline_demander_effacement_for_actor(etab, parent.0, parent.1, demande(Some(lea)))
            .await
    ));
    let (_, s, _) = avertissement_notifie(&ent, &cast, lea, None).await;
    // Le parent d'un autre élève ne demande rien pour celui-ci.
    assert!(interdit(
        ent.discipline_demander_effacement_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            demande(Some(lea))
        )
        .await
    ));
    let d = ent
        .discipline_demander_effacement_for_actor(etab, parent.0, parent.1, demande(Some(lea)))
        .await
        .expect("demande");
    assert_eq!(
        d.reponse_due_le,
        jour.checked_add_months(Months::new(2)).unwrap()
    );
    assert_eq!(d.qualite, "titulaire");
    assert!(
        refuse(
            ent.discipline_demander_effacement_for_actor(
                etab,
                parent.0,
                parent.1,
                demande(Some(lea))
            )
            .await
        ),
        "une seule ouverte"
    );
    assert_eq!(
        ent.discipline_mes_demandes_effacement_for_actor(etab, parent.0, parent.1)
            .await
            .unwrap()
            .len(),
        1
    );

    // Décider : direction seule ; un refus se motive.
    assert!(interdit(
        ent.discipline_decider_demande_for_actor(etab, cast.cpe.user_id, "cpe", d.id, true, None)
            .await
    ));
    assert!(refuse(
        ent.discipline_decider_demande_for_actor(etab, dir.0, dir.1, d.id, false, None)
            .await
    ));
    let d = ent
        .discipline_decider_demande_for_actor(
            etab,
            dir.0,
            dir.1,
            d.id,
            false,
            Some("Procédure contentieuse annoncée par la famille de la victime : effacement différé.".into()),
        )
        .await
        .expect("refus");
    assert_eq!(d.decision.as_deref(), Some("refusee"));
    assert_eq!(etat_sanction(&ent, s).await, "notifiee");
    assert!(
        refuse(
            ent.discipline_decider_demande_for_actor(etab, dir.0, dir.1, d.id, true, None)
                .await
        ),
        "décision figée"
    );

    // Nouvelle demande, saisie par la direction (écrit reçu) : datée au plus trois jours avant, jamais dans le futur.
    let saisie = |le: NaiveDate| DemanderEffacement {
        eleve_id: Some(lea),
        qualite: Some(QualiteDemandeur::Titulaire),
        demandee_le: Some(le),
        nouvel_etablissement: None,
    };
    assert!(refuse(
        ent.discipline_demander_effacement_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(jour + Duration::days(1))
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_demander_effacement_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(jour - Duration::days(10))
        )
        .await
    ));
    let d2 = ent
        .discipline_demander_effacement_for_actor(etab, dir.0, dir.1, saisie(jour))
        .await
        .expect("saisie");

    // Silence : la veille de l'échéance rien ne bouge ; le lendemain, acceptation et effacement (motif « demande »).
    let r = ent
        .discipline_d7_quotidienne(etab, d2.reponse_due_le)
        .await
        .unwrap();
    assert_eq!(r.demandes_acceptees_silence, 0);
    assert_eq!(etat_sanction(&ent, s).await, "notifiee");
    let r = ent
        .discipline_d7_quotidienne(etab, d2.reponse_due_le + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(r.demandes_acceptees_silence, 1, "{r:?}");
    assert_eq!(r.demandes_executees, 1);
    assert_eq!(etat_sanction(&ent, s).await, "effacee");
    let motif: String =
        sqlx::query_scalar("SELECT motif FROM ent_dis_effacement WHERE sanction_id = $1")
            .bind(s)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(motif, "demande");
    let d2: (String, Option<i16>) = sqlx::query_as(
        "SELECT decision, sanctions_effacees FROM ent_dis_demande_effacement WHERE id = $1",
    )
    .bind(d2.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(d2, ("acceptee_silence".to_string(), Some(1)));
    // Idempotent.
    let r = ent
        .discipline_d7_quotidienne(etab, jour + Duration::days(90))
        .await
        .unwrap();
    assert_eq!((r.demandes_acceptees_silence, r.demandes_executees), (0, 0));

    // Élève devenu majeur : il demande lui-même, ses parents ne le font plus pour lui.
    let (_, s2, _) = avertissement_notifie(&ent, &cast, lea, None).await;
    majeur(&ent, etab, lea).await;
    assert!(refuse(
        ent.discipline_demander_effacement_for_actor(etab, parent.0, parent.1, demande(Some(lea)))
            .await
    ));
    if let Some(c) = cast
        .eleves
        .iter()
        .find(|e| e.id == lea)
        .and_then(|e| e.compte.as_ref())
    {
        let d3 = ent
            .discipline_demander_effacement_for_actor(etab, c.user_id, "eleve", demande(None))
            .await
            .expect("élève majeur");
        assert_eq!(d3.qualite, "eleve_majeur");
        let d3 = ent
            .discipline_decider_demande_for_actor(etab, dir.0, dir.1, d3.id, true, None)
            .await
            .expect("acceptation");
        assert_eq!(d3.sanctions_effacees, Some(1));
        assert_eq!(etat_sanction(&ent, s2).await, "effacee");
    }
}

// ─── T3. Terme de la scolarité : tout s'efface, sauf gel ─────────────────────────────────────────────────────

#[tokio::test]
async fn d7_fin_scolarite_apres_gel() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let tom = cast.eleve_tom_id;
    let dir = (cast.direction.user_id, "direction");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (_, s, _) = avertissement_notifie(&ent, &cast, tom, None).await;
    let g = ent
        .discipline_geler_for_actor(
            etab,
            dir.0,
            dir.1,
            GelerDossier {
                motif: MotifGel::Requisition,
                ..gel(tom)
            },
        )
        .await
        .unwrap();

    assert!(refuse(
        ent.discipline_constater_fin_scolarite_for_actor(
            etab,
            dir.0,
            dir.1,
            tom,
            jour + Duration::days(1)
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_constater_fin_scolarite_for_actor(etab, cast.cpe.user_id, "cpe", tom, jour)
            .await
    ));
    let f = ent
        .discipline_constater_fin_scolarite_for_actor(etab, dir.0, dir.1, tom, jour)
        .await
        .expect("constat");
    assert!(f.executee_le.is_none(), "gel : rien n'est effacé");
    assert_eq!(etat_sanction(&ent, s).await, "notifiee");
    assert!(refuse(
        ent.discipline_constater_fin_scolarite_for_actor(etab, dir.0, dir.1, tom, jour)
            .await
    ));
    let r = ent.discipline_d7_quotidienne(etab, jour).await.unwrap();
    assert_eq!((r.fins_scolarite_executees, r.gelees), (0, 1), "{r:?}");

    ent.discipline_gel_geste_for_actor(
        etab,
        dir.0,
        dir.1,
        g.id,
        GesteGel::Lever {
            motif: "Réquisition close : copie du dossier transmise, gel sans objet.".into(),
        },
    )
    .await
    .unwrap();
    let r = ent.discipline_d7_quotidienne(etab, jour).await.unwrap();
    assert_eq!(r.fins_scolarite_executees, 1, "{r:?}");
    assert_eq!(etat_sanction(&ent, s).await, "effacee");
    let motif: String =
        sqlx::query_scalar("SELECT motif FROM ent_dis_effacement WHERE sanction_id = $1")
            .bind(s)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(motif, "fin_scolarite");
}

// ─── T4. Contestation des faits, extraction sans les tiers, journal des accès ───────────────────────────────

#[tokio::test]
async fn d7_contestation_extraction_journal() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let tom = cast.eleve_tom_id;
    let dir = (cast.direction.user_id, "direction");
    let (p, s, due) = avertissement_notifie(&ent, &cast, lea, Some(tom)).await;

    // La famille destinataire conteste ; ni un professeur, ni la famille d'un autre élève.
    assert!(interdit(
        ent.discipline_contester_faits_for_actor(etab, cast.prof.user_id, "prof", p, CONTESTATION)
            .await
    ));
    assert!(interdit(
        ent.discipline_contester_faits_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            p,
            CONTESTATION
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_contester_faits_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            p,
            "Non."
        )
        .await
    ));
    let c = ent
        .discipline_contester_faits_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            p,
            CONTESTATION,
        )
        .await
        .expect("contestation");
    // Les faits ne changent pas ; la direction lit la contestation.
    let faits: String =
        sqlx::query_scalar("SELECT faits_reproches FROM ent_dis_procedure WHERE id = $1")
            .bind(p)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(faits, FAITS);
    assert_eq!(
        ent.discipline_contestations_faits_for_actor(etab, dir.0, dir.1, p)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(interdit(
        ent.discipline_contestations_faits_for_actor(etab, cast.cpe.user_id, "cpe", p)
            .await
    ));
    assert!(
        sqlx::query("UPDATE ent_dis_contestation_faits SET texte = 'autre texte' WHERE id = $1")
            .bind(c.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "ajout seul"
    );

    // Extraction : la direction ; jamais l'autre élève ni le témoin.
    assert!(interdit(
        ent.discipline_extraire_dossier_for_actor(etab, cast.cpe.user_id, "cpe", lea)
            .await
    ));
    let x = ent
        .discipline_extraire_dossier_for_actor(etab, dir.0, dir.1, lea)
        .await
        .expect("extraction");
    assert_eq!(x.sanctions.len(), 1);
    assert_eq!(x.sanctions[0].motivation.as_deref(), Some(MOTIVATION));
    assert_eq!(x.incidents.len(), 1);
    assert_eq!(x.incidents[0].role, "auteur_presume");
    assert_eq!(x.contestations.len(), 1);
    let json = serde_json::to_string(&x).unwrap();
    assert!(!json.contains(&tom.to_string()), "un tiers dans l'extrait");
    assert!(
        !json.contains("surveillant dans la cour, à la récréation")
            || x.sanctions[0].faits_reproches == FAITS
    );
    // Le témoin n'a aucun incident dans son propre extrait.
    let xt = ent
        .discipline_extraire_dossier_for_actor(etab, dir.0, dir.1, tom)
        .await
        .unwrap();
    assert!(xt.incidents.is_empty() && xt.sanctions.is_empty());

    // Journal des accès : l'extraction y figure, codée.
    let j = ent
        .discipline_journal_acces_for_actor(etab, dir.0, dir.1, lea)
        .await
        .expect("journal");
    assert!(
        j.iter()
            .any(|a| a.action == "dossier_extrait" && a.acteur_user_id == Some(dir.0)),
        "{j:?}"
    );
    assert!(j.iter().any(|a| a.objet_type == "procedure"));
    assert!(interdit(
        ent.discipline_journal_acces_for_actor(etab, cast.prof.user_id, "prof", lea)
            .await
    ));

    // À l'effacement, la contestation est vidée et archivée ; la famille ne conteste plus.
    let r = ent
        .discipline_effacer_echues_d3(etab, due, None)
        .await
        .unwrap();
    assert!(r.effacees.contains(&s));
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_contestation_faits WHERE procedure_id = $1 AND efface_le IS NOT NULL", p).await,
        1
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_archive_texte WHERE sanction_id = $1 AND objet_type = 'contestation_faits'", s).await,
        1
    );
    assert!(ent
        .discipline_contester_faits_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            p,
            CONTESTATION
        )
        .await
        .is_err());
    let x = ent
        .discipline_extraire_dossier_for_actor(etab, dir.0, dir.1, lea)
        .await
        .unwrap();
    assert_eq!(x.sanctions[0].etat, "effacee");
    assert_ne!(x.sanctions[0].motivation.as_deref(), Some(MOTIVATION));
}

// ─── T5. Purges à durée : observations et punitions, sauf gel ───────────────────────────────────────────────

#[tokio::test]
async fn d7_purges_a_duree() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let tom = cast.eleve_tom_id;
    let cpe = (cast.cpe.user_id, "cpe");
    let dir = (cast.direction.user_id, "direction");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    for e in [lea, tom] {
        ent.discipline_observer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            &[e],
            SensObservation::Negative,
            None,
            "Bavardages répétés en étude.",
            Some(false),
            None,
            Origine::Ecran,
        )
        .await
        .expect("observation");
    }
    let type_id = ent
        .discipline_types_punition_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.nature == NaturePunition::Excuse.code())
        .expect("type excuse")
        .id;
    ent.discipline_donner_punitions_for_actor(
        cpe.0,
        cpe.1,
        DonnerPunitions {
            etablissement_id: etab,
            type_id,
            eleves: vec![
                (lea, "Attitude irrespectueuse en étude.".into()),
                (tom, "Attitude irrespectueuse en étude.".into()),
            ],
            motif_interne: Some("Troisième fois cette semaine.".into()),
            travail: None,
            echeance: None,
            duree_minutes: None,
            incident_id: None,
            seance_id: None,
            origine: Origine::Ecran,
        },
    )
    .await
    .expect("punitions");
    ent.discipline_geler_for_actor(etab, dir.0, dir.1, gel(tom))
        .await
        .unwrap();

    // Avant la durée : rien.
    let r = ent.discipline_d7_quotidienne(etab, jour).await.unwrap();
    assert_eq!((r.observations_purgees, r.punitions_purgees), (0, 0));
    // Deux années scolaires plus tard : Léa purgée, Tom gelé conservé.
    let plus_tard = jour.checked_add_months(Months::new(25)).unwrap();
    let r = ent
        .discipline_d7_quotidienne(etab, plus_tard)
        .await
        .unwrap();
    assert_eq!(
        (r.observations_purgees, r.punitions_purgees),
        (1, 1),
        "{r:?}"
    );
    let obs: (String, bool) = sqlx::query_as(
        "SELECT texte, purge_le IS NOT NULL FROM ent_dis_observation WHERE eleve_id = $1",
    )
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        obs,
        (
            "Contenu purgé (durée de conservation échue).".to_string(),
            true
        )
    );
    let pun: (String, Option<String>) = sqlx::query_as(
        "SELECT motif_famille, motif_interne FROM ent_dis_punition WHERE eleve_id = $1",
    )
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        pun,
        (
            "Contenu purgé (durée de conservation échue).".to_string(),
            None
        )
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_observation WHERE eleve_id = $1 AND purge_le IS NULL",
            tom
        )
        .await,
        1,
        "gel : conservée"
    );
    // Une ligne purgée ne bouge plus ; la passe suivante ne trouve rien.
    assert!(sqlx::query(
        "UPDATE ent_dis_observation SET visible_famille = true WHERE eleve_id = $1"
    )
    .bind(lea)
    .execute(ent.pool_verif())
    .await
    .is_err());
    let r = ent
        .discipline_d7_quotidienne(etab, plus_tard)
        .await
        .unwrap();
    assert_eq!((r.observations_purgees, r.punitions_purgees), (0, 0));
}

// ─── T6 (contre-revue E1, M2). Sanction réformée sur recours : l'annulée et la nouvelle s'effacent ──────────

#[tokio::test]
async fn d7_sanction_reformee_et_annulee_s_effacent() {
    use crate::discipline_d5::{FormerRecours, TrancherRecours};
    use ent_discipline::{AuteurRecours, IssueRecours, NatureRecours};
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (p, s, due) = avertissement_notifie(&ent, &cast, lea, None).await;

    // Recours gracieux : le chef réforme sa décision. L'ancienne est annulée, la nouvelle la remplace (même procédure).
    let rec = ent
        .discipline_former_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            FormerRecours {
                sanction_id: s,
                nature: NatureRecours::Gracieux,
                auteur: AuteurRecours::Representant,
                forme_le: jour,
            },
        )
        .await
        .expect("recours");
    let fin = ent
        .discipline_trancher_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            rec.id,
            TrancherRecours {
                issue: IssueRecours::Reformee,
                issue_le: jour,
                motif: "Réexamen à la demande de la famille : la motivation est reprise.".into(),
                reforme: Some(avertissement()),
            },
        )
        .await
        .expect("réforme");
    let s2 = fin.sanction_nouvelle_id.expect("nouvelle sanction");
    assert_eq!(etat_sanction(&ent, s).await, "annulee");
    let due2: NaiveDate =
        sqlx::query_scalar("SELECT efface_prevu_le FROM ent_dis_sanction WHERE id = $1")
            .bind(s2)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();

    // À l'échéance, les deux s'effacent : l'annulée ne bloque ni la passe ni l'unicité de la sanction en vigueur.
    let r = ent
        .discipline_effacer_echues_d3(etab, due.max(due2), None)
        .await
        .expect("passe d'effacement");
    assert!(r.effacees.contains(&s) && r.effacees.contains(&s2), "{r:?}");
    assert_eq!(etat_sanction(&ent, s).await, "effacee");
    assert_eq!(etat_sanction(&ent, s2).await, "effacee");
    // Le motif d'annulation (texte libre) est archivé, scellé, puis vidé comme la motivation.
    let motif: String =
        sqlx::query_scalar("SELECT annulee_motif FROM ent_dis_sanction WHERE id = $1")
            .bind(s)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(motif, "Contenu effacé (R511-13 IV).");
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_archive_texte WHERE sanction_id = $1 AND colonne = 'annulee_motif'", s).await,
        1
    );
    let faits: String =
        sqlx::query_scalar("SELECT faits_reproches FROM ent_dis_procedure WHERE id = $1")
            .bind(p)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(faits, "Contenu effacé (R511-13 IV).");
    // Une sanction effacée ne se « fait plus état » : plus de dossier d'appel (seule l'archive, sur motif tracé).
    assert!(refuse(
        ent.discipline_dossier_appel_for_actor(etab, dir.0, dir.1, s2)
            .await
    ));
    assert!(refuse(
        ent.discipline_dossier_appel_for_actor(etab, dir.0, dir.1, s)
            .await
    ));
}

// ─── T7 (contre-revue M3). Interdiction de communication : ni demande, ni contestation, ni suivi ─────────────

#[tokio::test]
async fn d7_parent_sous_interdiction_de_communication() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let parent = (cast.parent_lea.user_id, "parent");
    let (p, _, _) = avertissement_notifie(&ent, &cast, lea, None).await;
    let demande = DemanderEffacement {
        eleve_id: Some(lea),
        qualite: None,
        demandee_le: None,
        nouvel_etablissement: Some("Lycée Victor-Hugo".into()),
    };
    // Avant l'interdiction : le titulaire dépose et suit sa demande, et conteste les faits.
    ent.discipline_demander_effacement_for_actor(etab, parent.0, parent.1, demande.clone())
        .await
        .expect("demande");
    assert_eq!(
        ent.discipline_mes_demandes_effacement_for_actor(etab, parent.0, parent.1)
            .await
            .unwrap()
            .len(),
        1
    );
    ent.discipline_contester_faits_for_actor(etab, parent.0, parent.1, p, CONTESTATION)
        .await
        .expect("contestation");

    // Interdiction de communication posée contre ce parent (socle 4).
    let personne: Uuid = sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(lea)
        .bind(parent.0)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, $4, ARRAY['communication'], 'decision_etablissement', 'Aucune information', '2026-01-01', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lea)
    .bind(personne)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    // Plus rien : ni nouvelle demande (pas d'oracle « rien à effacer »), ni suivi, ni contestation, ni lecture.
    assert!(interdit(
        ent.discipline_demander_effacement_for_actor(etab, parent.0, parent.1, demande)
            .await
    ));
    assert!(ent
        .discipline_mes_demandes_effacement_for_actor(etab, parent.0, parent.1)
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.discipline_contester_faits_for_actor(etab, parent.0, parent.1, p, CONTESTATION)
            .await
    ));
    assert!(interdit(
        ent.discipline_contestations_faits_for_actor(etab, parent.0, parent.1, p)
            .await
    ));
}
