//! Socle 13, lot D6 : conseil de discipline du privé (consultatif), éprouvé contre PostgreSQL (labo).
//!
//! Un établissement privé sous contrat, au profil « conseil consultatif, recours interne, jours ouvrés » : le conseil
//! prévu par le règlement intérieur siège à trois (président et deux membres), convoque au délai du règlement compté
//! en jours ouvrés, s'ouvre au quorum des membres appelés, vote et **rend un avis**. Le conseil ne décide pas ; le
//! chef d'établissement décide ensuite dans un acte distinct qui vise l'avis, et motive tout écart. Le conseil
//! départemental, la copie au recteur et l'appel au recteur sont refusés ; le recours interne prévu par le règlement
//! est admis. Un établissement public ne rend pas d'avis. Chaque test travaille dans un **établissement
//! supplémentaire** ; les dates passées sont posées en contournant les déclencheurs (`session_replication_role`).

use super::*;
use crate::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree, ProfilDiscipline};
use crate::discipline_d3::{Decision, EngagerProcedure};
use crate::discipline_d5::{
    AjouterMembre, Convoquer, DecisionConseil, FormerRecours, OuvrirSeance, PlanifierSeance,
    SiegeEntree, TrancherRecours, Voter,
};
use crate::discipline_d6::{AvisConseil, DecisionApresAvis};
use chrono::{Duration, Utc};
use ent_discipline::{
    AuteurRecours, CategorieSanction, FormationConseil, Gravite, InstanceSeance, IssueRecours,
    LieuType, ModeRemise, NatureRecours, Origine, Precision, QualiteMembre, RoleImplique, Sursis,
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

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

const FAITS: &str =
    "Insultes répétées envers un surveillant dans le hall, à la sortie de la cantine.";
const MOTIVATION: &str =
    "Les faits sont établis et répétés ; ils portent atteinte au respect dû aux personnels.";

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

async fn profil_prive(ent: &PgEnt, cast: &LaboCast) {
    ent.discipline_definir_profil_for_actor(
        cast.etablissement_id,
        cast.direction.user_id,
        "direction",
        ProfilDiscipline {
            cadre: "prive_sous_contrat".into(),
            jours_mode: "ouvres".into(),
            conseil_consultatif: true,
            recours_interne: true,
            ..ProfilDiscipline::default()
        },
    )
    .await
    .expect("profil privé");
}

async fn procedure_saisie(ent: &PgEnt, cast: &LaboCast, eleve: Uuid) -> Uuid {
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
    ent.discipline_saisir_conseil_for_actor(
        cast.etablissement_id,
        cast.direction.user_id,
        "direction",
        p,
    )
    .await
    .expect("saisine");
    p
}

/// Séance du jour et convocations remises il y a dix jours (au moins six jours ouvrés), sans horloge de test.
async fn ramener_seance(ent: &PgEnt, seance: Uuid) {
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
    sqlx::query(
        "UPDATE ent_dis_piece_emise x SET date_retenue = now() - interval '10 days'
           FROM ent_dis_piece p WHERE p.id = x.piece_id AND p.seance_id = $1",
    )
    .bind(seance)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

/// Conseil du règlement intérieur : le chef (président), la CPE et un professeur. Rend les membres.
async fn conseil_prive(ent: &PgEnt, cast: &LaboCast) -> Vec<Uuid> {
    let etab = cast.etablissement_id;
    let mut ids = Vec::new();
    for (u, q) in [
        (cast.direction.user_id, QualiteMembre::President),
        (cast.cpe.user_id, QualiteMembre::Cpe),
        (cast.prof.user_id, QualiteMembre::PersonnelEnseignement),
    ] {
        let m = ent
            .discipline_ajouter_membre_conseil_for_actor(
                etab,
                cast.direction.user_id,
                "direction",
                AjouterMembre {
                    user_id: u,
                    qualite: q,
                    suppleant_de: None,
                    debut: None,
                    fin: None,
                },
            )
            .await
            .expect("membre");
        ids.push(m.id);
    }
    ids
}

/// Séance tenue aujourd'hui, composée, convoquée et ouverte pour ces procédures.
async fn seance_ouverte(
    ent: &PgEnt,
    cast: &LaboCast,
    membres: &[Uuid],
    procedures: Vec<Uuid>,
) -> Uuid {
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let s = ent
        .discipline_planifier_seance_for_actor(
            etab,
            dir.0,
            dir.1,
            PlanifierSeance {
                instance: InstanceSeance::Conseil,
                formation: FormationConseil::College,
                debut: Utc::now() + Duration::days(12),
                lieu: "Salle des actes".into(),
                delocalisation_motif: None,
                procedures: procedures.clone(),
            },
        )
        .await
        .expect("séance");
    let d = ent
        .discipline_arreter_composition_for_actor(
            etab,
            dir.0,
            dir.1,
            s.id,
            membres
                .iter()
                .map(|m| SiegeEntree {
                    membre_id: *m,
                    deport: None,
                    deport_detail: None,
                })
                .collect(),
        )
        .await
        .expect("composition");
    assert!(d.composition_complete && d.consultatif, "{d:?}");
    assert!(d.sieges_vacants.is_empty());
    assert_eq!(d.quorum, 2);
    for p in procedures {
        ent.discipline_convoquer_for_actor(
            etab,
            dir.0,
            dir.1,
            s.id,
            Convoquer {
                procedure_id: p,
                mode_parties: ModeRemise::Recommande,
                mode_membres: ModeRemise::Courriel,
                temoins: vec![],
            },
        )
        .await
        .expect("convocations");
    }
    ramener_seance(ent, s.id).await;
    let deux: Vec<Uuid> = d
        .sieges
        .iter()
        .filter(|x| x.user_id != cast.prof.user_id)
        .map(|x| x.id)
        .collect();
    let o = ent
        .discipline_ouvrir_seance_for_actor(
            etab,
            dir.0,
            dir.1,
            s.id,
            OuvrirSeance {
                secretaire_user_id: cast.cpe.user_id,
                presents: deux,
            },
        )
        .await
        .expect("ouverture à deux sur trois");
    assert_eq!(o.quorum_atteint, Some(true));
    s.id
}

// ─── T1. Avis du conseil, décision du chef qui s'en écarte, recours interne ───────────────────────────────────

#[tokio::test]
async fn d6_conseil_consultatif_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    profil_prive(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let p = procedure_saisie(&ent, &cast, cast.eleve_lea_id).await;
    let membres = conseil_prive(&ent, &cast).await;

    // Planification : pas de conseil départemental dans le privé ; délai du règlement compté en jours ouvrés.
    let plan = |instance, jours: i64| PlanifierSeance {
        instance,
        formation: FormationConseil::College,
        debut: Utc::now() + Duration::days(jours),
        lieu: "Salle des actes".into(),
        delocalisation_motif: None,
        procedures: vec![p],
    };
    assert!(
        refuse(
            ent.discipline_planifier_seance_for_actor(
                etab,
                dir.0,
                dir.1,
                plan(InstanceSeance::ConseilDepartemental, 12)
            )
            .await
        ),
        "instance publique"
    );
    let a_cinq = ent_discipline::conseil::jours_comptes(
        jour,
        jour + Duration::days(5),
        crate::discipline_d2::est_ouvre,
    ) >= 5;
    let r5 = ent
        .discipline_planifier_seance_for_actor(etab, dir.0, dir.1, plan(InstanceSeance::Conseil, 5))
        .await;
    assert_eq!(
        r5.is_ok(),
        a_cinq,
        "cinq jours calendaires valent cinq jours ouvrés seulement sans week-end : {r5:?}"
    );
    if let Ok(s) = r5 {
        ent.discipline_annuler_seance_for_actor(etab, dir.0, dir.1, s.id, "Date d'essai.")
            .await
            .unwrap();
    }

    // Séance : trois membres suffisent, deux présents font le quorum ; la convocation dit que le conseil rend un avis.
    let s = seance_ouverte(&ent, &cast, &membres, vec![p]).await;
    let contenu: String = sqlx::query_scalar(
        "SELECT p.contenu FROM ent_dis_piece p JOIN ent_dis_piece_emise x ON x.piece_id = p.id
           JOIN ent_dis_procedure_destinataire d ON d.id = x.destinataire_id
          WHERE p.seance_id = $1 AND p.nature = 'convocation_conseil' AND d.qualite = 'eleve' LIMIT 1",
    )
    .bind(s)
    .fetch_one(ent.pool_verif())
    .await
    .expect("convocation du privé");
    assert!(
        contenu.contains("la décision appartient au chef d'établissement"),
        "{contenu}"
    );

    // Vote : exclusion temporaire de trois jours adoptée. Le conseil ne décide pas lui-même.
    let v = ent
        .discipline_voter_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            Voter {
                procedure_id: p,
                categorie: CategorieSanction::ExclusionEtablissement,
                duree_jours: Some(3),
                avec_sursis: false,
                pour: 2,
                contre: 0,
                blancs_nuls: 0,
                preponderante_pour: None,
            },
        )
        .await
        .expect("vote");
    assert!(v.adoptee);
    assert!(
        refuse(
            ent.discipline_conseil_decider_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                DecisionConseil {
                    procedure_id: p,
                    vote_id: Some(v.id),
                    sanction: Some(decision(
                        CategorieSanction::ExclusionEtablissement,
                        Some(3),
                        Some(jour + Duration::days(3))
                    )),
                    motif_sans_sanction: None,
                    remise_en_seance: false,
                }
            )
            .await
        ),
        "le conseil du privé ne décide pas"
    );
    assert!(
        refuse(
            ent.discipline_decider_apres_avis_for_actor(
                etab,
                dir.0,
                dir.1,
                p,
                DecisionApresAvis {
                    sanction: Some(decision(CategorieSanction::Blame, None, None)),
                    motif_sans_sanction: None,
                    motif_ecart: None,
                    remise_main_propre: false,
                }
            )
            .await
        ),
        "pas encore d'avis"
    );

    // Avis : la proposition adoptée ; une seule fois ; ni par un tiers.
    let avis = |vote_id, motif: Option<&str>| AvisConseil {
        procedure_id: p,
        vote_id,
        motif_sans_sanction: motif.map(Into::into),
    };
    assert!(interdit(
        ent.discipline_conseil_avis_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            s,
            avis(Some(v.id), None)
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_conseil_avis_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            avis(Some(v.id), Some("et un motif"))
        )
        .await
    ));
    // Contre-revue M1 : pas d'avis « sans sanction » contre une proposition adoptée au vote.
    assert!(
        refuse(
            ent.discipline_conseil_avis_for_actor(
                etab,
                dir.0,
                dir.1,
                s,
                avis(None, Some("Le conseil ne propose aucune sanction."))
            )
            .await
        ),
        "avis sans sanction contre le vote"
    );
    let a = ent
        .discipline_conseil_avis_for_actor(etab, cast.cpe.user_id, "cpe", s, avis(Some(v.id), None))
        .await
        .expect("avis");
    assert!(a.decision_attendue);
    assert_eq!(a.vote.as_ref().map(|x| x.id), Some(v.id));
    assert!(
        refuse(
            ent.discipline_conseil_avis_for_actor(etab, dir.0, dir.1, s, avis(Some(v.id), None))
                .await
        ),
        "déjà rendu"
    );
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.conseil_avis_rendu'", s).await, 1);

    // Clôture : le procès-verbal porte l'avis ; pas de copie au recteur dans le privé.
    let pv = ent
        .discipline_clore_seance_for_actor(etab, dir.0, dir.1, s)
        .await
        .expect("clôture");
    let texte = pv.pv_texte.clone().unwrap();
    assert!(texte.contains("Avis du conseil"), "{texte}");
    assert_eq!(pv.copie_recteur_due_le, None);
    ent.discipline_signer_pv_for_actor(etab, dir.0, dir.1, s)
        .await
        .expect("président");
    ent.discipline_signer_pv_for_actor(etab, cast.cpe.user_id, "cpe", s)
        .await
        .expect("secrétaire");
    assert!(
        refuse(
            ent.discipline_copie_recteur_for_actor(etab, dir.0, dir.1, s)
                .await
        ),
        "copie au recteur : public"
    );
    let dues = ent
        .discipline_decisions_apres_avis_dues_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(dues.iter().any(|x| x.procedure_id == p));

    // Décision du chef : s'écarter de l'avis (cinq jours au lieu de trois) demande un motif, joint à la motivation.
    let d5 = || {
        decision(
            CategorieSanction::ExclusionEtablissement,
            Some(5),
            Some(jour + Duration::days(3)),
        )
    };
    let apres = |motif_ecart: Option<&str>| DecisionApresAvis {
        sanction: Some(d5()),
        motif_sans_sanction: None,
        motif_ecart: motif_ecart.map(Into::into),
        remise_main_propre: false,
    };
    assert!(interdit(
        ent.discipline_decider_apres_avis_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            p,
            apres(Some("x"))
        )
        .await
    ));
    assert!(
        refuse(
            ent.discipline_decider_apres_avis_for_actor(etab, dir.0, dir.1, p, apres(None))
                .await
        ),
        "écart non motivé"
    );
    let r = ent
        .discipline_decider_apres_avis_for_actor(
            etab,
            dir.0,
            dir.1,
            p,
            apres(Some(
                "Récidive constatée depuis la séance : un nouvel incident a été signalé.",
            )),
        )
        .await
        .expect("décision après avis");
    assert!(r.ecart_avis);
    let sanction = r.decision.sanction.clone().unwrap();
    assert!(!r.decision.autorite_a_informer);
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_sanction WHERE id = $1 AND prononcee_par_instance = 'chef_apres_avis'
                                AND ecart_avis AND avis_seance_id IS NOT NULL", sanction.id).await, 1);
    let notif: String = sqlx::query_scalar(
        "SELECT contenu FROM ent_dis_piece WHERE procedure_id = $1 AND nature = 'notification_sanction' LIMIT 1",
    )
    .bind(p)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(notif.contains("l'avis du conseil de discipline"), "{notif}");
    assert!(notif.contains("s'écarte de l'avis"), "{notif}");
    assert!(!notif.contains("recteur"), "{notif}");
    assert!(
        refuse(
            ent.discipline_decider_apres_avis_for_actor(
                etab,
                dir.0,
                dir.1,
                p,
                apres(Some("encore"))
            )
            .await
        ),
        "déjà décidée"
    );
    assert!(refuse(
        sqlx::query("UPDATE ent_dis_sanction SET ecart_avis = false WHERE id = $1")
            .bind(sanction.id)
            .execute(ent.pool_verif())
            .await
            .map_err(|_| EntDbError::Refus(RefusMetier::Conflit, "figé"))
    ));

    // Recours : pas d'appel au recteur ; le recours interne du règlement est admis, gèle le dossier, se tranche.
    let rec = |nature| FormerRecours {
        sanction_id: sanction.id,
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
    assert!(refuse(
        ent.discipline_former_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            rec(NatureRecours::Hierarchique)
        )
        .await
    ));
    let ri = ent
        .discipline_former_recours_for_actor(etab, dir.0, dir.1, rec(NatureRecours::InternePrive))
        .await
        .expect("recours interne");
    assert!(ri.gel_id.is_some());
    let fin = ent
        .discipline_trancher_recours_for_actor(
            etab,
            dir.0,
            dir.1,
            ri.id,
            TrancherRecours {
                issue: IssueRecours::Confirmee,
                issue_le: jour,
                motif: "La commission de recours prévue au règlement confirme la décision.".into(),
                reforme: None,
            },
        )
        .await
        .expect("tranché");
    assert_eq!(fin.issue.as_deref(), Some("confirmee"));
}

// ─── T2. Avis sans sanction, exclusion définitive par le chef ; le public ne rend pas d'avis ─────────────────

#[tokio::test]
async fn d6_avis_sans_sanction_et_public() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    // Le public d'abord : un établissement EPLE (préréglage) ne rend pas d'avis.
    let public = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let pp = procedure_saisie(&ent, &public, public.eleve_tom_id).await;
    assert!(
        refuse(
            ent.discipline_decider_apres_avis_for_actor(
                public.etablissement_id,
                public.direction.user_id,
                "direction",
                pp,
                DecisionApresAvis {
                    sanction: Some(decision(CategorieSanction::Blame, None, None)),
                    motif_sans_sanction: None,
                    motif_ecart: None,
                    remise_main_propre: false,
                }
            )
            .await
        ),
        "dans le public, le conseil décide"
    );

    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    profil_prive(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let p = procedure_saisie(&ent, &cast, cast.eleve_tom_id).await;
    let membres = conseil_prive(&ent, &cast).await;
    let s = seance_ouverte(&ent, &cast, &membres, vec![p]).await;

    // Avis sans sanction : motif obligatoire.
    assert!(refuse(
        ent.discipline_conseil_avis_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            AvisConseil {
                procedure_id: p,
                vote_id: None,
                motif_sans_sanction: Some("  ".into())
            }
        )
        .await
    ));
    let a = ent
        .discipline_conseil_avis_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            AvisConseil {
                procedure_id: p,
                vote_id: None,
                motif_sans_sanction: Some(
                    "Le conseil estime qu'une mesure éducative suffit.".into(),
                ),
            },
        )
        .await
        .expect("avis sans sanction");
    assert!(a.vote.is_none());
    assert_eq!(
        ent.discipline_avis_procedure_for_actor(etab, dir.0, dir.1, p)
            .await
            .unwrap()
            .seance_id,
        s
    );
    let pv = ent
        .discipline_clore_seance_for_actor(etab, dir.0, dir.1, s)
        .await
        .expect("clôture");
    assert!(pv.pv_texte.unwrap().contains("aucune sanction proposée"));

    // Le chef prononce malgré tout une exclusion définitive : écart motivé ; la tutelle n'est pas informée d'office.
    let r = ent
        .discipline_decider_apres_avis_for_actor(etab, dir.0, dir.1, p, DecisionApresAvis {
            sanction: Some(decision(CategorieSanction::ExclusionDefinitive, None, None)),
            motif_sans_sanction: None,
            motif_ecart: Some("Les faits mettent en danger la sécurité des personnels ; le maintien est impossible.".into()),
            remise_main_propre: true,
        })
        .await
        .expect("exclusion définitive après avis");
    assert!(r.ecart_avis);
    let sanction = r.decision.sanction.unwrap();
    assert!(!r.decision.autorite_a_informer);
    assert!(r
        .decision
        .exemplaires
        .iter()
        .any(|e| e.mode == "remise_main_propre"));
    let prive: bool = sqlx::query_scalar(
        "SELECT (payload->>'prive')::boolean FROM ent_metier_event WHERE aggregate_id = $1
            AND type = 'discipline.exclusion_definitive_prononcee'",
    )
    .bind(sanction.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(prive);
    assert!(ent
        .discipline_decisions_apres_avis_dues_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap()
        .is_empty());
    let _ = jour;
}
