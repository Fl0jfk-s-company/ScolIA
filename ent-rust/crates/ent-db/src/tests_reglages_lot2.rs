//! Réglages rendus réglables (relevé du 22/12/2026) : repas (SE01, SE02) et lecture du registre.
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::restauration_r1::FormuleSaisie;
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use domain_eleve::{
    CauseDispense, DispenseSource, FormuleCode, PoserDispenseRepas, RepasActiviteKind,
};
use ent_auth::Role;
use uuid::Uuid;

fn jour_ouvre_futur() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() + Duration::days(21);
    while matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j += Duration::days(1);
    }
    j
}

#[tokio::test]
async fn repas_formule_appliquee_et_eleve_selon_le_reglage() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let midi = ent
        .list_repas_activites(etab)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.kind == RepasActiviteKind::Midi)
        .unwrap();
    let j = jour_ouvre_futur();
    let parent = cast.parent_lea.user_id;
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let eleve: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(lea)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let cmd = |jour: NaiveDate, user: Uuid| PoserDispenseRepas {
        etablissement_id: etab,
        eleve_id: lea,
        activite_id: midi.id,
        jour,
        cause: CauseDispense::RendezVous,
        source: DispenseSource::Parent,
        actor_user_id: Some(user.to_string()),
    };
    // 6 h UTC : avant 9 h 30 à Paris.
    let matin = Utc.from_utc_datetime(&j.and_hms_opt(6, 0, 0).unwrap());
    let formule = |code, veille: bool, permise: bool| FormuleSaisie {
        activite_id: midi.id,
        code,
        ouverte_dp: true,
        ouverte_internes: true,
        ouverte_externes: false,
        ouverte_commensaux: false,
        heure_limite_reservation: None,
        veille,
        heure_limite_annulation: NaiveTime::from_hms_opt(20, 0, 0),
        annulation_forfait_permise: permise,
    };

    // SE02 : l'élève mineur ne le peut pas par défaut.
    let r = ent
        .poser_dispense_repas_for_actor(Role::Eleve.as_str(), cmd(j, eleve), matin)
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");

    let veille_au_soir =
        Utc.from_utc_datetime(&(j - Duration::days(1)).and_hms_opt(23, 0, 0).unwrap());
    // SE01 : seule la formule à réservation est saisie, sa règle « la veille » vaut.
    ent.formule_poser_for_actor(
        etab,
        Role::Admin.as_str(),
        formule(FormuleCode::Reservation, true, false),
    )
    .await
    .unwrap();
    let r = ent
        .poser_dispense_repas_for_actor(Role::Parent.as_str(), cmd(j, parent), veille_au_soir)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
    // Forfait saisi : lui seul vaut pour l'élève inscrit, ici annulation non permise.
    ent.formule_poser_for_actor(
        etab,
        Role::Admin.as_str(),
        formule(FormuleCode::Forfait, false, false),
    )
    .await
    .unwrap();
    let r = ent
        .poser_dispense_repas_for_actor(Role::Parent.as_str(), cmd(j, parent), matin)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
    ent.formule_poser_for_actor(
        etab,
        Role::Admin.as_str(),
        formule(FormuleCode::Forfait, false, true),
    )
    .await
    .unwrap();
    // Le jour même après minuit : « la veille » de la réservation ne s'impose pas au forfait.
    let dispense = ent
        .poser_dispense_repas_for_actor(Role::Parent.as_str(), cmd(j, parent), veille_au_soir)
        .await
        .unwrap();
    // Annulation retirée ensuite : la famille peut encore remettre le repas.
    ent.formule_poser_for_actor(
        etab,
        Role::Admin.as_str(),
        formule(FormuleCode::Forfait, false, false),
    )
    .await
    .unwrap();
    ent.annuler_dispense_repas_for_actor(
        etab,
        dispense.id,
        parent,
        Role::Parent.as_str(),
        veille_au_soir,
    )
    .await
    .unwrap();
}

/// DI01 : sans profil disciplinaire enregistré, le cadre suit le secteur de la fiche établissement.
#[tokio::test]
async fn discipline_suit_le_secteur_de_la_fiche() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let role = Role::Direction.as_str();
    let p = ent
        .discipline_profil_for_actor(etab, dir, role)
        .await
        .unwrap();
    assert_eq!(p.cadre, "eple");
    let a = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: dir,
        role,
    };
    let fiche = serde_json::from_value(serde_json::json!({
        "nom_officiel": "Lycée privé", "secteur": "prive_sous_contrat"
    }))
    .unwrap();
    ent.structure_profil_definir(&a, fiche).await.unwrap();
    let p = ent
        .discipline_profil_for_actor(etab, dir, role)
        .await
        .unwrap();
    assert_eq!(p.cadre, "prive_sous_contrat");
}

/// VS31 : ni un parent ni un élève ne pose une dispense de cours directement active.
#[tokio::test]
async fn une_famille_ne_pose_pas_de_dispense_sans_decision() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let jour = domain_eleve::today_utc();
    for (role, acteur) in [
        (Role::Parent, cast.parent_lea.user_id),
        (Role::Eleve, cast.parent_lea.user_id),
    ] {
        let r = ent
            .poser_dispense_vs_for_actor(
                role.as_str(),
                domain_eleve::PoserDispenseVs {
                    etablissement_id: cast.etablissement_id,
                    eleve_id: cast.eleve_lea_id,
                    motif: "eps".into(),
                    debut: jour,
                    fin: jour,
                    commentaire: "x".into(),
                    actor_user_id: acteur,
                },
            )
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    }
}
