//! Paliers des modules récents contre la base locale (`ENT_DATABASE_URL`) ; ignoré sans base.
//! Chargés deux fois : le second passage ne crée rien.
use ent_db::PgEnt;
use std::path::Path;

#[tokio::test]
async fn bourses_et_examens_charges_puis_rejoues() {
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
    let jeu = ent_demo::Jeu::lire(Path::new("tests/donnees_mini")).expect("jeu");
    assert_eq!(ent_demo::controler(&jeu), Vec::<String>::new());
    let ent = PgEnt::connect(&url).await.expect("base");
    ent.migrate().await.expect("migrations");
    let r = ent_demo::charger::charger_socle(&ent, &jeu, "MotDePasseDemo!2026")
        .await
        .expect("socle");
    let (etab, admin) = (
        r.etablissement.expect("établissement"),
        r.admin.expect("admin"),
    );
    ent_demo::charger::charger_eleves(&ent, &jeu, etab, admin)
        .await
        .expect("élèves");

    let b1 = ent_demo::charger_modules::charger_bourses(&ent, &jeu, etab, admin)
        .await
        .expect("bourses");
    let b2 = ent_demo::charger_modules::charger_bourses(&ent, &jeu, etab, admin)
        .await
        .expect("bourses, rejeu");
    assert_eq!(b2, (false, 0), "rejeu des bourses : rien de nouveau");
    assert!(
        b1.0 || b1.1 == 0,
        "campagne créée au premier passage (ou déjà là)"
    );

    let e1 = ent_demo::charger_modules::charger_examens(&ent, &jeu, etab, admin)
        .await
        .expect("examens");
    let e2 = ent_demo::charger_modules::charger_examens(&ent, &jeu, etab, admin)
        .await
        .expect("examens, rejeu");
    assert_eq!(e2, (0, 0, 0), "rejeu des examens : rien de nouveau");
    assert!(
        e1.0 + e1.1 + e1.2 == 0 || e1.1 == 2,
        "deux épreuves créées la première fois : {e1:?}"
    );
}
