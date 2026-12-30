//! Socle 48 (comptabilité), lot CG3b : demandes récurrentes, relances du valideur, regroupement (feature `labo`, base locale ; sans
//! `ENT_DATABASE_URL`, scénarios ignorés).
//!
//! | Règle | Test |
//! |---|---|
//! | une échéance = un brouillon, idempotent ; rattrapage borné ; notification du propriétaire | `cg3b_une_echeance_un_brouillon` |
//! | échec tracé et notifié (fournisseur bloqué), sans brouillon ; fin de récurrence à la date de fin | `cg3b_echec_et_fin` |
//! | saisie validée, visibilité (propriétaire, valideur), suspension, reprise, terminaison motivées | `cg3b_saisie_visibilite_et_etats` |
//! | relances automatiques espacées et plafonnées, jamais au demandeur (R-CG23), relance manuelle une fois par jour, réglages | `cg3b_relances_du_valideur` |
//! | regroupement : demandes validées d'un même fournisseur, non commandées, droit de commander | `cg3b_regroupement_propose` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_comptabilite_achats::*;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::comptabilite_achats::*;
use ent_types::comptabilite_recurrences::*;
use uuid::Uuid;

const PROF: &str = "prof";
const CPE: &str = "cpe";

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(
            r,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "{r:?}"
    );
}

fn lait(debut: NaiveDate, fin: Option<NaiveDate>) -> CreerRecurrenceBody {
    CreerRecurrenceBody {
        objet: "Lait du lundi".into(),
        periodicite: "hebdomadaire".into(),
        jour_semaine: Some(1),
        date_debut: debut,
        date_fin: fin,
        lignes: vec![ligne("Lait", 10, 100, "606400")],
        ..Default::default()
    }
}

async fn nb_notifs(ent: &PgEnt, etab: Uuid, user: Uuid, kind: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = $3")
        .bind(etab)
        .bind(user)
        .bind(kind)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn nb_relances(ent: &PgEnt, etab: Uuid, demande: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_cg_demande_relance WHERE etablissement_id = $1 AND demande_id = $2")
        .bind(etab)
        .bind(demande)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3b_une_echeance_un_brouillon() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    // Vendredi 18 décembre : la première échéance est le lundi 21.
    let r = ent
        .cg_creer_recurrence_a(c.etab, prof, PROF, &lait(d(2026, 12, 18), None), t(18, 9))
        .await
        .unwrap();
    assert_eq!(r.recurrence.prochaine_echeance, Some(d(2026, 12, 21)));
    assert_eq!((r.recurrence.etat.as_str(), r.lignes.len()), ("active", 1));
    let id = r.recurrence.id;
    // Rien de dû avant l'échéance.
    assert!(ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, id, t(18, 10))
        .await
        .unwrap()
        .occurrences
        .is_empty());
    // Lundi : un brouillon, au nom du propriétaire, daté de l'échéance, aux prix du modèle.
    let g = ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, id, t(21, 8))
        .await
        .unwrap();
    assert_eq!(g.occurrences.len(), 1);
    assert_eq!(
        (g.occurrences[0].issue.as_str(), g.occurrences[0].echeance),
        ("generee", d(2026, 12, 21))
    );
    let demande = ent
        .cg_demande_a(c.etab, prof, PROF, g.occurrences[0].demande_id.unwrap())
        .await
        .unwrap();
    assert_eq!(demande.demande.etat, "brouillon");
    assert_eq!(
        (
            demande.demande.demandeur_user_id,
            demande.demande.date_souhaitee
        ),
        (prof, Some(d(2026, 12, 21)))
    );
    assert_eq!(demande.demande.total_ht_centimes, 1_000);
    assert_eq!(nb_notifs(&ent, c.etab, prof, "achats.recurrence").await, 1);
    // Idempotence : la tâche planifiée et le geste manuel ne produisent pas de second brouillon.
    assert!(ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, id, t(21, 9))
        .await
        .unwrap()
        .occurrences
        .is_empty());
    let (g1, _) = ent.cg_achats_systeme(c.etab, t(21, 10)).await.unwrap();
    assert_eq!(g1, 0);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_demande WHERE etablissement_id = $1 AND objet = 'Lait du lundi'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
    // La tâche génère à son tour l'échéance suivante ; la suivante reste à venir.
    let (g2, _) = ent.cg_achats_systeme(c.etab, t(28, 8)).await.unwrap();
    assert_eq!(g2, 1);
    let det = ent.cg_recurrence_a(c.etab, prof, PROF, id).await.unwrap();
    assert_eq!(det.recurrence.prochaine_echeance, Some(d(2027, 1, 4)));
    assert_eq!(det.occurrences.len(), 2);
    // Rattrapage borné : un modèle jamais appelé pendant dix jours ne prépare pas l'échéance périmée (7 jours) mais prépare la récente.
    let r2 = ent
        .cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                objet: "Craie".into(),
                ..lait(d(2026, 12, 21), None)
            },
            t(18, 9),
        )
        .await
        .unwrap();
    let g = ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, r2.recurrence.id, t(31, 9))
        .await
        .unwrap();
    assert_eq!(
        g.occurrences
            .iter()
            .map(|o| o.issue.as_str())
            .collect::<Vec<_>>(),
        vec!["ignoree", "generee"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3b_echec_et_fin() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Laiterie", None).await;
    let r = ent
        .cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                fournisseur_id: Some(f.id),
                ..lait(d(2026, 12, 21), Some(d(2026, 12, 22)))
            },
            t(18, 9),
        )
        .await
        .unwrap();
    // Le fournisseur est bloqué entre-temps : l'échéance échoue, sans brouillon, et le propriétaire est prévenu.
    ent.cg_bloquer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &MotifBody {
            motif: "litige".into(),
        },
        t(19, 9),
    )
    .await
    .unwrap();
    let g = ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, r.recurrence.id, t(21, 8))
        .await
        .unwrap();
    assert_eq!(g.occurrences.len(), 1);
    assert_eq!(
        (g.occurrences[0].issue.as_str(), g.occurrences[0].demande_id),
        ("echec", None)
    );
    assert!(g.occurrences[0]
        .detail
        .as_deref()
        .is_some_and(|d| !d.is_empty()));
    assert_eq!(nb_notifs(&ent, c.etab, prof, "achats.recurrence").await, 1);
    // La date de fin (22) est passée à l'échéance suivante (28) : la récurrence se termine toute seule.
    let g = ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, r.recurrence.id, t(29, 8))
        .await
        .unwrap();
    assert!(g.occurrences.is_empty());
    let det = ent
        .cg_recurrence_a(c.etab, prof, PROF, r.recurrence.id)
        .await
        .unwrap();
    assert_eq!(
        (
            det.recurrence.etat.as_str(),
            det.recurrence.prochaine_echeance
        ),
        ("terminee", None)
    );
    assert_eq!(det.occurrences.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3b_saisie_visibilite_et_etats() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    let cpe = cast.cpe.user_id;
    donner(&ent, c.etab, cpe, &["achats.demander"]).await;
    // Saisie : périodicité, jours, dates, lignes.
    let ok = lait(d(2026, 12, 21), None);
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                periodicite: "annuelle".into(),
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                jour_semaine: None,
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                jour_semaine: Some(8),
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                periodicite: "mensuelle".into(),
                jour_semaine: None,
                jour_du_mois: Some(31),
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                date_debut: d(2026, 12, 1),
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                lignes: vec![],
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                date_fin: Some(d(2026, 12, 19)),
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_recurrence_a(
            c.etab,
            prof,
            PROF,
            &CreerRecurrenceBody {
                lignes: vec![ligne("x", 1, 100, "999999")],
                ..ok.clone()
            },
            t(18, 9),
        )
        .await,
    );
    // Sans le droit de demander : rien.
    interdit(
        ent.cg_creer_recurrence_a(c.etab, c.compta, COMPTA, &ok, t(18, 9))
            .await,
    );
    let mensuelle = CreerRecurrenceBody {
        periodicite: "mensuelle".into(),
        jour_semaine: None,
        jour_du_mois: Some(5),
        ..ok.clone()
    };
    let m = ent
        .cg_creer_recurrence_a(c.etab, prof, PROF, &mensuelle, t(18, 9))
        .await
        .unwrap();
    assert_eq!(m.recurrence.prochaine_echeance, Some(d(2027, 1, 5)));
    let r = ent
        .cg_creer_recurrence_a(c.etab, prof, PROF, &ok, t(18, 9))
        .await
        .unwrap();
    let id = r.recurrence.id;
    // Visibilité : le propriétaire et les valideurs ; un autre agent ne sait même pas qu'elle existe.
    assert_eq!(
        ent.cg_recurrences_a(c.etab, prof, PROF, &FiltreRecurrences::default())
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(ent
        .cg_recurrences_a(c.etab, cpe, CPE, &FiltreRecurrences::default())
        .await
        .unwrap()
        .is_empty());
    interdit(
        ent.cg_recurrences_a(
            c.etab,
            cpe,
            CPE,
            &FiltreRecurrences {
                portee: Some("toutes".into()),
            },
        )
        .await,
    );
    assert_eq!(
        ent.cg_recurrences_a(
            c.etab,
            c.compta,
            COMPTA,
            &FiltreRecurrences {
                portee: Some("toutes".into())
            }
        )
        .await
        .unwrap()
        .len(),
        2
    );
    assert_eq!(
        ent.cg_recurrence_a(c.etab, c.compta, COMPTA, id)
            .await
            .unwrap()
            .recurrence
            .id,
        id
    );
    introuvable(ent.cg_recurrence_a(c.etab, cpe, CPE, id).await);
    introuvable(
        ent.cg_modifier_recurrence_a(c.etab, cpe, CPE, id, &ok, t(18, 10))
            .await,
    );
    introuvable(
        ent.cg_generer_recurrence_a(c.etab, cpe, CPE, id, t(21, 8))
            .await,
    );
    introuvable(
        ent.cg_changer_etat_recurrence_a(
            c.etab,
            cpe,
            CPE,
            id,
            "terminer",
            &EtatRecurrenceBody {
                motif: Some("x".into()),
            },
            t(18, 10),
        )
        .await,
    );
    interdit(
        ent.cg_generer_recurrence_a(c.etab, c.compta, COMPTA, id, t(21, 8))
            .await,
    );
    // Modification : calendrier recalculé.
    let m2 = ent
        .cg_modifier_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            &CreerRecurrenceBody {
                jour_semaine: Some(3),
                ..ok.clone()
            },
            t(18, 10),
        )
        .await
        .unwrap();
    assert_eq!(m2.recurrence.prochaine_echeance, Some(d(2026, 12, 23)));
    // Suspension motivée : plus rien n'est préparé ; la reprise ne rattrape pas la période suspendue.
    invalide(
        ent.cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "suspendre",
            &EtatRecurrenceBody::default(),
            t(18, 11),
        )
        .await,
    );
    let s = ent
        .cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "suspendre",
            &EtatRecurrenceBody {
                motif: Some("vacances".into()),
            },
            t(18, 11),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            s.recurrence.etat.as_str(),
            s.recurrence.motif_etat.as_deref()
        ),
        ("suspendue", Some("vacances"))
    );
    assert!(ent
        .cg_generer_recurrence_a(c.etab, prof, PROF, id, t(30, 9))
        .await
        .unwrap()
        .occurrences
        .is_empty());
    assert_eq!(ent.cg_achats_systeme(c.etab, t(30, 9)).await.unwrap().0, 0);
    en_conflit(
        ent.cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "suspendre",
            &EtatRecurrenceBody {
                motif: Some("encore".into()),
            },
            t(30, 10),
        )
        .await,
    );
    let r2 = ent
        .cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "reprendre",
            &EtatRecurrenceBody::default(),
            t(30, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            r2.recurrence.etat.as_str(),
            r2.recurrence.prochaine_echeance,
            r2.recurrence.motif_etat
        ),
        ("active", Some(d(2026, 12, 30)), None)
    );
    // Terminaison motivée, définitive.
    invalide(
        ent.cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "terminer",
            &EtatRecurrenceBody::default(),
            t(30, 11),
        )
        .await,
    );
    let f = ent
        .cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "terminer",
            &EtatRecurrenceBody {
                motif: Some("plus besoin".into()),
            },
            t(30, 11),
        )
        .await
        .unwrap();
    assert_eq!(
        (f.recurrence.etat.as_str(), f.recurrence.prochaine_echeance),
        ("terminee", None)
    );
    en_conflit(
        ent.cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "reprendre",
            &EtatRecurrenceBody::default(),
            t(30, 12),
        )
        .await,
    );
    en_conflit(
        ent.cg_modifier_recurrence_a(c.etab, prof, PROF, id, &ok, t(30, 12))
            .await,
    );
    invalide(
        ent.cg_changer_etat_recurrence_a(
            c.etab,
            prof,
            PROF,
            id,
            "supprimer",
            &EtatRecurrenceBody::default(),
            t(30, 12),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3b_relances_du_valideur() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    // Le demandeur détient aussi le droit de valider : il n'est jamais relancé sur sa propre demande (R-CG23).
    donner(&ent, c.etab, prof, &["achats.valider"]).await;
    budget_vote(&ent, &c, &[("606400", 1_000_000)]).await;
    let dm = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande("Cartouches", vec![ligne("Cartouches", 2, 10_000, "606400")]),
            t(10, 9),
        )
        .await
        .unwrap();
    let id = dm.demande.id;
    // Brouillon : rien à relancer ; soumise le 10 à 9 h.
    en_conflit(
        ent.cg_relancer_demande_a(c.etab, prof, PROF, id, t(10, 9))
            .await,
    );
    ent.cg_soumettre_demande_a(
        c.etab,
        prof,
        PROF,
        id,
        &SoumettreDemandeBody::default(),
        t(10, 9),
    )
    .await
    .unwrap();
    // Réglages : bornes et droit.
    interdit(
        ent.cg_achats_relance_parametres_modifier_a(
            c.etab,
            prof,
            PROF,
            &ModifierAchatsParametreBody {
                relance_max: Some(2),
                ..Default::default()
            },
            t(10, 10),
        )
        .await,
    );
    invalide(
        ent.cg_achats_relance_parametres_modifier_a(
            c.etab,
            c.sec,
            SEC,
            &ModifierAchatsParametreBody {
                relance_max: Some(0),
                ..Default::default()
            },
            t(10, 10),
        )
        .await,
    );
    let p = ent
        .cg_achats_relance_parametres_a(c.etab, prof, PROF)
        .await
        .unwrap();
    assert_eq!(
        (
            p.relance_apres_jours,
            p.relance_intervalle_jours,
            p.relance_max,
            p.rattrapage_max_jours
        ),
        (3, 2, 4, 7)
    );
    let p = ent
        .cg_achats_relance_parametres_modifier_a(
            c.etab,
            c.sec,
            SEC,
            &ModifierAchatsParametreBody {
                relance_max: Some(2),
                ..Default::default()
            },
            t(10, 10),
        )
        .await
        .unwrap();
    assert_eq!(p.relance_max, 2);
    // Avant 3 jours : rien. Au 13 : une relance à la comptabilité seulement (ni le demandeur, ni personne d'autre).
    assert_eq!(ent.cg_achats_systeme(c.etab, t(12, 9)).await.unwrap().1, 0);
    assert_eq!(ent.cg_achats_systeme(c.etab, t(13, 9)).await.unwrap().1, 1);
    assert_eq!(nb_notifs(&ent, c.etab, c.compta, "achats.relance").await, 1);
    assert_eq!(nb_notifs(&ent, c.etab, prof, "achats.relance").await, 0);
    // Idempotence puis intervalle de 2 jours : le 15, deuxième relance ; le plafond (2) interdit la suivante.
    assert_eq!(ent.cg_achats_systeme(c.etab, t(13, 10)).await.unwrap().1, 0);
    assert_eq!(ent.cg_achats_systeme(c.etab, t(14, 9)).await.unwrap().1, 0);
    assert_eq!(ent.cg_achats_systeme(c.etab, t(15, 9)).await.unwrap().1, 1);
    assert_eq!(ent.cg_achats_systeme(c.etab, t(30, 9)).await.unwrap().1, 0);
    assert_eq!(nb_relances(&ent, c.etab, id).await, 2);
    // Vue : le demandeur voit l'âge et les relances ; le valideur la file à traiter (pas ses propres demandes).
    let mes = ent
        .cg_demandes_en_attente_a(c.etab, prof, PROF, &FiltreEnAttente::default(), t(15, 10))
        .await
        .unwrap();
    assert_eq!(
        (mes.len(), mes[0].nb_relances, mes[0].jours_attente),
        (1, 2, 5)
    );
    assert!(!mes[0].relance_possible);
    let a_traiter = FiltreEnAttente {
        portee: Some("a_traiter".into()),
    };
    assert_eq!(
        ent.cg_demandes_en_attente_a(c.etab, c.compta, COMPTA, &a_traiter, t(15, 10))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .cg_demandes_en_attente_a(c.etab, prof, PROF, &a_traiter, t(15, 10))
        .await
        .unwrap()
        .is_empty());
    interdit(
        ent.cg_demandes_en_attente_a(c.etab, c.sec, SEC, &a_traiter, t(15, 10))
            .await,
    );
    // Relance manuelle : le demandeur seul, au plus une fois par jour.
    interdit(
        ent.cg_relancer_demande_a(c.etab, c.compta, COMPTA, id, t(15, 10))
            .await,
    );
    en_conflit(
        ent.cg_relancer_demande_a(c.etab, prof, PROF, id, t(15, 10))
            .await,
    );
    let r = ent
        .cg_relancer_demande_a(c.etab, prof, PROF, id, t(17, 10))
        .await
        .unwrap();
    assert_eq!(r.nb_destinataires, 1);
    assert_eq!(nb_relances(&ent, c.etab, id).await, 3);
    // La demande d'un autre ne se relance pas (introuvable) ; une demande décidée n'est plus relancée.
    donner(&ent, c.etab, cast.cpe.user_id, &["achats.demander"]).await;
    introuvable(
        ent.cg_relancer_demande_a(c.etab, cast.cpe.user_id, CPE, id, t(18, 10))
            .await,
    );
    ent.cg_valider_demande_a(
        c.etab,
        c.compta,
        COMPTA,
        id,
        &DecisionDemandeBody::default(),
        t(18, 11),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_relancer_demande_a(c.etab, prof, PROF, id, t(20, 10))
            .await,
    );
    assert_eq!(ent.cg_achats_systeme(c.etab, t(31, 9)).await.unwrap().1, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3b_regroupement_propose() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    budget_vote(&ent, &c, &[("606400", 1_000_000)]).await;
    let a = fournisseur(&ent, &c, "Papeterie A", None).await;
    let b = fournisseur(&ent, &c, "Papeterie B", None).await;
    let mut valides = Vec::new();
    for (f, objet) in [(a.id, "Cartouches"), (a.id, "Papier"), (b.id, "Feutres")] {
        let dm = ent
            .cg_creer_demande_a(
                c.etab,
                prof,
                PROF,
                &CreerDemandeBody {
                    fournisseur_id: Some(f),
                    ..demande(objet, vec![ligne(objet, 1, 10_000, "606400")])
                },
                t(10, 9),
            )
            .await
            .unwrap();
        ent.cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            dm.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 10),
        )
        .await
        .unwrap();
        ent.cg_valider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            dm.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 11),
        )
        .await
        .unwrap();
        valides.push(dm.demande.id);
    }
    // Droit de commander : le secrétariat ; ni le demandeur ni la comptabilité.
    interdit(ent.cg_demandes_regroupables_a(c.etab, prof, PROF).await);
    interdit(
        ent.cg_demandes_regroupables_a(c.etab, c.compta, COMPTA)
            .await,
    );
    let g = ent
        .cg_demandes_regroupables_a(c.etab, c.sec, SEC)
        .await
        .unwrap();
    // Un fournisseur seul n'est pas un regroupement.
    assert_eq!(g.len(), 1);
    assert_eq!(
        (
            g[0].fournisseur_id,
            g[0].nb_demandes,
            g[0].total_ht_centimes
        ),
        (a.id, 2, 20_000)
    );
    assert_eq!(g[0].demandes.len(), 2);
    // Une fois commandées, les demandes ne sont plus proposées.
    sqlx::query(
        "UPDATE ent_cg_demande SET etat = 'commandee' WHERE etablissement_id = $1 AND id = ANY($2)",
    )
    .bind(c.etab)
    .bind(&valides[..2])
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent
        .cg_demandes_regroupables_a(c.etab, c.sec, SEC)
        .await
        .unwrap()
        .is_empty());
}
