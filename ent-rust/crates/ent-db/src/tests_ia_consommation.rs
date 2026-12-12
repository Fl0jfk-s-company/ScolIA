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
    assert!(c.cout_estime_mois_centimes >= avant.cout_estime_mois_centimes + 1);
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
