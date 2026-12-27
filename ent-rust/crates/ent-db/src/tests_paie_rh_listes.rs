//! Socle 49 (paie) : listes nommées des écrans RH (feature `labo`).

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh23::engagement;
use chrono::NaiveDate;

#[tokio::test]
async fn les_noms_suivent_les_droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let du = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    let aed = engagement(&ent, c.etab, agent, "aed", "etat", du).await;
    let prive = engagement(
        &ent,
        c.etab,
        agent,
        "salarie_organisme",
        "organisme_gestion",
        du,
    )
    .await;
    // Sans droit : refus.
    interdit(
        ent.rh_engagements_nommes_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
    // Contrats de l'EPLE seuls : l'AED, jamais le salarié de l'organisme de gestion.
    donner(&ent, c.etab, c.gest, &["rh.public.gerer"]).await;
    let l = ent
        .rh_engagements_nommes_a(c.etab, c.gest, SEC)
        .await
        .unwrap();
    assert!(l
        .iter()
        .any(|e| e.engagement_id == aed && !e.nom.is_empty()));
    assert!(l.iter().all(|e| e.engagement_id != prive));
    // Régimes : tous.
    donner(&ent, c.etab, c.valid, &["rh.regime.lire"]).await;
    let l = ent
        .rh_engagements_nommes_a(c.etab, c.valid, COMPTA)
        .await
        .unwrap();
    assert!(l.iter().any(|e| e.engagement_id == prive));
    // Noms d'élèves : `rh.public.gerer` exigé.
    interdit(
        ent.rh_aesh_noms_a(c.etab, c.valid, COMPTA, uuid::Uuid::new_v4())
            .await,
    );
}
