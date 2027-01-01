//! Socle 30, lot CH11 : compteurs de consommation du modèle (migration 2604), contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Seules les demandes avec modèle sont comptées ; jetons cumulés ; coût estimé prudent | `compteurs_avec_modele_seulement` |
//! | Compteurs reconstructibles depuis le journal après suppression de la table | `reconstruction_depuis_le_journal` |

use super::*;
use crate::ia_repo::{IaReglageModif, MesureIa};
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn preparer(ent: &PgEnt, etab: Uuid, adm: Uuid, prof: Uuid) {
    donner(ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    donner(ent, etab, prof, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    sqlx::query("DELETE FROM ent_ia_consommation WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

#[tokio::test]
async fn compteurs_avec_modele_seulement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let avant = ent.ia_consommation(etab, prof, "prof").await.unwrap();

    // Sans modèle : rien n'est compté.
    ent.ia_tracer_demande(
        etab,
        prof,
        "assistant.etat",
        false,
        true,
        MesureIa::default(),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.ia_consommation(etab, prof, "prof").await.unwrap(),
        avant
    );

    // Avec modèle : un appel et les jetons ; un échec compte aussi un appel (pas de martelage), sans jeton.
    let m = MesureIa {
        jetons_entree: Some(6_000),
        jetons_sortie: Some(4_001),
        duree_ms: Some(120),
    };
    ent.ia_tracer_demande(etab, prof, "texte.reformuler", true, true, m)
        .await
        .unwrap();
    ent.ia_tracer_demande(
        etab,
        prof,
        "texte.reformuler",
        true,
        false,
        MesureIa::default(),
    )
    .await
    .unwrap();
    let c = ent.ia_consommation(etab, prof, "prof").await.unwrap();
    assert_eq!(c.appels_aujourdhui, avant.appels_aujourdhui + 2);
    assert_eq!(c.jetons_entree_mois, avant.jetons_entree_mois + 6_000);
    assert_eq!(c.jetons_sortie_mois, avant.jetons_sortie_mois + 4_001);
    assert!(c.cout_estime_mois_centimes > avant.cout_estime_mois_centimes);
    // Les compteurs de la personne ne sont pas ceux d'un autre.
    assert_eq!(
        ent.ia_consommation(etab, adm, "admin")
            .await
            .unwrap()
            .appels_aujourdhui,
        0
    );
}

#[tokio::test]
async fn reconstruction_depuis_le_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let m = MesureIa {
        jetons_entree: Some(100),
        jetons_sortie: Some(50),
        duree_ms: None,
    };
    for _ in 0..3 {
        ent.ia_tracer_demande(etab, prof, "texte.reformuler", true, true, m)
            .await
            .unwrap();
    }
    ent.ia_tracer_demande(
        etab,
        prof,
        "assistant.etat",
        false,
        true,
        MesureIa::default(),
    )
    .await
    .unwrap();
    let avant = ent.ia_consommation(etab, prof, "prof").await.unwrap();

    // Suppression volontaire de la table, puis reconstruction par l'administrateur (le professeur n'en a pas le droit).
    sqlx::query("DELETE FROM ent_ia_consommation WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        ent.ia_consommation(etab, prof, "prof")
            .await
            .unwrap()
            .appels_aujourdhui,
        0
    );
    assert!(ent
        .ia_consommation_reconstruire(etab, prof, "prof")
        .await
        .is_err());
    assert!(
        ent.ia_consommation_reconstruire(etab, adm, "admin")
            .await
            .unwrap()
            >= 1
    );
    // Le journal garde l'historique entier de l'établissement : la reconstruction redonne au moins ce qui avait été compté ce jour-là.
    let apres = ent.ia_consommation(etab, prof, "prof").await.unwrap();
    assert!(apres.appels_aujourdhui >= avant.appels_aujourdhui);
    assert!(apres.jetons_entree_mois >= avant.jetons_entree_mois);
}

/// AST-285 : au-delà de son budget de jetons du jour, une personne ne peut plus rien envoyer au modèle ; 0 enlève la limite.
#[tokio::test]
async fn budget_de_jetons_par_personne() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let regler = |budget| {
        let modif = IaReglageModif {
            budget_jetons_personne_jour: Some(budget),
            ..Default::default()
        };
        let ent = &ent;
        async move { ent.ia_parametrer(etab, adm, "admin", &modif).await.unwrap() }
    };
    let reserver = || ent.ia_envoi_reserver(etab, prof, ent_ia::Profil::Personnel, "texte.reformuler");
    regler(5_000).await;
    assert!(reserver().await.unwrap().is_some());
    let m = MesureIa {
        jetons_entree: Some(4_000),
        jetons_sortie: Some(2_000),
        duree_ms: Some(1),
    };
    ent.ia_tracer_demande(etab, prof, "texte.reformuler", true, true, m)
        .await
        .unwrap();
    assert!(reserver().await.unwrap().is_none(), "budget dépassé");
    regler(0).await;
    assert!(reserver().await.unwrap().is_some(), "0 : pas de limite");
}

/// AST-209, AST-244 : un signalement sensible ferme la fonction à tous sauf à qui règle l'assistant ; il la rouvre.
#[tokio::test]
async fn signalement_sensible_met_en_observation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let tache = "assistant.etat";
    let decider = || ent.ia_decider(etab, prof, "prof", ent_ia::Profil::Personnel, tache);
    assert!(decider().await.unwrap().is_ok());
    let trace = crate::ia_journal::EntreeJournal::simple(
        prof,
        ent_ia::Profil::Personnel,
        tache,
        crate::ia_journal::DecisionJournal::Autorise,
    );
    let journal = ent.ia_tracer_entree(etab, &trace).await.unwrap();
    ent.ia_retour_poser(etab, prof, "prof", journal, false, Some("sensible"))
        .await
        .unwrap();
    assert_eq!(decider().await.unwrap(), Err(ent_ia::Refus::TacheFermee));
    assert!(ent.ia_observations(etab, prof, "prof").await.is_err());
    let l = ent.ia_observations(etab, adm, "admin").await.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].origine, "signalement");
    ent.ia_observation_regler(etab, adm, "admin", tache, false)
        .await
        .unwrap();
    assert!(decider().await.unwrap().is_ok());
    // L'établissement coupe l'automatisme : le même signalement ne ferme plus la fonction.
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &crate::ia_repo::IaReglageModif { observation_automatique: Some(false), ..Default::default() },
    )
    .await
    .unwrap();
    ent.ia_retour_poser(etab, prof, "prof", journal, false, Some("sensible")).await.unwrap();
    assert!(decider().await.unwrap().is_ok(), "automatisme coupé");
}
