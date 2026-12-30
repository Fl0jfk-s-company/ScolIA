//! Socle 42, lot V9a (migration 734) : déclaration Ariane d'un voyage à l'étranger (R-SV10).
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v0a::Cadre;
use crate::voyages::Commande;
use crate::voyages_ariane::{ArianeRetrait, ArianeSaisie};
use chrono::Duration;
use ent_auth::Role;

fn declaration(jours: i64) -> ArianeSaisie {
    ArianeSaisie {
        declaree_le: domain_eleve::horloge::jour_paris() - Duration::days(jours),
        reference: Some("ARIANE-0042".into()),
    }
}

/// À l'étranger, la liste confirmée ne rend pas la sortie « prête » sans déclaration Ariane ; déclarée, elle passe ; retirée, un
/// nouveau passage est refusé (la plus récente ligne fait foi).
#[tokio::test]
async fn sortie_a_l_etranger_exige_ariane_avant_prete() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let s = c.creer("Rome", "sans_nuitee").await;
    c.jusqu_a_ouverte(s.id).await;
    c.ent
        .voyage_participants_ajouter(&prof, s.id, vec![c.eleves[0], c.eleves[1]])
        .await
        .unwrap();
    // Pas d'étranger : Ariane n'a pas lieu d'être.
    assert!(c
        .ent
        .voyage_ariane_declarer(&dir, s.id, declaration(1))
        .await
        .is_err());
    assert!(!c.ent.voyage_ariane(&dir, s.id).await.unwrap().requise);
    sqlx::query("UPDATE ent_sortie SET destination = 'etranger', pays = 'Italie' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let e = c.ent.voyage_ariane(&dir, s.id).await.unwrap();
    assert!(e.requise && !e.declaree);
    // Sans déclaration : la confirmation de la liste ne passe pas.
    assert!(c
        .cmd(c.prof, Role::Prof, s.id, Commande::ConfirmerListe)
        .await
        .is_err());
    // Droits et dates : un tiers, une date future.
    assert!(c
        .ent
        .voyage_ariane_declarer(&c.a(c.prof2, Role::Prof), s.id, declaration(1))
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_ariane_declarer(&dir, s.id, declaration(-3))
        .await
        .is_err());
    // Déclarée : la liste se confirme et la sortie est prête.
    assert!(
        c.ent
            .voyage_ariane_declarer(&dir, s.id, declaration(1))
            .await
            .unwrap()
            .declaree
    );
    let prete = c
        .cmd(c.prof, Role::Prof, s.id, Commande::ConfirmerListe)
        .await
        .unwrap();
    assert_eq!(prete.etat, "prete");
    // Retrait : motif obligatoire, puis non déclarée ; l'historique garde tout.
    assert!(c
        .ent
        .voyage_ariane_retirer(&dir, s.id, ArianeRetrait { motif: " ".into() })
        .await
        .is_err());
    let e = c
        .ent
        .voyage_ariane_retirer(
            &dir,
            s.id,
            ArianeRetrait {
                motif: "Déclaration à refaire".into(),
            },
        )
        .await
        .unwrap();
    assert!(!e.declaree);
    assert_eq!(e.historique.len(), 2);
    assert!(
        c.ent
            .voyage_ariane_retirer(
                &dir,
                s.id,
                ArianeRetrait {
                    motif: "Encore".into()
                }
            )
            .await
            .is_err(),
        "rien à retirer"
    );
    let r = sqlx::query("DELETE FROM ent_sortie_ariane WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    assert!(c
        .ent
        .voyage_ariane(&c.a(c.parent, Role::Parent), s.id)
        .await
        .is_err());
}
