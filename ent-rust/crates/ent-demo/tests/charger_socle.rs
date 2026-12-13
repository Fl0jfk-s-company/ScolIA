//! Palier 2 contre la base locale (`ENT_DATABASE_URL`) ; ignoré sans base. Rejouable : un 2e passage ne crée rien.
use ent_db::PgEnt;
use std::path::Path;

#[tokio::test]
async fn socle_charge_puis_rejoue_sans_doublon() {
    let Some(url) = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
    else {
        eprintln!("skip : ENT_DATABASE_URL");
        return;
    };
    ent_demo::exiger_base_locale(
        &url,
        std::env::var("SCOLA_ENV").ok().as_deref(),
        std::env::var("ENT_ENV").ok().as_deref(),
    )
    .unwrap();
    let dossier = std::env::var("ENT_DEMO_DONNEES").unwrap_or_else(|_| "tests/donnees_mini".into());
    let jeu = ent_demo::Jeu::lire(Path::new(&dossier)).expect("jeu");
    let ent = PgEnt::connect(&url).await.expect("base");
    ent.migrate().await.expect("migrations");
    let r1 = ent_demo::charger::charger_socle(&ent, &jeu, "MotDePasseDemo!2026")
        .await
        .expect("1er passage");
    assert!(r1.etablissement.is_some());
    let r2 = ent_demo::charger::charger_socle(&ent, &jeu, "MotDePasseDemo!2026")
        .await
        .expect("2e passage");
    assert_eq!(
        (r2.matieres, r2.salles, r2.classes),
        (0, 0, 0),
        "rejeu : rien de nouveau"
    );
}
