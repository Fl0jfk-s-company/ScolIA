//! Socle 40, lot R1 « droit au repas » : tests contre la base locale (feature `labo`). Sans `ENT_DATABASE_URL`,
//! scénarios ignorés.
//!
//! R-RS5 une seule fonction de droit (grille, non-repas, dispenses de R0, fermetures, passages), R-RS6 non-repas
//! automatiques idempotents et annulables à la source, R-RS7 cause codée, DC-07 (voyage retiré partout).

use super::*;
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use domain_eleve::{CauseNonRepas, FormuleCode, JoursMasque, SourceNonRepas};
use ent_auth::Role;
use uuid::Uuid;

fn lundi_futur() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() + Duration::days(21);
    while j.weekday() != Weekday::Mon {
        j += Duration::days(1);
    }
    j
}

/// Midi (UTC) du jour donné.
fn instant(j: NaiveDate) -> chrono::DateTime<Utc> {
    Utc.from_utc_datetime(&j.and_hms_opt(10, 0, 0).unwrap())
}

/// Un service neuf (lundi à vendredi) avec une grille de forfait pour l'élève, dans une base partagée par les tests.
async fn service_et_grille(ent: &PgEnt, etab: Uuid, eleve: Uuid, debut: NaiveDate) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind)
         VALUES ($1, $2, $3, 'Service R1', 'soir')",
    )
    .bind(id)
    .bind(etab)
    .bind(format!("r1-{id}"))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_grille_repas (id, etablissement_id, eleve_id, activite_id, lun, mar, mer, jeu, ven, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, true, true, true, true, true, $4)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(id)
    .bind(debut)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn statut(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    act: Uuid,
    j: NaiveDate,
) -> (String, Option<String>) {
    let l = ent
        .droit_repas(etab, eleve, act, j)
        .await
        .unwrap()
        .expect("ligne de droit");
    (l.statut.to_string(), l.cause.map(str::to_string))
}

#[tokio::test]
async fn le_droit_unique_et_dc07_le_voyage_retire_le_repas_une_seule_fois() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    let act = service_et_grille(&ent, etab, lea, lundi).await;
    let sortie = Uuid::new_v4();

    assert_eq!(
        statut(&ent, etab, lea, act, lundi).await,
        ("du".into(), None)
    );
    // Le week-end n'est pas servi : aucune ligne.
    assert!(ent
        .droit_repas(etab, lea, act, lundi + Duration::days(5))
        .await
        .unwrap()
        .is_none());

    // La sortie retire lundi et mardi ; la même fonction de droit le dit pour tous les usages.
    let n = ent
        .retirer_repas(
            etab,
            lea,
            lundi,
            lundi + Duration::days(1),
            CauseNonRepas::SortieScolaire,
            SourceNonRepas::Sortie,
            Some(sortie),
        )
        .await
        .unwrap();
    assert!(n >= 2, "une ligne par service actif et par jour : {n}");
    assert_eq!(
        statut(&ent, etab, lea, act, lundi).await,
        ("non_du".into(), Some("sortie_scolaire".into()))
    );
    assert_eq!(
        statut(&ent, etab, lea, act, lundi + Duration::days(2))
            .await
            .0,
        "du"
    );

    // Idempotent : rejouer le même fait ne crée rien.
    let encore = ent
        .retirer_repas(
            etab,
            lea,
            lundi,
            lundi + Duration::days(1),
            CauseNonRepas::SortieScolaire,
            SourceNonRepas::Sortie,
            Some(sortie),
        )
        .await
        .unwrap();
    assert_eq!(encore, 0);

    // Le fait source disparaît : le repas revient, la trace reste (annulée, jamais supprimée).
    let rendu = ent
        .rendre_repas(etab, SourceNonRepas::Sortie, sortie, Some(lea))
        .await
        .unwrap();
    assert!(rendu >= 2);
    assert_eq!(statut(&ent, etab, lea, act, lundi).await.0, "du");
    let restantes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_repas_non_repas WHERE etablissement_id = $1 AND source_id = $2 AND annule_le IS NOT NULL",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(restantes >= 2);
    // Une ligne ne se supprime pas ni ne se réécrit (déclencheur).
    for sql in [
        "DELETE FROM ent_repas_non_repas WHERE source_id = $1",
        "UPDATE ent_repas_non_repas SET cause = 'autre' WHERE source_id = $1",
        "UPDATE ent_repas_non_repas SET annule_le = NULL, annule_par = NULL WHERE source_id = $1",
    ] {
        let r = sqlx::query(sql)
            .bind(sortie)
            .execute(ent.pool_verif())
            .await;
        assert!(r.is_err(), "{sql}");
    }
}

#[tokio::test]
async fn la_cause_la_plus_forte_l_emporte_et_les_dispenses_de_r0_sont_lues() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    let act = service_et_grille(&ent, etab, lea, lundi).await;
    let mardi = lundi + Duration::days(1);

    // Une dispense de la famille (R0, ancien code « panier_fourni ») ...
    sqlx::query(
        "INSERT INTO ent_eleve_dispense_repas (id, etablissement_id, eleve_id, activite_id, jour, motif, source, cause)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'x', 'parent', 'panier_fourni')",
    )
    .bind(etab)
    .bind(lea)
    .bind(act)
    .bind(mardi)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        statut(&ent, etab, lea, act, mardi).await,
        ("non_du".into(), Some("panier_famille".into()))
    );
    // ... et une exclusion de la discipline : la plus forte gagne, toutes sont gardées pour l'explication.
    ent.retirer_repas(
        etab,
        lea,
        mardi,
        mardi,
        CauseNonRepas::Exclusion,
        SourceNonRepas::Discipline,
        Some(Uuid::new_v4()),
    )
    .await
    .unwrap();
    let l = ent
        .droit_repas(etab, lea, act, mardi)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(l.cause, Some("exclusion"));
    assert_eq!(l.causes, vec!["exclusion", "panier_famille"]);
    assert!(l.explication.contains("exclusion") && l.explication.contains("1 autre"));
}

#[tokio::test]
async fn le_calendrier_ferme_le_service_et_un_passage_sans_droit_est_hors_droit() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    let act = service_et_grille(&ent, etab, lea, lundi).await;
    let mercredi = lundi + Duration::days(2);

    // Vacances du mercredi au jeudi (calendrier existant).
    sqlx::query(
        "INSERT INTO ent_periode_vacances (id, etablissement_id, libelle, kind, debut, fin, created_by_user_id)
         VALUES (gen_random_uuid(), $1, 'Test R1', 'fermeture', $2, $3, $4)",
    )
    .bind(etab)
    .bind(mercredi)
    .bind(mercredi + Duration::days(1))
    .bind(cast.admin.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let l = ent
        .droit_repas(etab, lea, act, mercredi)
        .await
        .unwrap()
        .expect("jour inscrit fermé : une ligne");
    assert_eq!((l.statut, l.cause), ("rien", Some("fermeture")));
    assert_eq!(l.explication, "Pas de service ce jour-là.");

    // Un passage un jour sans inscription (semaine précédant la grille) : servi sans droit.
    let avant = lundi - Duration::days(7);
    sqlx::query(
        "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'h1:' || repeat('a', 64), 'manuel')",
    )
    .bind(etab)
    .bind(lea)
    .bind(act)
    .bind(avant)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(statut(&ent, etab, lea, act, avant).await.0, "hors_droit");
}

#[tokio::test]
async fn non_repas_du_personnel_cause_codee_delai_droits_et_annulation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    let act = service_et_grille(&ent, etab, lea, lundi).await;
    let (secr, role) = (cast.administratif.user_id, Role::Administratif.as_str());
    let now = instant(lundi - Duration::days(3));
    let saisi = |jour, cause| NonRepasSaisi {
        eleve_id: lea,
        activite_id: act,
        jour,
        cause,
    };

    // Une famille ne pose pas de non-repas du personnel.
    let r = ent
        .non_repas_poser_for_actor(
            etab,
            Role::Parent.as_str(),
            cast.parent_lea.user_id,
            saisi(lundi, CauseNonRepas::RendezVous),
            now,
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    // La fermeture vient du calendrier : elle ne se pose pas à la main.
    let r = ent
        .non_repas_poser_for_actor(
            etab,
            role,
            secr,
            saisi(lundi, CauseNonRepas::Fermeture),
            now,
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
    // Au-delà du délai a posteriori (7 jours) : refusé.
    let r = ent
        .non_repas_poser_for_actor(
            etab,
            role,
            secr,
            saisi(lundi - Duration::days(20), CauseNonRepas::RendezVous),
            now,
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(_, _))), "{r:?}");

    // Pose valide, rejouée sans doublon.
    ent.non_repas_poser_for_actor(
        etab,
        role,
        secr,
        saisi(lundi, CauseNonRepas::DecisionEtablissement),
        now,
    )
    .await
    .unwrap();
    ent.non_repas_poser_for_actor(
        etab,
        role,
        secr,
        saisi(lundi, CauseNonRepas::DecisionEtablissement),
        now,
    )
    .await
    .unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_repas_non_repas WHERE etablissement_id = $1 AND activite_id = $2 AND annule_le IS NULL",
    )
    .bind(etab)
    .bind(act)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        statut(&ent, etab, lea, act, lundi).await,
        ("non_du".into(), Some("decision_etablissement".into()))
    );

    // Un non-repas venu d'un autre module ne s'annule pas ici ; celui du secrétariat, si.
    let mardi = lundi + Duration::days(1);
    ent.retirer_repas(
        etab,
        lea,
        mardi,
        mardi,
        CauseNonRepas::Stage,
        SourceNonRepas::Stage,
        Some(Uuid::new_v4()),
    )
    .await
    .unwrap();
    let id_auto: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_repas_non_repas WHERE etablissement_id = $1 AND activite_id = $2 AND source_socle = 'stage'",
    )
    .bind(etab)
    .bind(act)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .non_repas_annuler_for_actor(etab, role, secr, id_auto, now)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
    let id_staff: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_repas_non_repas WHERE etablissement_id = $1 AND activite_id = $2 AND source_socle = 'etablissement'",
    )
    .bind(etab)
    .bind(act)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.non_repas_annuler_for_actor(etab, role, secr, id_staff, now)
        .await
        .unwrap();
    assert_eq!(statut(&ent, etab, lea, act, lundi).await.0, "du");
    // Les causes sont codées : la base refuse tout texte libre.
    let r = sqlx::query(
        "INSERT INTO ent_repas_non_repas (id, etablissement_id, eleve_id, activite_id, jour, cause, source_socle)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'il a une allergie', 'etablissement')",
    )
    .bind(etab)
    .bind(lea)
    .bind(act)
    .bind(lundi)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
    // Un élève inconnu (autre établissement) : la clé composite refuse.
    let r = ent
        .retirer_repas(
            etab,
            Uuid::new_v4(),
            lundi,
            lundi,
            CauseNonRepas::Voyage,
            SourceNonRepas::Sortie,
            None,
        )
        .await;
    assert!(r.is_err());
    // Les saisies de la famille et du personnel ne passent pas par le port automatique.
    let r = ent
        .retirer_repas(
            etab,
            lea,
            lundi,
            lundi,
            CauseNonRepas::Autre,
            SourceNonRepas::Famille,
            None,
        )
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
}

#[tokio::test]
async fn services_horaires_formules_et_points_de_service() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let act = service_et_grille(&ent, etab, lea, lundi_futur()).await;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let _ = dir;
    let h = |a, b| NaiveTime::from_hms_opt(a, b, 0).unwrap();

    // Réservé à la gestion du repas.
    let r = ent
        .point_service_poser_for_actor(etab, Role::Parent.as_str(), None, "Self", true)
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)));
    let p = ent
        .point_service_poser_for_actor(etab, role, None, "  Self principal R1 ", true)
        .await
        .unwrap();
    assert_eq!(p.libelle, "Self principal R1");
    let doublon = ent
        .point_service_poser_for_actor(etab, role, None, "Self principal R1", true)
        .await;
    assert!(matches!(
        doublon,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.point_service_poser_for_actor(etab, role, None, "   ", true)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let p = ent
        .point_service_poser_for_actor(etab, role, Some(p.id), "Self principal R1", false)
        .await
        .unwrap();
    assert!(!p.actif);
    assert!(ent
        .points_service_lister(etab)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == p.id));

    // Horaires et jours d'ouverture : le lundi fermé, le jeudi ouvert ; un service fermé tous les jours est refusé.
    let mut jours = JoursMasque::lun_ven();
    jours.lun = false;
    ent.service_horaires_poser_for_actor(etab, role, act, Some((h(11, 30), h(13, 30))), jours)
        .await
        .unwrap();
    let lundi = lundi_futur();
    let l = ent
        .droit_repas(etab, lea, act, lundi)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (l.statut, l.cause),
        ("rien", Some("fermeture")),
        "lundi fermé par le réglage du service"
    );
    assert_eq!(
        ent.droit_repas(etab, lea, act, lundi + Duration::days(3))
            .await
            .unwrap()
            .unwrap()
            .statut,
        "du"
    );
    assert!(matches!(
        ent.service_horaires_poser_for_actor(etab, role, act, None, JoursMasque::default())
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.service_horaires_poser_for_actor(etab, role, act, Some((h(13, 0), h(12, 0))), jours)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));

    // Formule : pose puis remplacement (une seule ligne par service et code).
    let saisie = FormuleSaisie {
        activite_id: act,
        code: FormuleCode::Reservation,
        ouverte_dp: true,
        ouverte_internes: true,
        ouverte_externes: false,
        ouverte_commensaux: false,
        heure_limite_reservation: Some(h(9, 30)),
        veille: false,
        heure_limite_annulation: None,
        annulation_forfait_permise: false,
    };
    let f1 = ent
        .formule_poser_for_actor(etab, role, saisie.clone())
        .await
        .unwrap();
    let f2 = ent
        .formule_poser_for_actor(
            etab,
            role,
            FormuleSaisie {
                ouverte_externes: true,
                ..saisie.clone()
            },
        )
        .await
        .unwrap();
    assert_eq!(f1.id, f2.id, "une seule ligne par service et par code");
    let liste = ent.formules_lister(etab).await.unwrap();
    assert_eq!(liste.iter().filter(|f| f.activite_id == act).count(), 1);
    assert!(
        liste
            .iter()
            .find(|f| f.activite_id == act)
            .unwrap()
            .ouverte_externes
    );
    // Heure limite de réservation : seulement pour la formule « réservation ».
    let r = ent
        .formule_poser_for_actor(
            etab,
            role,
            FormuleSaisie {
                code: FormuleCode::Forfait,
                ..saisie.clone()
            },
        )
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Service inconnu.
    let r = ent
        .formule_poser_for_actor(
            etab,
            role,
            FormuleSaisie {
                activite_id: Uuid::new_v4(),
                ..saisie
            },
        )
        .await;
    assert!(r.is_err());
}

/// RES-128 : une absence d'interne annoncée retire le dîner des soirs couverts.
#[tokio::test]
async fn absence_annoncee_a_l_internat_retire_le_diner() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    let act = service_et_grille(&ent, etab, lea, lundi).await;
    sqlx::query(
        "INSERT INTO ent_internat_absence (id, etablissement_id, eleve_id, du_nuit, au_nuit, annonce_par_user_id, annonce_qualite, statut)
         VALUES (gen_random_uuid(), $1, $2, $3, $3, $4, 'personnel', 'annoncee')",
    )
    .bind(etab).bind(lea).bind(lundi).bind(cast.cpe.user_id)
    .execute(ent.pool_verif()).await.unwrap();
    assert_eq!(
        statut(&ent, etab, lea, act, lundi).await,
        ("non_du".into(), Some("internat_absent".into()))
    );
    assert_eq!(
        statut(&ent, etab, lea, act, lundi + Duration::days(1))
            .await
            .0,
        "du"
    );
}

#[tokio::test]
async fn la_famille_demande_des_jours_et_la_restauration_decide() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    let act = service_et_grille(&ent, etab, lea, lundi).await;
    let jours = [true, false, false, false, false, false, false];
    let parent = cast.parent_lea.user_id;
    let cuisine = cast.direction.user_id;
    let id = ent
        .repas_demander_jours_for_actor(etab, parent, Role::Parent.as_str(), lea, act, jours, lundi)
        .await
        .unwrap();
    assert_eq!(
        ent.repas_demandes_jours_for_actor(etab, cuisine, Role::Direction.as_str())
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .repas_demande_jours_decider_for_actor(etab, parent, Role::Parent.as_str(), id, true)
        .await
        .is_err());
    ent.repas_demande_jours_decider_for_actor(etab, cuisine, Role::Direction.as_str(), id, true)
        .await
        .unwrap();
    assert_eq!(statut(&ent, etab, lea, act, lundi).await.0, "du");
    let jours_poses = ent
        .repas_jours_eleve_for_actor(etab, parent, Role::Parent.as_str(), lea)
        .await
        .unwrap();
    // La grille commence un lundi futur : elle se lit sur la table.
    let (mar,): (bool,) = sqlx::query_as(
        "SELECT mar FROM ent_eleve_grille_repas WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND date_debut = $4",
    )
    .bind(etab)
    .bind(lea)
    .bind(act)
    .bind(lundi)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(!mar);
    assert!(jours_poses
        .iter()
        .any(|j| j.activite_id == act && j.demande.is_none()));
    assert!(ent
        .repas_demande_jours_decider_for_actor(etab, cuisine, Role::Direction.as_str(), id, true)
        .await
        .is_err());
}

#[tokio::test]
async fn les_previsions_se_figent_seules_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let lundi = lundi_futur();
    service_et_grille(&ent, etab, lea, lundi).await;
    let midi = instant(lundi);
    let poses = ent.repas_previsions_auto_a(etab, midi).await.unwrap();
    assert!(poses >= 1);
    assert_eq!(ent.repas_previsions_auto_a(etab, midi).await.unwrap(), 0);
}
