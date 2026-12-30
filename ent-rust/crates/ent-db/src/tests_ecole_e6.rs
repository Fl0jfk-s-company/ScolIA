//! Socle 50, lot E50-6 : convention et liste communale, contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::NaiveDate;
use uuid::Uuid;

#[tokio::test]
async fn liste_communale_limitee_par_la_convention() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1")
        .bind(c)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, '2090-09-01')",
    )
    .bind(etab).bind(annee).bind(lea).bind(c)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let user = Uuid::new_v4();
    let jour: NaiveDate = "2090-11-01".parse().unwrap();
    let conv = |avec_naissance, avec_regime, actif| ConventionCommuneSaisie {
        site_id: s,
        libelle: "Mairie".into(),
        avec_naissance,
        avec_regime,
        avec_cantine: false,
        avec_periscolaire: false,
        actif,
    };

    // Sans convention : refus. Droits : seule la gestion du référentiel pose la convention.
    assert!(ent
        .ecole_liste_commune_exporter_for_actor(etab, "direction", user, s, jour)
        .await
        .is_err());
    assert!(matches!(
        ent.ecole_convention_poser_for_actor(etab, "parent", conv(false, false, true))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .ecole_convention_poser_for_actor(
            etab,
            "direction",
            ConventionCommuneSaisie {
                libelle: " ".into(),
                ..conv(false, false, true)
            }
        )
        .await
        .is_err());
    assert!(ent
        .ecole_convention_poser_for_actor(
            etab,
            "direction",
            ConventionCommuneSaisie {
                site_id: Uuid::new_v4(),
                ..conv(false, false, true)
            }
        )
        .await
        .is_err());
    assert!(ent
        .ecole_convention_lire(etab, "direction", s)
        .await
        .unwrap()
        .is_none());

    // Convention minimale : quatre colonnes, aucune donnée de naissance ni de régime.
    ent.ecole_convention_poser_for_actor(etab, "direction", conv(false, false, true))
        .await
        .unwrap();
    let l = ent
        .ecole_liste_commune_exporter_for_actor(etab, "direction", user, s, jour)
        .await
        .unwrap();
    assert_eq!(l.nb_lignes, 1);
    assert_eq!(l.csv.lines().next().unwrap(), "nom;prenom;classe;niveaux");
    // Convention élargie : mêmes lignes, colonnes en plus.
    ent.ecole_convention_poser_for_actor(etab, "direction", conv(true, true, true))
        .await
        .unwrap();
    let l = ent
        .ecole_liste_commune_exporter_for_actor(etab, "direction", user, s, jour)
        .await
        .unwrap();
    assert_eq!(
        l.csv.lines().next().unwrap(),
        "nom;prenom;classe;niveaux;date_naissance;regime"
    );
    // Droit d'export et convention inactive.
    assert!(matches!(
        ent.ecole_liste_commune_exporter_for_actor(etab, "parent", user, s, jour)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.ecole_convention_poser_for_actor(etab, "direction", conv(true, true, false))
        .await
        .unwrap();
    assert!(matches!(
        ent.ecole_liste_commune_exporter_for_actor(etab, "direction", user, s, jour)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));

    // Journal : deux listes, sans identité, en ajout seul.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ecole_commune_liste l JOIN ent_ecole_commune_convention c ON c.id = l.convention_id WHERE c.site_id = $1").bind(s).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n, 2);
    assert!(sqlx::query("DELETE FROM ent_ecole_commune_liste")
        .execute(ent.pool_verif())
        .await
        .is_err());
}
