//! Socle 13, lot D3 : procédure disciplinaire complète, éprouvée contre PostgreSQL (labo).
//!
//! Le parcours d'abord, de l'incident à l'effacement : la vie scolaire demande, la direction engage (obligation
//! d'engager calculée depuis la catégorie du fait), l'information préalable part à l'élève et à son représentant
//! légal (mineur), la notification n'est effective que quand **tous** les destinataires dus l'ont reçue, la décision
//! est refusée avant la fin du délai de défense, la sanction est contrôlée (exclusion de huit jours au plus,
//! motivation), notifiée, lue par la famille avec « vos droits », puis effacée en profondeur à l'échéance. Ensuite la
//! mesure conservatoire, le classement, la demande écrite de saisine, les droits par action, les gardes de la base
//! et la RLS stricte. Chaque test travaille dans un **établissement supplémentaire**.

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use crate::discipline_d3::{
    Decision, Defense, EmettrePiece, EngagerProcedure, MesureConservatoire, Remise,
};
use chrono::{Duration, Utc};
use ent_discipline::procedures::{GesteProcedure, MENTION_DROIT_DE_SE_TAIRE};
use ent_discipline::{
    CategorieSanction, EtatRemise, FondementMesure, Gravite, LieuType, ModeRemise, NatureDefense,
    NaturePieceProcedure, Origine, Precision, RoleImplique, Sursis,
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
    "Propos insultants adressés à un surveillant dans la cour, à la récréation du matin.";
const MOTIVATION: &str =
    "Les propos tenus envers un membre du personnel sont établis et reconnus ; ils portent atteinte au respect dû à chacun.";

/// Incident déclaré par la CPE, l'élève auteur présumé, rangé dans la catégorie `code` (code ScolIA).
async fn incident(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, code: Option<&str>) -> Uuid {
    let categories = match code {
        Some(c) => vec![
            ent.discipline_categories_for_actor(cast.etablissement_id, cast.cpe.user_id, "cpe")
                .await
                .unwrap()
                .into_iter()
                .find(|x| x.code_scolia == c)
                .unwrap_or_else(|| panic!("catégorie {c}"))
                .id,
        ],
        None => vec![],
    };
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
            categories,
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

fn engager(
    cast: &LaboCast,
    eleve: Uuid,
    incidents: Vec<Uuid>,
    demande: Option<Uuid>,
) -> EngagerProcedure {
    EngagerProcedure {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        incident_ids: incidents,
        faits_reproches: FAITS.into(),
        demande_id: demande,
        origine: Origine::Ecran,
    }
}

fn piece(nature: NaturePieceProcedure, mode: ModeRemise) -> EmettrePiece {
    EmettrePiece {
        nature,
        mode,
        modes: vec![],
        proteges: vec![],
    }
}

fn remise(etat: EtatRemise) -> Remise {
    Remise {
        etat,
        le: None,
        numero_envoi: None,
        preuve_document_id: None,
        temoin_user_id: None,
    }
}

fn decision(
    categorie: CategorieSanction,
    duree: Option<i16>,
    debut: Option<chrono::NaiveDate>,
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

/// Le temps passe : le délai de défense est écoulé (la base laisse la date de décision possible avancer, jamais
/// la notification).
async fn delai_ecoule(ent: &PgEnt, etab: Uuid, procedure: Uuid) {
    let hier = ent.aujourdhui_etablissement(etab).await.unwrap() - Duration::days(1);
    sqlx::query("UPDATE ent_dis_procedure SET decision_possible_le = $2 WHERE id = $1")
        .bind(procedure)
        .bind(hier)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

async fn titres(
    ent: &PgEnt,
    cast: &LaboCast,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
) -> Vec<String> {
    ent.chronologie_eleve_for_actor(cast.etablissement_id, acteur, role, eleve, 500)
        .await
        .map(|v| v.into_iter().map(|e| e.titre).collect())
        .unwrap_or_default()
}

// ─── T1. Parcours complet d'un élève mineur, de la demande à l'effacement ────────────────────────────────────

#[tokio::test]
async fn d3_parcours_complet_mineur() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let inc = incident(&ent, &cast, lea, Some("violence_verbale_personnel")).await;

    // Engagement dû (R421-10-1 a) : la direction le voit dans sa file.
    let dus = ent
        .discipline_engagements_dus_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(
        dus.iter()
            .any(|d| d.incident_id == inc && d.eleve_id == lea && d.engagement == Some("a")),
        "{dus:?}"
    );

    // La CPE demande, elle n'engage pas.
    let dem = ent
        .discipline_demander_procedure_for_actor(
            etab,
            cpe.0,
            cpe.1,
            lea,
            Some(inc),
            "Propos graves, déjà deux rappels.",
        )
        .await
        .expect("demande de la vie scolaire");
    assert!(interdit(
        ent.discipline_engager_procedure_for_actor(
            cpe.0,
            cpe.1,
            engager(&cast, lea, vec![inc], None)
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_engager_procedure_for_actor(
            cast.prof.user_id,
            "prof",
            engager(&cast, lea, vec![inc], None)
        )
        .await
    ));

    let p = ent
        .discipline_engager_procedure_for_actor(
            dir.0,
            dir.1,
            engager(&cast, lea, vec![inc], Some(dem.id)),
        )
        .await
        .expect("engagement");
    assert!(p.numero.starts_with("PROC-"), "{}", p.numero);
    assert_eq!(p.engagement_obligatoire, Some("a"));
    assert!(p.destinataires.iter().any(|d| d.qualite == "eleve"));
    assert!(
        p.destinataires.iter().any(
            |d| d.qualite == "representant_legal" && d.user_id == Some(cast.parent_lea.user_id)
        ),
        "mineur : le représentant légal est destinataire : {:?}",
        p.destinataires
    );
    // Non bis in idem : le même fait ne fonde pas une seconde procédure ; la demande est close.
    assert!(refuse(
        ent.discipline_engager_procedure_for_actor(
            dir.0,
            dir.1,
            engager(&cast, lea, vec![inc], None)
        )
        .await
    ));
    assert!(!ent
        .discipline_engagements_dus_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap()
        .iter()
        .any(|d| d.incident_id == inc));
    assert!(ent
        .discipline_demandes_procedure_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap()
        .iter()
        .all(|d| d.id != dem.id));

    // Décider avant l'information préalable : refusé, avec ce qui manque.
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert!(!v.avant_de_decider.is_empty());
    assert!(refuse(
        ent.discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            decision(CategorieSanction::Avertissement, None, None)
        )
        .await
    ));
    // La famille ne voit rien tant qu'aucune pièce ne lui est adressée.
    assert!(ent
        .discipline_procedures_famille_d3_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap()
        .is_empty());

    // Information préalable : élève en main propre, représentant en recommandé.
    let rep = p
        .destinataires
        .iter()
        .find(|d| d.qualite == "representant_legal")
        .unwrap()
        .id;
    let info = ent
        .discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            EmettrePiece {
                nature: NaturePieceProcedure::InformationPrealable,
                mode: ModeRemise::RemiseMainPropre,
                modes: vec![(rep, ModeRemise::Recommande)],
                proteges: vec![],
            },
        )
        .await
        .expect("information préalable");
    assert_eq!(info.exemplaires.len(), p.destinataires.len(), "{info:?}");
    let contenu: String = sqlx::query_scalar("SELECT contenu FROM ent_dis_piece WHERE id = $1")
        .bind(info.piece_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        contenu.contains(MENTION_DROIT_DE_SE_TAIRE),
        "droit de se taire (R511-12-1)"
    );
    // Un courriel n'est pas un mode admis pour l'information préalable.
    assert!(refuse(
        ent.discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            piece(
                NaturePieceProcedure::InformationPrealable,
                ModeRemise::Courriel
            )
        )
        .await
    ));

    // La famille partie lit les faits et « vos droits » ; une autre famille ne lit rien.
    let fam = ent
        .discipline_procedures_famille_d3_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert_eq!(fam.len(), 1);
    assert_eq!(fam[0].faits_reproches.as_deref(), Some(FAITS));
    assert!(fam[0].peut_deposer);
    assert!(fam[0].pieces.iter().all(|x| !x.vos_droits.is_empty()));
    assert!(ent
        .discipline_procedure_famille_for_actor(etab, cast.parent_tom.user_id, "parent", p.id)
        .await
        .is_err());
    assert!(interdit(
        ent.discipline_procedure_for_actor(etab, cast.parent_lea.user_id, "parent", p.id)
            .await
    ));

    // Remise : l'élève en main propre, le recommandé du représentant présenté puis non réclamé.
    let ex_eleve = info
        .exemplaires
        .iter()
        .find(|x| x.qualite == "eleve")
        .unwrap()
        .id;
    let ex_rep = info
        .exemplaires
        .iter()
        .find(|x| x.qualite == "representant_legal")
        .unwrap()
        .id;
    let adm = (cast.administratif.user_id, "administratif");
    ent.discipline_enregistrer_remise_for_actor(
        etab,
        adm.0,
        adm.1,
        ex_eleve,
        remise(EtatRemise::Distribuee),
    )
    .await
    .expect("remise en main propre");
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert!(
        v.frise.notification_effective_le.is_none(),
        "un seul destinataire sur deux : pas encore notifiée"
    );
    // Le refus de signer exige un témoin, et l'état d'un recommandé suit la poste.
    assert!(refuse(
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            adm.0,
            adm.1,
            ex_rep,
            remise(EtatRemise::Refusee)
        )
        .await
    ));
    ent.discipline_enregistrer_remise_for_actor(
        etab,
        adm.0,
        adm.1,
        ex_rep,
        remise(EtatRemise::Presentee),
    )
    .await
    .unwrap();
    let r = ent
        .discipline_enregistrer_remise_for_actor(
            etab,
            adm.0,
            adm.1,
            ex_rep,
            remise(EtatRemise::NonReclamee),
        )
        .await
        .expect("non réclamé");
    assert!(
        r.date_retenue.is_some() && r.date_retenue == r.presentee_le,
        "un pli non réclamé vaut à sa présentation"
    );
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert!(v.frise.notification_effective_le.is_some(), "{:?}", v.frise);
    let possible = v
        .frise
        .decision_possible_le
        .expect("date de décision possible");
    assert!(
        possible > ent.aujourdhui_etablissement(etab).await.unwrap(),
        "délai de défense de deux jours"
    );

    // Défense : entretien avec interprète ; observations écrites de la famille.
    ent.discipline_enregistrer_defense_for_actor(
        etab,
        dir.0,
        dir.1,
        p.id,
        Defense {
            nature: NatureDefense::Orale,
            texte: Some("L'élève reconnaît les propos et présente des excuses.".into()),
            presents: Some("Chef d'établissement, élève, représentant légal".into()),
            copie_remise: None,
            document_id: None,
            tenue_le: None,
            interprete: Some(("Interprète de la mairie".into(), "arabe".into())),
        },
    )
    .await
    .expect("défense orale");
    ent.discipline_deposer_observations_for_actor(
        etab,
        cast.parent_lea.user_id,
        "parent",
        p.id,
        NatureDefense::Ecrite,
        "Nous souhaitons rappeler le contexte : notre enfant traverse une période difficile.",
    )
    .await
    .expect("observations de la famille");
    assert!(interdit(
        ent.discipline_deposer_observations_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            p.id,
            NatureDefense::Ecrite,
            "Texte."
        )
        .await
    ));

    // Avant la fin du délai : refus. Le délai écoulé : la sanction est contrôlée.
    assert!(refuse(
        ent.discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            decision(CategorieSanction::Avertissement, None, None)
        )
        .await
    ));
    delai_ecoule(&ent, etab, p.id).await;
    let demain = ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(1);
    assert!(
        refuse(
            ent.discipline_decider_for_actor(
                etab,
                dir.0,
                dir.1,
                p.id,
                decision(
                    CategorieSanction::ExclusionEtablissement,
                    Some(9),
                    Some(demain)
                )
            )
            .await
        ),
        "huit jours au plus"
    );
    assert!(
        refuse(
            ent.discipline_decider_for_actor(
                etab,
                dir.0,
                dir.1,
                p.id,
                decision(CategorieSanction::ExclusionDefinitive, None, None)
            )
            .await
        ),
        "hors compétence du chef"
    );
    let mut courte = decision(CategorieSanction::Blame, None, None);
    courte.motivation = "Trop court.".into();
    assert!(refuse(
        ent.discipline_decider_for_actor(etab, dir.0, dir.1, p.id, courte)
            .await
    ));
    assert!(interdit(
        ent.discipline_decider_for_actor(
            etab,
            cpe.0,
            cpe.1,
            p.id,
            decision(CategorieSanction::Avertissement, None, None)
        )
        .await
    ));
    let s = ent
        .discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            decision(
                CategorieSanction::ExclusionEtablissement,
                Some(3),
                Some(demain),
            ),
        )
        .await
        .expect("décision")
        .sanction;
    assert!(s.numero.starts_with("SAN-"));
    assert!(
        s.fin.unwrap() >= demain + Duration::days(2),
        "trois jours de classe"
    );
    assert!(s.efface_prevu_le.is_some());
    // La famille ne voit pas une décision tant qu'elle n'est pas notifiée.
    let fam = ent
        .discipline_procedure_famille_for_actor(etab, cast.parent_lea.user_id, "parent", p.id)
        .await
        .unwrap();
    assert!(fam.sanction.is_none());

    // Notification : l'exclusion exige main propre ou recommandé.
    assert!(refuse(
        ent.discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            piece(
                NaturePieceProcedure::NotificationSanction,
                ModeRemise::Coffre
            )
        )
        .await
    ));
    let notif = ent
        .discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            piece(
                NaturePieceProcedure::NotificationSanction,
                ModeRemise::RemiseMainPropre,
            ),
        )
        .await
        .expect("notification");
    for x in &notif.exemplaires {
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            adm.0,
            adm.1,
            x.id,
            remise(EtatRemise::Distribuee),
        )
        .await
        .unwrap();
    }
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert_eq!(v.etat, "notifiee");
    let sv = v.sanction.as_ref().unwrap();
    assert_eq!(sv.etat, "notifiee");
    assert!(
        sv.recours_jusqu_au.is_some(),
        "EPLE : recours contentieux de deux mois"
    );
    let fam = ent
        .discipline_procedure_famille_for_actor(etab, cast.parent_lea.user_id, "parent", p.id)
        .await
        .unwrap();
    assert_eq!(
        fam.sanction.as_ref().unwrap().categorie,
        "exclusion_etablissement"
    );
    assert!(fam
        .pieces
        .iter()
        .any(|x| x.nature == "notification_sanction" && !x.vos_droits.is_empty()));
    // Procédure terminée : plus de geste.
    assert!(refuse(
        ent.discipline_terminer_procedure_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            GesteProcedure::Classer,
            Some("Erreur")
        )
        .await
    ));
    assert!(titres(&ent, &cast, cast.parent_lea.user_id, "parent", lea)
        .await
        .iter()
        .any(|t| t == "Décision disciplinaire"));
    // Événements et journal dans la transaction.
    assert!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.sanction_notifiee'", s.id).await == 1);
    // La famille est prévenue qu'un document l'attend, sans motif ni catégorie.
    let d = ent.distributeur(crate::outbox::ConfigDistribution {
        etablissement: Some(etab),
        ..Default::default()
    });
    d.distribuer_tout().await.unwrap();
    let avis: Vec<(String,)> = sqlx::query_as(
        "SELECT titre || ' ' || corps FROM ent_notification
          WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'discipline_procedure'",
    )
    .bind(etab)
    .bind(cast.parent_lea.user_id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(!avis.is_empty(), "la famille est prévenue");
    assert!(avis.iter().all(|a| !a.0.contains("exclusion")));
    assert!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1",
            p.id
        )
        .await
            >= 4
    );

    // Effacement R511-13 IV à l'échéance : en profondeur, et la famille ne voit plus rien.
    let loin = s.efface_prevu_le.unwrap() + Duration::days(1);
    let r = ent
        .discipline_effacer_echues_d3(etab, loin, None)
        .await
        .expect("effacement");
    assert!(r.effacees.contains(&s.id), "{r:?}");
    let (etat, motivation): (String, Option<String>) =
        sqlx::query_as("SELECT etat, motivation FROM ent_dis_sanction WHERE id = $1")
            .bind(s.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(etat, "effacee");
    assert!(!motivation.unwrap_or_default().contains("personnel"));
    let faits: String =
        sqlx::query_scalar("SELECT faits_reproches FROM ent_dis_procedure WHERE id = $1")
            .bind(p.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_ne!(faits, FAITS);
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_piece WHERE procedure_id = $1 AND contenu LIKE '%insultants%'", p.id).await, 0);
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_effacement WHERE sanction_id = $1",
            s.id
        )
        .await,
        1
    );
    assert!(ent
        .discipline_procedures_famille_d3_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .discipline_procedure_famille_for_actor(etab, cast.parent_lea.user_id, "parent", p.id)
        .await
        .is_err());
    for (u, r) in [(dir.0, dir.1), (cast.parent_lea.user_id, "parent")] {
        assert!(
            !titres(&ent, &cast, u, r, lea)
                .await
                .iter()
                .any(|t| t == "Décision disciplinaire" || t == "Procédure disciplinaire engagée"),
            "effacée : plus de trace dans la chronologie ({r})"
        );
    }
    // Rejouer : rien de plus.
    let r = ent
        .discipline_effacer_echues_d3(etab, loin, None)
        .await
        .unwrap();
    assert!(!r.effacees.contains(&s.id));
}

// ─── T2. Mesure conservatoire, classement, abandon, suspension ───────────────────────────────────────────────

#[tokio::test]
async fn d3_mesure_conservatoire_et_fins_sans_sanction() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let tom = cast.eleve_tom_id;
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();

    let p = ent
        .discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, tom, vec![], None))
        .await
        .unwrap();
    assert!(p.engagement_obligatoire.is_none());
    // Mesure conservatoire : bornée par le délai de défense, une seule active, la CPE ne la prononce pas.
    let m = |fin| MesureConservatoire {
        fondement: FondementMesure::DelaiDefense,
        fin,
        motif: "Protéger la victime le temps de la procédure.".into(),
        mode: ModeRemise::RemiseMainPropre,
        portee: ent_discipline::PorteeMesure::Etablissement,
    };
    assert!(refuse(
        ent.discipline_prononcer_mesure_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            m(aujourdhui + Duration::days(30))
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_prononcer_mesure_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            p.id,
            m(aujourdhui)
        )
        .await
    ));
    let mesure = ent
        .discipline_prononcer_mesure_for_actor(etab, dir.0, dir.1, p.id, m(aujourdhui))
        .await
        .expect("mesure");
    assert!(
        refuse(
            ent.discipline_prononcer_mesure_for_actor(etab, dir.0, dir.1, p.id, m(aujourdhui))
                .await
        ),
        "une seule active"
    );
    let encours = ent
        .discipline_procedures_en_cours_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(encours
        .iter()
        .any(|x| x.id == p.id && x.mesure_fin == Some(aujourdhui)));
    let levee = ent
        .discipline_lever_mesure_for_actor(
            etab,
            dir.0,
            dir.1,
            mesure.id,
            "Situation apaisée.",
            ModeRemise::RemiseMainPropre,
        )
        .await
        .expect("levée");
    assert!(levee.levee_le.is_some());

    // Information puis classement motivé : une pièce de classement est due à la famille.
    ent.discipline_emettre_piece_for_actor(
        etab,
        dir.0,
        dir.1,
        p.id,
        piece(
            NaturePieceProcedure::InformationPrealable,
            ModeRemise::RemiseMainPropre,
        ),
    )
    .await
    .unwrap();
    assert!(refuse(
        ent.discipline_terminer_procedure_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            GesteProcedure::SaisirConseil,
            None
        )
        .await
    ));
    let etat = ent
        .discipline_terminer_procedure_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            GesteProcedure::Classer,
            Some("Faits non établis après l'entretien."),
        )
        .await
        .expect("classement");
    assert_eq!(etat, "classee");
    let classement = ent
        .discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            piece(
                NaturePieceProcedure::Classement,
                ModeRemise::RemiseMainPropre,
            ),
        )
        .await
        .expect("pièce de classement");
    // Le témoin d'un refus de signer est un membre du personnel : un parent est écarté, le CPE est admis.
    let (ex, adm) = (classement.exemplaires[0].id, cast.administratif.user_id);
    let avec_temoin = |u| Remise {
        temoin_user_id: Some(u),
        ..remise(EtatRemise::Refusee)
    };
    let r = ent
        .discipline_enregistrer_remise_for_actor(
            etab,
            adm,
            "administratif",
            ex,
            avec_temoin(cast.parent_lea.user_id),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(_, m)) if m.contains("membre du personnel")),
        "{r:?}"
    );
    ent.discipline_enregistrer_remise_for_actor(
        etab,
        adm,
        "administratif",
        ex,
        avec_temoin(cast.cpe.user_id),
    )
    .await
    .expect("témoin du personnel");
    let fam = ent
        .discipline_procedure_famille_for_actor(etab, cast.parent_tom.user_id, "parent", p.id)
        .await
        .unwrap();
    assert!(fam.pieces.iter().any(|x| x.nature == "classement"));
    assert!(!fam.peut_deposer);

    // Suspension (poursuites pénales) puis reprise ; abandon libère le fait.
    let lea = cast.eleve_lea_id;
    let inc = incident(&ent, &cast, lea, None).await;
    let q = ent
        .discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, lea, vec![inc], None))
        .await
        .unwrap();
    assert_eq!(
        ent.discipline_terminer_procedure_for_actor(
            etab,
            dir.0,
            dir.1,
            q.id,
            GesteProcedure::Suspendre,
            Some("Plainte déposée.")
        )
        .await
        .unwrap(),
        "suspendue"
    );
    assert!(refuse(
        ent.discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            q.id,
            decision(CategorieSanction::Avertissement, None, None)
        )
        .await
    ));
    assert_eq!(
        ent.discipline_terminer_procedure_for_actor(
            etab,
            dir.0,
            dir.1,
            q.id,
            GesteProcedure::RecevoirDefense,
            None
        )
        .await
        .unwrap(),
        "engagee",
        "reprise"
    );
    assert_eq!(
        ent.discipline_terminer_procedure_for_actor(
            etab,
            dir.0,
            dir.1,
            q.id,
            GesteProcedure::Abandonner,
            Some("Élève parti.")
        )
        .await
        .unwrap(),
        "abandonnee"
    );
    ent.discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, lea, vec![inc], None))
        .await
        .expect("le fait libéré par l'abandon fonde une nouvelle procédure");
}

// ─── T3. Demande écrite de saisine : réponse dans les quinze jours, refus motivé ─────────────────────────────

#[tokio::test]
async fn d3_demande_de_saisine_et_refus_motive() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let lea = cast.eleve_lea_id;
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();

    assert!(interdit(
        ent.discipline_demander_saisine_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            lea,
            "Objet."
        )
        .await
    ));
    let d = ent
        .discipline_demander_saisine_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            lea,
            "Insultes répétées en cours, malgré deux punitions.",
        )
        .await
        .expect("demande écrite du professeur");
    assert_eq!(d.reponse_due_le, aujourdhui + Duration::days(15));
    assert!(interdit(
        ent.discipline_demandes_saisine_for_actor(etab, cast.prof.user_id, "prof")
            .await
    ));
    assert!(ent
        .discipline_demandes_saisine_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == d.id));
    let p = ent
        .discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, lea, vec![], None))
        .await
        .unwrap();
    assert!(
        refuse(
            ent.discipline_repondre_saisine_for_actor(etab, dir.0, dir.1, d.id, None, Some("Non."))
                .await
        ),
        "motivation"
    );
    let r = ent
        .discipline_repondre_saisine_for_actor(etab, dir.0, dir.1, d.id, None, Some(MOTIVATION))
        .await
        .expect("refus motivé");
    assert_eq!(r.reponse.as_deref(), Some("refus_motive"));
    assert!(refuse(
        ent.discipline_repondre_saisine_for_actor(etab, dir.0, dir.1, d.id, None, Some(MOTIVATION))
            .await
    ));
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_procedure_destinataire WHERE procedure_id = $1 AND qualite = 'demandeur'", p.id).await,
        1
    );
    // Une seconde demande, acceptée : la procédure passe au conseil et le chef ne décide plus seul.
    let d2 = ent
        .discipline_demander_saisine_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            lea,
            "Nouvelle demande écrite.",
        )
        .await
        .unwrap();
    let r2 = ent
        .discipline_repondre_saisine_for_actor(etab, dir.0, dir.1, d2.id, Some(p.id), None)
        .await
        .expect("saisine");
    assert_eq!(r2.procedure_id, Some(p.id));
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert_eq!(v.instance, "conseil");
    assert!(refuse(
        ent.discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            decision(CategorieSanction::Avertissement, None, None)
        )
        .await
    ));
    // Le choix « informer mes parents » est réservé à l'élève majeur.
    if let Some(c) = cast
        .eleves
        .iter()
        .find(|e| e.id == lea)
        .and_then(|e| e.compte.as_ref())
    {
        assert!(refuse(
            ent.discipline_choix_parents_majeur_for_actor(etab, c.user_id, "eleve", false)
                .await
        ));
    }
    assert!(interdit(
        ent.discipline_choix_parents_majeur_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            false
        )
        .await
    ));
}

// ─── T4. Coffre : notification seulement à l'ouverture sous authentification forte ────────────────────────────

#[tokio::test]
async fn d3_coffre_ouvert_sous_passkey() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let lea = cast.eleve_lea_id;
    let p = ent
        .discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, lea, vec![], None))
        .await
        .unwrap();
    let rep = p
        .destinataires
        .iter()
        .find(|d| d.qualite == "representant_legal")
        .unwrap()
        .id;
    let info = ent
        .discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            EmettrePiece {
                nature: NaturePieceProcedure::InformationPrealable,
                mode: ModeRemise::RemiseMainPropre,
                modes: vec![(rep, ModeRemise::Coffre)],
                proteges: vec![],
            },
        )
        .await
        .expect("information");
    let ex_rep = info
        .exemplaires
        .iter()
        .find(|x| x.qualite == "representant_legal")
        .unwrap();
    assert_eq!(ex_rep.mode, "coffre");
    // L'ouverture du coffre n'est jamais saisie par le personnel.
    assert!(refuse(
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            dir.0,
            dir.1,
            ex_rep.id,
            remise(EtatRemise::Distribuee)
        )
        .await
    ));
    // Lecture sans passkey : la pièce se lit, la notification ne court pas.
    ent.discipline_ouvrir_pieces_for_actor(etab, cast.parent_lea.user_id, "parent", p.id, false)
        .await
        .unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_dis_piece_emise WHERE id = $1")
        .bind(ex_rep.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "emise");
    ent.discipline_ouvrir_pieces_for_actor(etab, cast.parent_lea.user_id, "parent", p.id, true)
        .await
        .unwrap();
    let (etat, forte): (String, bool) = sqlx::query_as(
        "SELECT etat, authentification_forte FROM ent_dis_piece_emise WHERE id = $1",
    )
    .bind(ex_rep.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((etat.as_str(), forte), ("distribuee", true));
    // Le représentant seul ne suffit pas : l'élève doit aussi l'avoir reçue.
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert!(v.frise.notification_effective_le.is_none());
    let ex_eleve = info
        .exemplaires
        .iter()
        .find(|x| x.qualite == "eleve")
        .unwrap()
        .id;
    ent.discipline_enregistrer_remise_for_actor(
        etab,
        cast.administratif.user_id,
        "administratif",
        ex_eleve,
        remise(EtatRemise::Distribuee),
    )
    .await
    .unwrap();
    let v = ent
        .discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
        .await
        .unwrap();
    assert!(v.frise.notification_effective_le.is_some());
    // Le secrétariat suit les exemplaires sans lire les faits.
    assert!(ent
        .discipline_exemplaires_a_suivre_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif"
        )
        .await
        .is_ok());
    assert!(interdit(
        ent.discipline_procedure_for_actor(etab, cast.compta.user_id, "compta", p.id)
            .await
    ));
}

// ─── T5. Gardes de la base et RLS stricte ────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn d3_gardes_et_rls_stricte() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (_proprietaire, strict) = crate::tests_rls_stricte::proprietaire_et_strict(&url).await;
    let a = crate::tests_rls_stricte::seed_supplementaire(&strict).await;
    let b = crate::tests_rls_stricte::seed_supplementaire(&strict).await;
    let dir = (a.direction.user_id, "direction");
    let p = strict
        .discipline_engager_procedure_for_actor(
            dir.0,
            dir.1,
            engager(&a, a.eleve_lea_id, vec![], None),
        )
        .await
        .expect("engagement sous rôle strict");
    let info = strict
        .discipline_emettre_piece_for_actor(
            a.etablissement_id,
            dir.0,
            dir.1,
            p.id,
            piece(
                NaturePieceProcedure::InformationPrealable,
                ModeRemise::RemiseMainPropre,
            ),
        )
        .await
        .expect("information sous rôle strict");
    for (table, col, cible) in [
        ("ent_dis_procedure", "id", p.id),
        ("ent_dis_procedure_destinataire", "procedure_id", p.id),
        ("ent_dis_piece", "procedure_id", p.id),
        ("ent_dis_piece_emise", "procedure_id", p.id),
    ] {
        for (etab, attendu) in [(b.etablissement_id, false), (a.etablissement_id, true)] {
            let mut tx = crate::tenant_tx::TenantTx::begin(strict.pool(), etab)
                .await
                .unwrap();
            let n: i64 =
                sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE {col} = $1"))
                    .bind(cible)
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap();
            assert_eq!(n > 0, attendu, "{table} depuis {etab}");
        }
    }
    assert!(strict
        .discipline_procedure_for_actor(b.etablissement_id, b.direction.user_id, "direction", p.id)
        .await
        .is_err());

    // Gardes : rien ne se supprime, les faits notifiés et le contenu d'une pièce ne se réécrivent pas.
    let ent = &strict;
    for sql in [
        "DELETE FROM ent_dis_procedure WHERE id = $1",
        "UPDATE ent_dis_procedure SET faits_reproches = 'Autre chose' WHERE id = $1",
        "UPDATE ent_dis_procedure SET delai_defense_jours = 1 WHERE id = $1",
        "UPDATE ent_dis_procedure SET numero = 'X' WHERE id = $1",
    ] {
        let r = sqlx::query(sql).bind(p.id).execute(ent.pool_verif()).await;
        let code = r.err().and_then(|e| {
            e.as_database_error()
                .and_then(|d| d.code().map(|c| c.to_string()))
        });
        assert_eq!(code.as_deref(), Some("23514"), "{sql}");
    }
    let r = sqlx::query("UPDATE ent_dis_piece SET contenu = 'réécrit' WHERE id = $1")
        .bind(info.piece_id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "le contenu d'une pièce émise est figé");
    let r = sqlx::query("DELETE FROM ent_dis_piece_emise WHERE piece_id = $1")
        .bind(info.piece_id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "un exemplaire ne se supprime pas");
}

// ─── T6. Contre-revue D3 : interdiction de communication, notification protégée, effacement complet ─────────

/// Émet une pièce remise en main propre à tous ses destinataires et la distribue.
async fn emettre_et_remettre(
    ent: &PgEnt,
    cast: &LaboCast,
    procedure: Uuid,
    p: EmettrePiece,
) -> crate::discipline_d3::PieceEmise {
    let etab = cast.etablissement_id;
    let emise = ent
        .discipline_emettre_piece_for_actor(etab, cast.direction.user_id, "direction", procedure, p)
        .await
        .expect("pièce");
    for x in &emise.exemplaires {
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            x.id,
            remise(EtatRemise::Distribuee),
        )
        .await
        .expect("remise");
    }
    emise
}

async fn interdire_communication(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, parent: Uuid) -> Uuid {
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(cast.etablissement_id)
    .bind(eleve)
    .bind(parent)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, $4, ARRAY['communication'], 'decision_justice', 'Ne rien communiquer',
                 ent_aujourdhui_etab($2) - 1, $5)",
    )
    .bind(id)
    .bind(cast.etablissement_id)
    .bind(eleve)
    .bind(personne)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn d3_contre_revue_interdiction_protection_effacement() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let parent = cast.parent_lea.user_id;
    let dir = (cast.direction.user_id, "direction");
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();

    // E1. Procédure engagée, information remise : le parent la lit. Une interdiction de communication (juge) est
    // enregistrée : il ne lit plus rien, ne dépose plus rien, et une nouvelle procédure ne le compte pas parmi les
    // destinataires.
    let p = ent
        .discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, lea, vec![], None))
        .await
        .unwrap();
    let rep = p
        .destinataires
        .iter()
        .find(|d| d.qualite == "representant_legal" && d.user_id == Some(parent))
        .expect("représentant")
        .id;
    let mesure = ent
        .discipline_prononcer_mesure_for_actor(
            etab,
            dir.0,
            dir.1,
            p.id,
            MesureConservatoire {
                fondement: FondementMesure::DelaiDefense,
                fin: aujourdhui,
                motif: "Protéger la victime le temps de la procédure.".into(),
                mode: ModeRemise::RemiseMainPropre,
                portee: ent_discipline::PorteeMesure::Etablissement,
            },
        )
        .await
        .expect("mesure");
    emettre_et_remettre(
        &ent,
        &cast,
        p.id,
        piece(
            NaturePieceProcedure::InformationPrealable,
            ModeRemise::RemiseMainPropre,
        ),
    )
    .await;
    assert!(ent
        .discipline_procedure_famille_for_actor(etab, parent, "parent", p.id)
        .await
        .is_ok());
    let interdiction = interdire_communication(&ent, &cast, lea, parent).await;
    assert!(interdit(
        ent.discipline_procedure_famille_for_actor(etab, parent, "parent", p.id)
            .await
    ));
    assert!(ent
        .discipline_procedures_famille_d3_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.discipline_deposer_observations_for_actor(
            etab,
            parent,
            "parent",
            p.id,
            NatureDefense::Ecrite,
            "Nos observations."
        )
        .await
    ));
    let q = ent
        .discipline_engager_procedure_for_actor(dir.0, dir.1, engager(&cast, lea, vec![], None))
        .await
        .unwrap();
    assert!(
        q.destinataires.iter().all(|d| d.user_id != Some(parent)),
        "jamais une personne interdite : {:?}",
        q.destinataires
    );
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(interdiction)
        .bind(cast.direction.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.discipline_procedure_famille_for_actor(etab, parent, "parent", p.id)
            .await
            .is_ok(),
        "interdiction levée"
    );

    // E2. Notification protégée (R-DS40) : le parent visé lit la sanction sans ses dates d'exécution.
    delai_ecoule(&ent, etab, p.id).await;
    let demain = aujourdhui + Duration::days(1);
    ent.discipline_decider_for_actor(
        etab,
        dir.0,
        dir.1,
        p.id,
        decision(
            CategorieSanction::ExclusionEtablissement,
            Some(2),
            Some(demain),
        ),
    )
    .await
    .expect("décision");
    emettre_et_remettre(
        &ent,
        &cast,
        p.id,
        EmettrePiece {
            nature: NaturePieceProcedure::NotificationSanction,
            mode: ModeRemise::RemiseMainPropre,
            modes: vec![],
            proteges: vec![rep],
        },
    )
    .await;
    let fam = ent
        .discipline_procedure_famille_for_actor(etab, parent, "parent", p.id)
        .await
        .unwrap();
    let s = fam.sanction.as_ref().expect("sanction notifiée");
    assert_eq!(s.duree_jours, Some(2));
    assert!(
        s.debut.is_none() && s.fin.is_none(),
        "notification protégée : sans dates d'exécution ({s:?})"
    );

    // M2, M3. Effacement : le motif de la mesure conservatoire est vidé ; la vie scolaire ne relit plus la procédure.
    assert!(ent
        .discipline_procedure_for_actor(etab, cast.cpe.user_id, "cpe", p.id)
        .await
        .is_ok());
    let echeance: chrono::NaiveDate =
        sqlx::query_scalar("SELECT efface_prevu_le FROM ent_dis_sanction WHERE procedure_id = $1")
            .bind(p.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    ent.discipline_effacer_echues_d3(etab, echeance + Duration::days(1), None)
        .await
        .expect("effacement");
    let motif: String =
        sqlx::query_scalar("SELECT motif FROM ent_dis_mesure_conservatoire WHERE id = $1")
            .bind(mesure.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        !motif.contains("victime"),
        "motif de la mesure vidé : {motif}"
    );
    assert!(interdit(
        ent.discipline_procedure_for_actor(etab, cast.cpe.user_id, "cpe", p.id)
            .await
    ));
    assert!(
        ent.discipline_procedure_for_actor(etab, dir.0, dir.1, p.id)
            .await
            .is_ok(),
        "la direction garde la preuve"
    );
}

/// D-342 : l'enfant quitte l'espace famille du parent interdit de remise, mais sa procédure reste trouvable et lisible.
#[tokio::test]
async fn d3_le_parent_interdit_retrouve_sa_procedure() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (etab, lea, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    let objet = |id: Uuid, o: &'static str| {
        sqlx::query("UPDATE ent_eleve_interdiction SET objet = ARRAY[$2] WHERE id = $1")
            .bind(id)
            .bind(o)
            .execute(ent.pool_verif())
    };
    let trouve = || async {
        let l = ent
            .mes_enfants_pour(etab, parent, "parent", crate::UsageEnfants::Discipline)
            .await
            .unwrap();
        l.into_iter().find(|e| e.eleve.id == lea)
    };
    let interdiction = interdire_communication(&ent, &cast, lea, parent).await;
    objet(interdiction, "remise").await.unwrap();
    assert!(trouve().await.is_none(), "sans procédure, rien");
    let p = ent
        .discipline_engager_procedure_for_actor(
            cast.direction.user_id,
            "direction",
            engager(&cast, lea, vec![], None),
        )
        .await
        .unwrap();
    assert!(
        trouve().await.is_none(),
        "engagée, rien ne lui est encore adressé"
    );
    emettre_et_remettre(
        &ent,
        &cast,
        p.id,
        piece(
            NaturePieceProcedure::InformationPrealable,
            ModeRemise::RemiseMainPropre,
        ),
    )
    .await;
    let e = trouve().await.expect("convoqué, il trouve la procédure");
    assert!(
        e.eleve.classe.is_none() && !e.peut_voir_notes && !e.peut_voir_vs,
        "le nom, et rien d'autre"
    );
    assert!(ent
        .mes_enfants_for_parent(etab, parent, "parent")
        .await
        .unwrap()
        .iter()
        .all(|e| e.eleve.id != lea));
    assert_eq!(
        ent.discipline_procedures_famille_d3_for_actor(etab, parent, "parent", lea)
            .await
            .unwrap()
            .len(),
        1
    );
    objet(interdiction, "communication").await.unwrap();
    assert!(trouve().await.is_none(), "communication interdite");
}
