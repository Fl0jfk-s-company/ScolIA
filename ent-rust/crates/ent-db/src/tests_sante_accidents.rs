//! Registre des accidents d'élèves : droits, versions, dates, élève protégé (feature `labo`).

use super::*;
use crate::sante_accidents::SaisieAccident;
use chrono::{Duration, Utc};
use uuid::Uuid;

#[tokio::test]
async fn accidents_droits_versions_et_protege() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    let etab = cast.etablissement_id;
    let (cpe, prof, parent) = (
        (cast.cpe.user_id, "cpe"),
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    );
    let lea = cast.eleve_lea_id;
    let saisie = || SaisieAccident {
        eleve_id: lea,
        survenu_le: Utc::now() - Duration::hours(2),
        lieu: "Cour".into(),
        circonstances: "Chute pendant la récréation.".into(),
        soins: vec!["froid".into()],
        temoins: String::new(),
        suite: "en_classe".into(),
        complement: String::new(),
        declaration: "a_faire".into(),
        declaration_le: None,
        declaration_reference: None,
    };

    // Module santé inactif : rien ne s'écrit.
    assert!(ent
        .sante_accident_declarer_for_actor(etab, cpe.0, cpe.1, saisie())
        .await
        .is_err());
    ent.sante_niveau_labo(etab, true).await.unwrap();
    for (u, r) in [prof, parent] {
        assert!(matches!(
            ent.sante_accident_declarer_for_actor(etab, u, r, saisie())
                .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.sante_accidents_for_actor(etab, u, r, None, None).await,
            Err(EntDbError::Forbidden)
        ));
    }
    let mut future = saisie();
    future.declaration = "faite".into();
    future.declaration_le = Some((Utc::now() + Duration::days(10)).date_naive());
    assert!(
        ent.sante_accident_declarer_for_actor(etab, cpe.0, cpe.1, future)
            .await
            .is_err(),
        "déclaration future"
    );

    let id = ent
        .sante_accident_declarer_for_actor(etab, cpe.0, cpe.1, saisie())
        .await
        .expect("déclaration");
    ent.sante_accident_corriger_for_actor(etab, cpe.0, cpe.1, id, 1, saisie(), false)
        .await
        .expect("correction");
    assert!(
        ent.sante_accident_corriger_for_actor(etab, cpe.0, cpe.1, id, 1, saisie(), false)
            .await
            .is_err(),
        "version périmée"
    );
    let lignes = ent
        .sante_accidents_for_actor(etab, cpe.0, cpe.1, None, None)
        .await
        .expect("liste");
    assert_eq!(lignes.len(), 1);
    assert_eq!(
        (lignes[0].version, lignes[0].circonstances.as_str()),
        (2, "Chute pendant la récréation.")
    );

    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du)
         VALUES ($1, $2, $3, 'enc:v1:x', '2026-01-01')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lea)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent
        .sante_accidents_for_actor(etab, cpe.0, cpe.1, None, None)
        .await
        .unwrap()
        .is_empty());
    let export = ent
        .sante_accidents_export_for_actor(etab, cpe.0, cpe.1, None, None)
        .await
        .unwrap();
    assert_eq!(export.contenu.lines().count(), 1, "en-tête seul");
}
