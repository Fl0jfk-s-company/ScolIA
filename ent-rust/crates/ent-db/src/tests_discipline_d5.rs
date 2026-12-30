//! Socle 13, lot D5 : conseil de discipline et recours, éprouvés contre PostgreSQL (labo).
//!
//! Une procédure portée devant le conseil n'est plus décidée par le chef seul. La séance se planifie au moins cinq
//! jours à l'avance ; la composition (quatorze sièges) écarte d'office le parent de l'élève concerné et se complète par
//! un suppléant ; les parties sont convoquées par recommandé ou contre signature, à temps, sinon la séance ne s'ouvre
//! pas. Faute de quorum, une seconde réunion se tient sous cinq à dix jours et délibère sans quorum. Les votes se
//! comptent à bulletin secret, avec voix prépondérante en cas de partage. La décision est notifiée le jour même, ouvre
//! un appel de huit jours au recteur ; le procès-verbal est signé deux fois puis copié au recteur. Un recours gèle le
//! dossier ; son issue (réforme, annulation) remplace ou annule la sanction et lève le gel. Chaque test travaille dans
//! un **établissement supplémentaire** ; les dates de séance passées sont posées en contournant les déclencheurs
//! (`session_replication_role`), faute d'horloge de test.

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use crate::discipline_d3::{Decision, EmettrePiece, EngagerProcedure, Remise};
use crate::discipline_d5::{
    AjouterMembre, Auditionner, Convoquer, DecisionConseil, FormerRecours, MotifReport,
    OuvrirSeance, PlanifierSeance, ReporterSeance, SiegeEntree, TrancherRecours, Voter,
};
use chrono::{Duration, NaiveDate, Utc};
use ent_discipline::{
    AuteurRecours, CategorieSanction, EtatRemise, FormationConseil, Gravite, InstanceSeance,
    IssueRecours, LieuType, ModeRemise, MotifDeport, NaturePieceProcedure, NatureRecours, Origine,
    Precision, QualiteAudition, QualiteMembre, RoleImplique, Sursis,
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
    "Violences physiques envers un camarade dans la cour, à la récréation de dix heures.";
const MOTIVATION: &str =
    "Les faits sont établis et d'une particulière gravité ; ils portent atteinte à l'intégrité d'un élève.";

/// Compte de connexion dans l'établissement, au profil donné.
async fn compte(ent: &PgEnt, etab: Uuid, role: &str, nom: &str) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
         VALUES ($1, $2, 'x', $3, now(), now())",
    )
    .bind(user)
    .bind(format!("d5-{user}@labo.invalid"))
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

async fn procedure_engagee(ent: &PgEnt, cast: &LaboCast, eleve: Uuid) -> Uuid {
    let inc = ent
        .discipline_declarer_incident_for_actor(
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
        .id;
    ent.discipline_engager_procedure_for_actor(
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
    .id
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

/// Pose une date passée (séance tenue aujourd'hui, convocations remises six jours avant) sans horloge de test.
async fn ramener_seance(ent: &PgEnt, seance: Uuid, convocations_il_y_a: Option<i64>) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_dis_seance SET debut = now() WHERE id = $1")
        .bind(seance)
        .execute(&mut *tx)
        .await
        .unwrap();
    if let Some(j) = convocations_il_y_a {
        sqlx::query(
            "UPDATE ent_dis_piece_emise x SET date_retenue = now() - make_interval(days => $2::int)
               FROM ent_dis_piece p WHERE p.id = x.piece_id AND p.seance_id = $1",
        )
        .bind(seance)
        .bind(j as i32)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
}

struct Conseil {
    /// Membres siégeant (14), dans l'ordre des qualités ; le dernier parent est le suppléant.
    membres: Vec<Uuid>,
    /// Membre « parent » qui est le représentant légal de l'élève poursuivi.
    parent_concerne: Uuid,
    /// Comptes des membres, dans le même ordre (`membres`).
    comptes: Vec<Uuid>,
}

/// Instance de collège : 14 sièges ; le parent de Léa siège parmi les titulaires, un suppléant le remplace.
async fn instance(ent: &PgEnt, cast: &LaboCast) -> Conseil {
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let m = |user_id, qualite, suppleant_de| AjouterMembre {
        user_id,
        qualite,
        suppleant_de,
        debut: None,
        fin: None,
    };
    let mut membres = Vec::new();
    let mut comptes = Vec::new();
    let ajouter = async |c: AjouterMembre| {
        let u = c.user_id;
        let v = ent
            .discipline_ajouter_membre_conseil_for_actor(etab, dir.0, dir.1, c)
            .await
            .expect("membre");
        (v.id, u)
    };
    let adjoint = compte(ent, etab, "direction", "Adjoint").await;
    let profs = [
        cast.prof.user_id,
        compte(ent, etab, "prof", "Prof B").await,
        compte(ent, etab, "prof", "Prof C").await,
        compte(ent, etab, "prof", "Prof D").await,
    ];
    let atss = compte(ent, etab, "accueil", "Agent").await;
    let parents = [
        compte(ent, etab, "parent", "Parent B").await,
        compte(ent, etab, "parent", "Parent C").await,
    ];
    let eleves = [
        compte(ent, etab, "eleve", "Élu A").await,
        compte(ent, etab, "eleve", "Élu B").await,
    ];
    let mut liste = vec![
        m(cast.direction.user_id, QualiteMembre::President, None),
        m(adjoint, QualiteMembre::Adjoint, None),
        m(cast.cpe.user_id, QualiteMembre::Cpe, None),
        m(cast.compta.user_id, QualiteMembre::Gestionnaire, None),
    ];
    for p in profs {
        liste.push(m(p, QualiteMembre::PersonnelEnseignement, None));
    }
    liste.push(m(atss, QualiteMembre::PersonnelAtss, None));
    for p in parents {
        liste.push(m(p, QualiteMembre::Parent, None));
    }
    for e in eleves {
        liste.push(m(e, QualiteMembre::Eleve, None));
    }
    for c in liste {
        let (id, u) = ajouter(c).await;
        membres.push(id);
        comptes.push(u);
    }
    let (parent_concerne, _) =
        ajouter(m(cast.parent_lea.user_id, QualiteMembre::Parent, None)).await;
    let suppleant = compte(ent, etab, "parent", "Parent suppléant").await;
    let (sup, _) = ajouter(m(suppleant, QualiteMembre::Parent, Some(parent_concerne))).await;
    membres.push(sup);
    comptes.push(suppleant);
    Conseil {
        membres,
        parent_concerne,
        comptes,
    }
}

// ─── T1. Du conseil saisi au recours réformé ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn d5_conseil_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let p = procedure_engagee(&ent, &cast, lea).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Saisine : décision de la direction ; la CPE ne saisit pas le conseil.
    assert!(interdit(
        ent.discipline_saisir_conseil_for_actor(etab, cast.cpe.user_id, "cpe", p)
            .await
    ));
    assert_eq!(
        ent.discipline_saisir_conseil_for_actor(etab, dir.0, dir.1, p)
            .await
            .expect("saisine"),
        "conseil_saisi"
    );
    assert!(refuse(
        ent.discipline_saisir_conseil_for_actor(etab, dir.0, dir.1, p)
            .await
    ));
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.conseil_saisi'", p).await, 1);

    // Membres : un compte siège dans un profil cohérent avec sa qualité, une seule fois.
    assert!(interdit(
        ent.discipline_membres_conseil_for_actor(etab, cast.prof.user_id, "prof", None)
            .await
    ));
    assert!(
        refuse(
            ent.discipline_ajouter_membre_conseil_for_actor(
                etab,
                dir.0,
                dir.1,
                AjouterMembre {
                    user_id: cast.parent_tom.user_id,
                    qualite: QualiteMembre::PersonnelEnseignement,
                    suppleant_de: None,
                    debut: None,
                    fin: None,
                }
            )
            .await
        ),
        "un parent ne siège pas au titre des personnels"
    );
    let c = instance(&ent, &cast).await;
    assert!(
        refuse(
            ent.discipline_ajouter_membre_conseil_for_actor(
                etab,
                dir.0,
                dir.1,
                AjouterMembre {
                    user_id: cast.cpe.user_id,
                    qualite: QualiteMembre::Cpe,
                    suppleant_de: None,
                    debut: None,
                    fin: None,
                }
            )
            .await
        ),
        "membre en double"
    );
    assert_eq!(
        ent.discipline_membres_conseil_for_actor(etab, dir.0, dir.1, None)
            .await
            .unwrap()
            .len(),
        15
    );

    // Planification : au moins cinq jours à l'avance.
    let plan = |debut| PlanifierSeance {
        instance: InstanceSeance::Conseil,
        formation: FormationConseil::College,
        debut,
        lieu: "Salle du conseil".into(),
        delocalisation_motif: None,
        procedures: vec![p],
    };
    assert!(refuse(
        ent.discipline_planifier_seance_for_actor(
            etab,
            dir.0,
            dir.1,
            plan(Utc::now() + Duration::days(2))
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_planifier_seance_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            plan(Utc::now() + Duration::days(6))
        )
        .await
    ));
    let s1 = ent
        .discipline_planifier_seance_for_actor(
            etab,
            dir.0,
            dir.1,
            plan(Utc::now() + Duration::days(6)),
        )
        .await
        .expect("séance");
    assert_eq!(s1.etat, "planifiee");
    assert!(s1.numero.starts_with("CD-"));
    // Le chef seul ne décide plus d'une procédure portée devant le conseil.
    assert!(refuse(
        ent.discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            p,
            decision(CategorieSanction::Avertissement, None, None)
        )
        .await
    ));

    // Composition : sans les sièges, pas de convocation ; le parent de Léa est écarté d'office (D511-34).
    let conv = || Convoquer {
        procedure_id: p,
        mode_parties: ModeRemise::Recommande,
        mode_membres: ModeRemise::Courriel,
        temoins: vec![],
    };
    assert!(refuse(
        ent.discipline_convoquer_for_actor(etab, dir.0, dir.1, s1.id, conv())
            .await
    ));
    let mut entrees: Vec<SiegeEntree> = c.membres[..13]
        .iter()
        .map(|m| SiegeEntree {
            membre_id: *m,
            deport: None,
            deport_detail: None,
        })
        .collect();
    entrees.push(SiegeEntree {
        membre_id: c.parent_concerne,
        deport: None,
        deport_detail: None,
    });
    let d = ent
        .discipline_arreter_composition_for_actor(etab, dir.0, dir.1, s1.id, entrees)
        .await
        .expect("composition");
    let deporte = d
        .sieges
        .iter()
        .find(|x| x.membre_id == c.parent_concerne)
        .unwrap();
    assert_eq!(
        deporte.deport_motif.as_deref(),
        Some(MotifDeport::ParentEleveConcerne.code())
    );
    assert!(deporte.deport_propose);
    assert_eq!(d.sieges_vacants.len(), 1, "{:?}", d.sieges_vacants);
    assert_eq!(d.sieges_vacants[0].qualite, QualiteMembre::Parent);
    assert!(
        refuse(
            ent.discipline_convoquer_for_actor(etab, dir.0, dir.1, s1.id, conv())
                .await
        ),
        "composition incomplète"
    );
    // « Autre » déport sans précision : refusé.
    assert!(refuse(
        ent.discipline_arreter_composition_for_actor(
            etab,
            dir.0,
            dir.1,
            s1.id,
            vec![SiegeEntree {
                membre_id: c.membres[13],
                deport: Some(MotifDeport::Autre),
                deport_detail: None
            }]
        )
        .await
    ));
    let d = ent
        .discipline_arreter_composition_for_actor(
            etab,
            dir.0,
            dir.1,
            s1.id,
            vec![SiegeEntree {
                membre_id: c.membres[13],
                deport: None,
                deport_detail: None,
            }],
        )
        .await
        .expect("suppléant");
    assert!(d.sieges_vacants.is_empty(), "{:?}", d.sieges_vacants);
    assert_eq!(d.quorum, 8);

    // Convocations : les parties par recommandé ou contre signature, jamais par courriel ; les membres par tout moyen.
    assert!(refuse(
        ent.discipline_convoquer_for_actor(
            etab,
            dir.0,
            dir.1,
            s1.id,
            Convoquer {
                mode_parties: ModeRemise::Courriel,
                ..conv()
            }
        )
        .await
    ));
    let x = ent
        .discipline_convoquer_for_actor(etab, dir.0, dir.1, s1.id, conv())
        .await
        .expect("convocations");
    assert!(x
        .iter()
        .any(|e| e.qualite == "eleve" && e.mode == "recommande"));
    assert_eq!(x.iter().filter(|e| e.qualite == "membre").count(), 14);
    assert!(x.iter().all(|e| e.destinataire_id != Uuid::nil()));
    // La convocation des parties (celle de l'élève), pas celle des membres émise dans la même transaction.
    let piece_eleve = x.iter().find(|e| e.qualite == "eleve").unwrap().piece_id;
    let contenu: String = sqlx::query_scalar(
        "SELECT contenu FROM ent_dis_piece WHERE id = $1 AND nature = 'convocation_conseil'",
    )
    .bind(piece_eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(contenu.contains("conseil de discipline"), "{contenu}");
    assert!(contenu.contains(ent_discipline::procedures::MENTION_DROIT_DE_SE_TAIRE));

    // Ouverture : jamais avant le jour de la séance, ni sur des convocations remises trop tard.
    let tous: Vec<Uuid> = d
        .sieges
        .iter()
        .filter(|x| x.deport_motif.is_none())
        .map(|x| x.id)
        .collect();
    let ouvrir = |presents: Vec<Uuid>| OuvrirSeance {
        secretaire_user_id: cast.prof.user_id,
        presents,
    };
    assert!(refuse(
        ent.discipline_ouvrir_seance_for_actor(etab, dir.0, dir.1, s1.id, ouvrir(tous.clone()))
            .await
    ));
    ramener_seance(&ent, s1.id, None).await;
    assert!(
        refuse(
            ent.discipline_ouvrir_seance_for_actor(etab, dir.0, dir.1, s1.id, ouvrir(tous.clone()))
                .await
        ),
        "convocations sans date retenue"
    );
    ramener_seance(&ent, s1.id, Some(6)).await;
    // Sept présents sur quatorze : pas de quorum, la séance ne s'ouvre pas.
    let sept: Vec<Uuid> = d
        .sieges
        .iter()
        .filter(|x| x.deport_motif.is_none())
        .take(7)
        .map(|x| x.id)
        .collect();
    let prof_siege = d
        .sieges
        .iter()
        .find(|x| x.user_id == cast.prof.user_id)
        .unwrap()
        .id;
    let mut sept = sept;
    if !sept.contains(&prof_siege) {
        sept.pop();
        sept.push(prof_siege);
    }
    assert!(refuse(
        ent.discipline_ouvrir_seance_for_actor(etab, dir.0, dir.1, s1.id, ouvrir(sept.clone()))
            .await
    ));

    // Report pour quorum : nouvelle réunion entre cinq et dix jours, qui délibère sans quorum.
    let report = |debut, urgence: Option<&str>| ReporterSeance {
        motif: MotifReport::Quorum,
        detail: "Quorum non atteint : sept membres présents sur quatorze.".into(),
        debut,
        lieu: None,
        presents: sept.clone(),
        urgence_motif: urgence.map(Into::into),
    };
    assert!(
        refuse(
            ent.discipline_reporter_seance_for_actor(
                etab,
                dir.0,
                dir.1,
                s1.id,
                report(Utc::now() + Duration::days(3), None)
            )
            .await
        ),
        "hors fenêtre sans urgence"
    );
    assert!(
        refuse(
            ent.discipline_reporter_seance_for_actor(
                etab,
                dir.0,
                dir.1,
                s1.id,
                ReporterSeance {
                    presents: tous.clone(),
                    ..report(Utc::now() + Duration::days(6), None)
                }
            )
            .await
        ),
        "le quorum est atteint"
    );
    let s2 = ent
        .discipline_reporter_seance_for_actor(
            etab,
            dir.0,
            dir.1,
            s1.id,
            report(Utc::now() + Duration::days(6), None),
        )
        .await
        .expect("report");
    assert!(s2.seconde_reunion);
    assert_eq!(s2.report_de, Some(s1.id));
    let d2 = ent
        .discipline_seance_for_actor(etab, dir.0, dir.1, s2.id)
        .await
        .unwrap();
    assert_eq!(d2.procedures.len(), 1);
    assert_eq!(d2.sieges.len(), 15, "sièges repris");
    assert!(
        !d2.convocations_a_temps_manquantes.is_empty(),
        "nouvelles convocations dues"
    );
    assert_eq!(
        ent.discipline_seance_for_actor(etab, dir.0, dir.1, s1.id)
            .await
            .unwrap()
            .seance
            .etat,
        "reportee"
    );

    // Seconde réunion : convoquée à nouveau, elle s'ouvre avec trois présents.
    ent.discipline_convoquer_for_actor(etab, dir.0, dir.1, s2.id, conv())
        .await
        .expect("convocations 2");
    ramener_seance(&ent, s2.id, Some(6)).await;
    let s2_sieges: Vec<_> = d2
        .sieges
        .iter()
        .filter(|x| x.deport_motif.is_none())
        .collect();
    let trois: Vec<Uuid> = s2_sieges
        .iter()
        .filter(|x| {
            [cast.direction.user_id, cast.prof.user_id, cast.cpe.user_id].contains(&x.user_id)
        })
        .map(|x| x.id)
        .collect();
    assert_eq!(trois.len(), 3);
    assert!(
        refuse(
            ent.discipline_ouvrir_seance_for_actor(
                etab,
                dir.0,
                dir.1,
                s2.id,
                OuvrirSeance {
                    secretaire_user_id: cast.compta.user_id,
                    presents: trois.clone()
                }
            )
            .await
        ),
        "secrétaire absent"
    );
    let o = ent
        .discipline_ouvrir_seance_for_actor(etab, dir.0, dir.1, s2.id, ouvrir(trois.clone()))
        .await
        .expect("ouverture");
    assert_eq!(o.etat, "ouverte");
    assert_eq!(o.quorum_atteint, Some(false));
    assert_eq!(o.presents, Some(3));

    // Auditions : l'élève use de son droit de se taire ; le secrétaire de séance saisit.
    let aud = |qualite, resume: Option<&str>, silence| Auditionner {
        procedure_id: p,
        qualite,
        user_id: None,
        libelle: None,
        resume: resume.map(Into::into),
        silence,
    };
    assert!(refuse(
        ent.discipline_auditionner_for_actor(
            etab,
            dir.0,
            dir.1,
            s2.id,
            aud(QualiteAudition::RepresentantLegal, None, true)
        )
        .await
    ));
    ent.discipline_auditionner_for_actor(
        etab,
        cast.prof.user_id,
        "prof",
        s2.id,
        aud(QualiteAudition::Eleve, None, true),
    )
    .await
    .expect("audition élève");
    ent.discipline_auditionner_for_actor(
        etab,
        dir.0,
        dir.1,
        s2.id,
        aud(
            QualiteAudition::RepresentantLegal,
            Some("La mère conteste la gravité des faits."),
            false,
        ),
    )
    .await
    .expect("audition représentant");
    assert!(interdit(
        ent.discipline_auditionner_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            s2.id,
            aud(QualiteAudition::Eleve, None, true)
        )
        .await
    ));

    // Porte d'entrée des membres : le parent élu et le secrétaire y trouvent la séance ouverte et le dossier ; ni la
    // séance reportée, ni un parent écarté, ni une personne qui ne siège pas.
    let sup = ent
        .discipline_mes_seances_conseil_for_actor(etab, c.comptes[13], "parent")
        .await
        .expect("mes séances");
    assert_eq!(sup.iter().map(|x| x.id).collect::<Vec<_>>(), vec![s2.id]);
    assert_eq!(
        sup[0]
            .dossiers
            .iter()
            .map(|x| x.procedure_id)
            .collect::<Vec<_>>(),
        vec![p]
    );
    assert!(!sup[0].secretaire);
    let sec = ent
        .discipline_mes_seances_conseil_for_actor(etab, cast.prof.user_id, "prof")
        .await
        .unwrap();
    assert!(sec.iter().any(|x| x.id == s2.id && x.secretaire));
    for (u, r) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.parent_tom.user_id, "parent"),
    ] {
        assert!(ent
            .discipline_mes_seances_conseil_for_actor(etab, u, r)
            .await
            .unwrap()
            .is_empty());
    }

    // Votes à bulletin secret : partage sans voix prépondérante refusé ; rejet ; puis adoption.
    let vote = |categorie, pour, contre, blancs, prep| Voter {
        procedure_id: p,
        categorie,
        duree_jours: None,
        avec_sursis: false,
        pour,
        contre,
        blancs_nuls: blancs,
        preponderante_pour: prep,
    };
    assert!(refuse(
        ent.discipline_voter_for_actor(
            etab,
            dir.0,
            dir.1,
            s2.id,
            vote(CategorieSanction::ExclusionDefinitive, 1, 1, 1, None)
        )
        .await
    ));
    assert!(
        refuse(
            ent.discipline_voter_for_actor(
                etab,
                dir.0,
                dir.1,
                s2.id,
                vote(CategorieSanction::ExclusionDefinitive, 3, 1, 0, None)
            )
            .await
        ),
        "plus de bulletins que de présents"
    );
    let v1 = ent
        .discipline_voter_for_actor(
            etab,
            dir.0,
            dir.1,
            s2.id,
            vote(CategorieSanction::ExclusionDefinitive, 1, 1, 1, Some(false)),
        )
        .await
        .expect("tour 1");
    assert!(!v1.adoptee && v1.preponderante);
    let v2 = ent
        .discipline_voter_for_actor(
            etab,
            dir.0,
            dir.1,
            s2.id,
            vote(CategorieSanction::ExclusionDefinitive, 2, 1, 0, None),
        )
        .await
        .expect("tour 2");
    assert!(v2.adoptee);
    assert_eq!(v2.tour, 2);
    assert!(
        refuse(
            ent.discipline_voter_for_actor(
                etab,
                dir.0,
                dir.1,
                s2.id,
                vote(CategorieSanction::Blame, 3, 0, 0, None)
            )
            .await
        ),
        "une proposition est déjà adoptée"
    );
    // Contre-revue M1 : « aucune sanction » est refusée quand une proposition a été adoptée (le conseil a décidé).
    assert!(
        refuse(
            ent.discipline_conseil_decider_for_actor(
                etab,
                dir.0,
                dir.1,
                s2.id,
                DecisionConseil {
                    procedure_id: p,
                    vote_id: None,
                    sanction: None,
                    motif_sans_sanction: Some(
                        "Le président estime qu'aucune sanction ne s'impose.".into()
                    ),
                    remise_en_seance: false,
                }
            )
            .await
        ),
        "aucune sanction contre une proposition adoptée"
    );

    // Décision : elle suit la proposition adoptée ; notifiée par recommandé le jour même, et remise en séance.
    let dc = |vote_id, sanction| DecisionConseil {
        procedure_id: p,
        vote_id: Some(vote_id),
        sanction: Some(sanction),
        motif_sans_sanction: None,
        remise_en_seance: true,
    };
    assert!(
        refuse(
            ent.discipline_conseil_decider_for_actor(
                etab,
                dir.0,
                dir.1,
                s2.id,
                dc(
                    v1.id,
                    decision(CategorieSanction::ExclusionDefinitive, None, None)
                )
            )
            .await
        ),
        "proposition rejetée"
    );
    assert!(
        refuse(
            ent.discipline_conseil_decider_for_actor(
                etab,
                dir.0,
                dir.1,
                s2.id,
                dc(v2.id, decision(CategorieSanction::Blame, None, None))
            )
            .await
        ),
        "autre que la proposition adoptée"
    );
    assert!(interdit(
        ent.discipline_conseil_decider_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            s2.id,
            dc(
                v2.id,
                decision(CategorieSanction::ExclusionDefinitive, None, None)
            )
        )
        .await
    ));
    let r = ent
        .discipline_conseil_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            s2.id,
            dc(
                v2.id,
                decision(CategorieSanction::ExclusionDefinitive, None, None),
            ),
        )
        .await
        .expect("décision");
    let sanction = r.sanction.clone().unwrap();
    assert_eq!(sanction.categorie, "exclusion_definitive");
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_sanction WHERE id = $1 AND prononcee_par_instance = 'conseil'", sanction.id).await, 1);
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.exclusion_definitive_prononcee'", sanction.id).await, 1);
    let notifs = r
        .exemplaires
        .iter()
        .filter(|e| e.nature == "notification_sanction")
        .collect::<Vec<_>>();
    assert!(
        notifs.iter().any(|e| e.mode == "recommande"),
        "{:?}",
        r.exemplaires
    );
    let en_main: Vec<_> = notifs
        .iter()
        .filter(|e| e.mode == "remise_main_propre")
        .collect();
    assert!(
        en_main.iter().any(|e| e.qualite == "representant_legal"),
        "{:?}",
        r.exemplaires
    );
    for e in en_main {
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            e.id,
            remise(),
        )
        .await
        .expect("remise en séance");
    }
    let (notifiee, recours): (Option<chrono::DateTime<Utc>>, Option<NaiveDate>) =
        sqlx::query_as("SELECT notifiee_le, recours_jusqu_au FROM ent_dis_sanction WHERE id = $1")
            .bind(sanction.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(notifiee.is_some());
    assert_eq!(
        recours,
        Some(jour + Duration::days(8)),
        "appel au recteur sous huit jours"
    );

    // Dossier des membres : le membre qui siège le lit (tracé) ; le parent écarté, non.
    let dm = ent
        .discipline_dossier_membre_for_actor(etab, cast.prof.user_id, "prof", s2.id, p)
        .await
        .expect("dossier");
    assert_eq!(dm.faits_reproches, FAITS);
    assert_eq!(dm.accessible_jusqu_au, jour + Duration::days(2));
    assert!(interdit(
        ent.discipline_dossier_membre_for_actor(etab, cast.parent_lea.user_id, "parent", s2.id, p)
            .await
    ));
    assert!(interdit(
        ent.discipline_dossier_membre_for_actor(etab, cast.parent_tom.user_id, "parent", s2.id, p)
            .await
    ));

    // Clôture et procès-verbal : deux signatures, puis la copie au recteur.
    let pv = ent
        .discipline_clore_seance_for_actor(etab, dir.0, dir.1, s2.id)
        .await
        .expect("clôture");
    assert_eq!(pv.etat, "tenue");
    let texte = pv.pv_texte.clone().unwrap();
    assert!(texte.contains("défaut de quorum"), "{texte}");
    assert!(texte.contains(&v2.proposition), "{texte}");
    assert_eq!(pv.copie_recteur_due_le, Some(jour + Duration::days(5)));
    assert!(
        refuse(
            ent.discipline_copie_recteur_for_actor(etab, dir.0, dir.1, s2.id)
                .await
        ),
        "PV non signé"
    );
    assert!(
        refuse(
            ent.discipline_signer_pv_for_actor(etab, cast.cpe.user_id, "cpe", s2.id)
                .await
        ),
        "ni président ni secrétaire"
    );
    ent.discipline_signer_pv_for_actor(etab, dir.0, dir.1, s2.id)
        .await
        .expect("président");
    assert!(
        refuse(
            ent.discipline_signer_pv_for_actor(etab, dir.0, dir.1, s2.id)
                .await
        ),
        "déjà signé"
    );
    let t = ent
        .discipline_taches_conseil_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(t.copies_recteur_dues.iter().any(|x| x.id == s2.id));
    // Contre-revue M4 : le secrétaire de séance lit la séance pour signer le PV, puis n'y a plus accès.
    assert!(ent
        .discipline_seance_for_actor(etab, cast.prof.user_id, "prof", s2.id)
        .await
        .is_ok());
    ent.discipline_signer_pv_for_actor(etab, cast.prof.user_id, "prof", s2.id)
        .await
        .expect("secrétaire");
    assert!(
        interdit(
            ent.discipline_seance_for_actor(etab, cast.prof.user_id, "prof", s2.id)
                .await
        ),
        "secrétaire après signature"
    );
    ent.discipline_copie_recteur_for_actor(etab, dir.0, dir.1, s2.id)
        .await
        .expect("copie");
    assert!(refuse(
        ent.discipline_copie_recteur_for_actor(etab, dir.0, dir.1, s2.id)
            .await
    ));
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.pv_signe'", s2.id).await, 1);

    // Recours : l'appel au recteur, formé par le représentant d'une mineure, gèle le dossier.
    let rec = |nature, auteur| FormerRecours {
        sanction_id: sanction.id,
        nature,
        auteur,
        forme_le: jour,
    };
    assert!(
        refuse(
            ent.discipline_former_recours_for_actor(
                etab,
                dir.0,
                dir.1,
                rec(NatureRecours::Gracieux, AuteurRecours::Representant)
            )
            .await
        ),
        "pas de gracieux contre le conseil"
    );
    assert!(
        refuse(
            ent.discipline_former_recours_for_actor(
                etab,
                dir.0,
                dir.1,
                rec(NatureRecours::AppelRecteur, AuteurRecours::EleveMajeur)
            )
            .await
        ),
        "Léa est mineure"
    );
    assert!(interdit(
        ent.discipline_former_recours_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            rec(NatureRecours::AppelRecteur, AuteurRecours::Representant)
        )
        .await
    ));
    let appel = ent
        .discipline_former_recours_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            rec(NatureRecours::AppelRecteur, AuteurRecours::Representant),
        )
        .await
        .expect("appel");
    assert!(appel.dans_le_delai);
    assert_eq!(
        appel.decision_due_le,
        jour.checked_add_months(chrono::Months::new(1))
    );
    let gel = appel.gel_id.unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_gel WHERE id = $1 AND leve_le IS NULL",
            gel
        )
        .await,
        1
    );
    assert!(
        refuse(
            ent.discipline_former_recours_for_actor(
                etab,
                dir.0,
                dir.1,
                rec(NatureRecours::AppelRecteur, AuteurRecours::Representant)
            )
            .await
        ),
        "un seul recours ouvert"
    );
    let t = ent
        .discipline_taches_conseil_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(t.recours_a_trancher.iter().any(|x| x.id == appel.id));
    let da = ent
        .discipline_dossier_appel_for_actor(etab, dir.0, dir.1, sanction.id)
        .await
        .expect("dossier d'appel");
    assert_eq!(da.seances.len(), 2);
    assert_eq!(da.votes.len(), 2);
    assert_eq!(da.auditions.len(), 2);
    assert_eq!(da.recours.len(), 1);
    assert!(interdit(
        ent.discipline_dossier_appel_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            sanction.id
        )
        .await
    ));

    // Le recteur réforme : exclusion temporaire de huit jours ; l'exclusion définitive est annulée, le gel levé.
    let tranche = |issue, reforme| TrancherRecours {
        issue,
        issue_le: jour,
        motif: "Décision du recteur après avis de la commission académique.".into(),
        reforme,
    };
    assert!(
        refuse(
            ent.discipline_trancher_recours_for_actor(
                etab,
                dir.0,
                dir.1,
                appel.id,
                tranche(IssueRecours::Reformee, None)
            )
            .await
        ),
        "réforme sans décision"
    );
    let fin = ent
        .discipline_trancher_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            appel.id,
            tranche(
                IssueRecours::Reformee,
                Some(decision(
                    CategorieSanction::ExclusionEtablissement,
                    Some(8),
                    Some(jour + Duration::days(1)),
                )),
            ),
        )
        .await
        .expect("réforme");
    let nouvelle = fin.sanction_nouvelle_id.unwrap();
    assert_eq!(fin.issue.as_deref(), Some("reformee"));
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_sanction WHERE id = $1 AND etat = 'annulee'",
            sanction.id
        )
        .await,
        1
    );
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_sanction WHERE id = $1 AND etat = 'notifiee' AND prononcee_par_instance = 'recteur'", nouvelle).await, 1);
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_gel WHERE id = $1 AND leve_le IS NOT NULL",
            gel
        )
        .await,
        1
    );
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.sanction_reformee'", nouvelle).await, 1);
    assert!(
        refuse(
            ent.discipline_trancher_recours_for_actor(
                etab,
                dir.0,
                dir.1,
                appel.id,
                tranche(IssueRecours::Confirmee, None)
            )
            .await
        ),
        "déjà tranché"
    );
    let _ = c.comptes;
}

// ─── T2. Sans sanction, annulation de séance, recours contre une décision du chef ─────────────────────────────

#[tokio::test]
async fn d5_sans_sanction_et_recours_gracieux() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let tom = cast.eleve_tom_id;
    let dir = (cast.direction.user_id, "direction");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Une séance annulée rend ses procédures à une autre séance.
    let p = procedure_engagee(&ent, &cast, tom).await;
    ent.discipline_saisir_conseil_for_actor(etab, dir.0, dir.1, p)
        .await
        .expect("saisine");
    let c = instance(&ent, &cast).await;
    let plan = || PlanifierSeance {
        instance: InstanceSeance::Conseil,
        formation: FormationConseil::College,
        debut: Utc::now() + Duration::days(7),
        lieu: "Salle du conseil".into(),
        delocalisation_motif: None,
        procedures: vec![p],
    };
    let s1 = ent
        .discipline_planifier_seance_for_actor(etab, dir.0, dir.1, plan())
        .await
        .expect("séance 1");
    assert!(
        refuse(
            ent.discipline_planifier_seance_for_actor(etab, dir.0, dir.1, plan())
                .await
        ),
        "déjà inscrite"
    );
    assert!(refuse(
        ent.discipline_annuler_seance_for_actor(etab, dir.0, dir.1, s1.id, "")
            .await
    ));
    let a = ent
        .discipline_annuler_seance_for_actor(
            etab,
            dir.0,
            dir.1,
            s1.id,
            "Indisponibilité du président.",
        )
        .await
        .unwrap();
    assert_eq!(a.etat, "annulee");
    let s = ent
        .discipline_planifier_seance_for_actor(etab, dir.0, dir.1, plan())
        .await
        .expect("séance 2");

    // Le parent de Léa n'est pas concerné par la procédure de Tom : il siège, mais avec son suppléant cela fait
    // quatre parents pour trois sièges.
    let mut entrees: Vec<SiegeEntree> = c
        .membres
        .iter()
        .map(|m| SiegeEntree {
            membre_id: *m,
            deport: None,
            deport_detail: None,
        })
        .collect();
    entrees.push(SiegeEntree {
        membre_id: c.parent_concerne,
        deport: None,
        deport_detail: None,
    });
    let d = ent
        .discipline_arreter_composition_for_actor(etab, dir.0, dir.1, s.id, entrees)
        .await;
    assert!(refuse(d), "sièges dépassés");
    let entrees: Vec<SiegeEntree> = c
        .membres
        .iter()
        .map(|m| SiegeEntree {
            membre_id: *m,
            deport: None,
            deport_detail: None,
        })
        .collect();
    let d = ent
        .discipline_arreter_composition_for_actor(etab, dir.0, dir.1, s.id, entrees)
        .await
        .expect("composition");
    assert!(d.sieges_vacants.is_empty());
    ent.discipline_convoquer_for_actor(
        etab,
        dir.0,
        dir.1,
        s.id,
        Convoquer {
            procedure_id: p,
            mode_parties: ModeRemise::RemiseMainPropre,
            mode_membres: ModeRemise::Courriel,
            temoins: vec![cast
                .cpes
                .first()
                .map(|x| x.user_id)
                .unwrap_or(cast.cpe.user_id)],
        },
    )
    .await
    .expect("convocations");
    ramener_seance(&ent, s.id, Some(5)).await;
    let tous: Vec<Uuid> = d.sieges.iter().map(|x| x.id).collect();
    ent.discipline_ouvrir_seance_for_actor(
        etab,
        dir.0,
        dir.1,
        s.id,
        OuvrirSeance {
            secretaire_user_id: cast.cpe.user_id,
            presents: tous,
        },
    )
    .await
    .expect("ouverture");
    assert!(
        refuse(
            ent.discipline_clore_seance_for_actor(etab, dir.0, dir.1, s.id)
                .await
        ),
        "procédure en attente"
    );

    // Aucune sanction : motif obligatoire ; la procédure est classée, la famille en est informée.
    let sans = |motif: &str| DecisionConseil {
        procedure_id: p,
        vote_id: None,
        sanction: None,
        motif_sans_sanction: Some(motif.into()),
        remise_en_seance: false,
    };
    assert!(refuse(
        ent.discipline_conseil_decider_for_actor(etab, dir.0, dir.1, s.id, sans(""))
            .await
    ));
    let r = ent
        .discipline_conseil_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            s.id,
            sans("Les faits ne sont pas établis au vu des auditions."),
        )
        .await
        .expect("sans sanction");
    assert!(r.sanction.is_none());
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_procedure WHERE id = $1 AND etat = 'classee'",
            p
        )
        .await,
        1
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_piece WHERE procedure_id = $1 AND nature = 'classement'",
            p
        )
        .await,
        1
    );
    let pv = ent
        .discipline_clore_seance_for_actor(etab, dir.0, dir.1, s.id)
        .await
        .expect("clôture");
    assert!(pv.pv_texte.unwrap().contains("aucune sanction"));
    // Les accès des membres se ferment deux jours après la séance.
    assert!(ent
        .discipline_dossier_membre_for_actor(etab, cast.prof.user_id, "prof", s.id, p)
        .await
        .is_ok());
    {
        let mut tx = ent.pool_verif().begin().await.unwrap();
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_dis_seance SET debut = now() - interval '3 days' WHERE id = $1")
            .bind(s.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    assert!(refuse(
        ent.discipline_dossier_membre_for_actor(etab, cast.prof.user_id, "prof", s.id, p)
            .await
    ));

    // Décision du chef seul : recours gracieux (pas d'appel au recteur), annulée, gel levé.
    let p2 = procedure_engagee(&ent, &cast, tom).await;
    let piece = ent
        .discipline_emettre_piece_for_actor(
            etab,
            dir.0,
            dir.1,
            p2,
            EmettrePiece {
                nature: NaturePieceProcedure::InformationPrealable,
                mode: ModeRemise::RemiseMainPropre,
                modes: vec![],
                proteges: vec![],
            },
        )
        .await
        .expect("information");
    for x in &piece.exemplaires {
        ent.discipline_enregistrer_remise_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            x.id,
            remise(),
        )
        .await
        .unwrap();
    }
    sqlx::query("UPDATE ent_dis_procedure SET decision_possible_le = ent_aujourdhui_etab(etablissement_id) - 1 WHERE id = $1")
        .bind(p2)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s2 = ent
        .discipline_decider_for_actor(
            etab,
            dir.0,
            dir.1,
            p2,
            decision(CategorieSanction::Blame, None, None),
        )
        .await
        .expect("blâme")
        .sanction;
    let rec = |nature| FormerRecours {
        sanction_id: s2.id,
        nature,
        auteur: AuteurRecours::Representant,
        forme_le: jour,
    };
    assert!(refuse(
        ent.discipline_former_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            rec(NatureRecours::AppelRecteur)
        )
        .await
    ));
    assert!(
        refuse(
            ent.discipline_former_recours_for_actor(
                etab,
                dir.0,
                dir.1,
                FormerRecours {
                    forme_le: jour + Duration::days(1),
                    ..rec(NatureRecours::Gracieux)
                }
            )
            .await
        ),
        "date future"
    );
    let g = ent
        .discipline_former_recours_for_actor(etab, dir.0, dir.1, rec(NatureRecours::Gracieux))
        .await
        .expect("gracieux");
    assert_eq!(
        g.au_plus_tard, None,
        "non notifiée : pas d'échéance calculée"
    );
    let fin = ent
        .discipline_trancher_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            g.id,
            TrancherRecours {
                issue: IssueRecours::Annulee,
                issue_le: jour,
                motif: "Le chef d'établissement retire sa décision après réexamen.".into(),
                reforme: None,
            },
        )
        .await
        .expect("annulée");
    assert!(fin.sanction_nouvelle_id.is_none());
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_sanction WHERE id = $1 AND etat = 'annulee'",
            s2.id
        )
        .await,
        1
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_gel WHERE id = $1 AND leve_le IS NOT NULL",
            g.gel_id.unwrap()
        )
        .await,
        1
    );
    assert_eq!(
        ent.discipline_recours_sanction_for_actor(etab, dir.0, dir.1, s2.id)
            .await
            .unwrap()
            .len(),
        1
    );
}
