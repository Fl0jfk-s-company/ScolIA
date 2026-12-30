//! Socle 42, voyages : fiche d'appel de l'encadrant (VOY-203). Contre la base locale de test (feature `labo`).

use crate::tests_voyages_v0a::Cadre;
use crate::EntDbError;
use ent_auth::Role;
use uuid::Uuid;

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

/// La fiche ne va qu'au porteur et aux encadrants ; elle ne liste que les attendus, avec leurs contacts validés (trois au plus),
/// sans donnée de santé ; elle n'est servie que pour une sortie prête ou en cours.
#[tokio::test]
async fn fiche_d_appel_droits_attendus_et_contacts() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let s = c.creer("Sortie fiche", "sans_nuitee").await;
    let prof = c.a(c.prof, Role::Prof);
    c.ent
        .voyage_participants_ajouter(&prof, s.id, vec![c.eleves[0], c.eleves[1]])
        .await
        .unwrap();
    let liste = c.ent.voyage_participants(&prof, s.id).await.unwrap();
    let p0 = liste.iter().find(|p| p.eleve_id == c.eleves[0]).unwrap().id;
    let p1 = liste.iter().find(|p| p.eleve_id == c.eleves[1]).unwrap().id;

    // Pas prête : rien à emporter.
    assert!(c.ent.voyage_appel_fiche(&prof, s.id).await.is_err());

    // Prête : un participant « prêt », un « inscrit », un contact d'urgence validé pour le premier.
    sqlx::query("UPDATE ent_sortie SET etat = 'prete' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'pret' WHERE id = $1")
        .bind(p0)
        .execute(c.ent.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'inscrit' WHERE id = $1")
        .bind(p1)
        .execute(c.ent.pool())
        .await
        .unwrap();
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, telephone) VALUES ($1, $2, 'Alpha', 'Mère', '0600000000')")
        .bind(personne).bind(c.etab).execute(c.ent.pool()).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_contact_urgence (id, etablissement_id, eleve_id, personne_id, relation, peut_recuperer, statut) VALUES ($1, $2, $3, $4, 'mère', true, 'valide')")
        .bind(Uuid::new_v4()).bind(c.etab).bind(c.eleves[0]).bind(personne).execute(c.ent.pool()).await.unwrap();

    let f = c.ent.voyage_appel_fiche(&prof, s.id).await.unwrap();
    assert_eq!(f.participants.len(), 2);
    let a = f
        .participants
        .iter()
        .find(|p| p.participant_id == p0)
        .unwrap();
    assert_eq!(a.contacts.len(), 1);
    assert_eq!(a.contacts[0].telephone.as_deref(), Some("+33600000000"));
    assert!(f
        .participants
        .iter()
        .find(|p| p.participant_id == p1)
        .unwrap()
        .contacts
        .is_empty());

    // Un desisté n'est plus attendu.
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'desiste' WHERE id = $1")
        .bind(p1)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .voyage_appel_fiche(&prof, s.id)
            .await
            .unwrap()
            .participants
            .len(),
        1
    );

    // Ni un autre professeur, ni la direction, ni un parent : « introuvable » (pas d'oracle d'existence).
    for (u, r) in [
        (c.prof2, Role::Prof),
        (c.dir, Role::Direction),
        (c.parent, Role::Parent),
    ] {
        assert!(
            introuvable(c.ent.voyage_appel_fiche(&c.a(u, r), s.id).await),
            "{r:?}"
        );
    }

    // Une sortie rentrée n'a plus de fiche.
    sqlx::query("UPDATE ent_sortie SET etat = 'ouverte' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert!(c.ent.voyage_appel_fiche(&prof, s.id).await.is_err());
}
