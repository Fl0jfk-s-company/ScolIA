//! Socle 42, lot V6a (migration 742) : appels d'étape saisis hors ligne puis synchronisés.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v2a::{suivi, Suivi};
use crate::voyages_appel::AppelDepartSaisie;
use crate::voyages_appel_etape::AppelEtapeSaisie;
use chrono::{Duration, Utc};
use ent_auth::Role;
use uuid::Uuid;

async fn en_cours(x: &Suivi) {
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'pret' WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'inscrit'")
        .bind(x.c.etab).bind(x.s.id).execute(x.c.ent.pool_verif()).await.unwrap();
    sqlx::query("UPDATE ent_sortie SET etat = 'prete', debut = now() - interval '6 hours', fin = now() + interval '6 hours'
                  WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab).bind(x.s.id).execute(x.c.ent.pool_verif()).await.unwrap();
    let prof = x.c.a(x.c.prof, Role::Prof);
    x.c.ent
        .voyage_appel_depart(
            &prof,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![x.p0, x.p1],
                trousses_absentes_confirmees: false,
            },
        )
        .await
        .unwrap();
}

async fn etape(x: &Suivi, ordre: i16) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_sortie_etape (id, etablissement_id, sortie_id, ordre, type, debut, appel_requis)
                 VALUES ($1, $2, $3, $4, 'visite', now() - interval '1 hour', true)")
        .bind(id).bind(x.c.etab).bind(x.s.id).bind(ordre).execute(x.c.ent.pool_verif()).await.unwrap();
    id
}

fn saisie(etape_id: Uuid, fait_le: chrono::DateTime<Utc>, presents: Vec<Uuid>) -> AppelEtapeSaisie {
    AppelEtapeSaisie {
        cle_client: Uuid::new_v4(),
        etape_id,
        fait_le,
        presents,
    }
}

#[tokio::test]
async fn appels_d_etape_hors_ligne_synchronises_sans_doublon() {
    let Some(x) = suivi().await else { return };
    let prof = x.c.a(x.c.prof, Role::Prof);
    let parent = x.c.a(x.c.parent, Role::Parent);
    let e1 = etape(&x, 1).await;
    let e2 = etape(&x, 2).await;
    // Pas avant le départ.
    assert!(x
        .c
        .ent
        .voyage_appels_etape_synchroniser(&prof, x.s.id, vec![saisie(e1, Utc::now(), vec![x.p0])])
        .await
        .is_err());
    en_cours(&x).await;
    // Qui : l'encadrant ; ni un parent, ni un lot vide ou trop gros.
    let a1 = saisie(e1, Utc::now() - Duration::hours(1), vec![x.p0]);
    assert!(x
        .c
        .ent
        .voyage_appels_etape_synchroniser(&parent, x.s.id, vec![a1.clone()])
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_appels_etape_synchroniser(&prof, x.s.id, vec![])
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_appels_etape_synchroniser(&prof, x.s.id, (0..51).map(|_| a1.clone()).collect())
        .await
        .is_err());

    // Un lot : un bon appel (p1 absent), un appel à une étape inconnue, un participant étranger, un geste dans le futur.
    let bon = saisie(e1, Utc::now() - Duration::minutes(2), vec![x.p0, x.p0]);
    let lot = vec![
        bon.clone(),
        saisie(Uuid::new_v4(), Utc::now(), vec![x.p0]),
        saisie(e2, Utc::now(), vec![Uuid::new_v4()]),
        saisie(e2, Utc::now() + Duration::hours(2), vec![x.p0]),
    ];
    let r =
        x.c.ent
            .voyage_appels_etape_synchroniser(&prof, x.s.id, lot)
            .await
            .unwrap();
    assert!(r[0].accepte && !r[0].deja && !r[0].differe);
    assert_eq!((r[0].attendus, r[0].presents, r[0].absents), (2, 1, 1));
    assert_eq!(r[0].absents_ids, vec![x.p1]);
    assert_eq!(r[1].erreur, Some("etape_inconnue"));
    assert_eq!(r[2].erreur, Some("participant_inconnu"));
    assert_eq!(r[3].erreur, Some("heure_future"));

    // Renvoi après une coupure : même clé, aucun doublon, même résultat.
    let r2 =
        x.c.ent
            .voyage_appels_etape_synchroniser(&prof, x.s.id, vec![bon.clone()])
            .await
            .unwrap();
    assert!(r2[0].accepte && r2[0].deja);
    assert_eq!(r2[0].absents_ids, vec![x.p1]);
    // Un appel saisi il y a trois heures puis synchronisé : « différé », heure de l'appareil conservée.
    let tard = saisie(e2, Utc::now() - Duration::hours(3), vec![x.p0, x.p1]);
    let r3 =
        x.c.ent
            .voyage_appels_etape_synchroniser(&prof, x.s.id, vec![tard.clone()])
            .await
            .unwrap();
    assert!(r3[0].accepte && r3[0].differe && r3[0].absents == 0);

    let liste =
        x.c.ent
            .voyage_appels_etape_lister(&prof, x.s.id)
            .await
            .unwrap();
    assert_eq!(liste.len(), 2, "deux appels enregistrés, pas de doublon");
    assert!(liste[0].fait_appareil_le < liste[1].fait_appareil_le);
    assert!(liste.iter().any(|v| v.differe && v.etape_id == e2));
    assert!(x
        .c
        .ent
        .voyage_appels_etape_lister(&parent, x.s.id)
        .await
        .is_err());

    // Base : ajout seul, somme exacte.
    let pool = x.c.ent.pool_verif();
    assert!(
        sqlx::query("DELETE FROM ent_sortie_appel_etape WHERE sortie_id = $1")
            .bind(x.s.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_sortie_appel_etape SET presents = 0 WHERE sortie_id = $1")
            .bind(x.s.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_sortie_appel_etape_ligne WHERE etablissement_id = $1")
            .bind(x.c.etab)
            .execute(pool)
            .await
            .is_err()
    );
}
