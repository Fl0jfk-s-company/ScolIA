//! Socle 44, lot M5 : tableau de bord et matériel à récupérer au départ d'un élève.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::materiel_m1::{BienSaisie, InterventionSaisie, PretSaisie};
use crate::tests_voyages_v0d::cadre;
use chrono::Duration;
use ent_auth::Role;

fn bien(etiquette: &str, categorie: &str, acquis: Option<chrono::NaiveDate>) -> BienSaisie {
    BienSaisie {
        etiquette: etiquette.into(),
        categorie: categorie.into(),
        libelle: "Bien de test".into(),
        numero_serie: None,
        acquis_le: acquis,
        lieu_libelle: None,
    }
}

#[tokio::test]
async fn tableau_de_bord_et_restitution_au_depart() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let parent = c.a(c.parent, Role::Parent);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();

    let ancien = c
        .ent
        .materiel_bien_creer(
            &dir,
            bien(
                "INF-1",
                "informatique",
                Some(jour - Duration::days(365 * 9)),
            ),
        )
        .await
        .unwrap();
    let recent = c
        .ent
        .materiel_bien_creer(
            &dir,
            bien("INF-2", "informatique", Some(jour - Duration::days(365))),
        )
        .await
        .unwrap();
    let manuel = c
        .ent
        .materiel_bien_creer(&dir, bien("LIV-1", "manuel", None))
        .await
        .unwrap();

    // Prêts : un manuel à un élève, un ordinateur à un agent en retard impossible à saisir (date passée refusée) : on
    // vérifie donc les compteurs de retard à zéro et le prêt élève.
    let pret = |bien_id, eleve| PretSaisie {
        bien_id,
        eleve_id: eleve,
        user_id: if eleve.is_some() { None } else { Some(c.prof) },
        classe_id: None,
        responsable_user_id: None,
        retour_prevu: jour + Duration::days(30),
        etat_depart: None,
    };
    let p = c
        .ent
        .materiel_preter(&dir, pret(manuel.id, Some(c.eleves[0])))
        .await
        .unwrap();
    c.ent
        .materiel_preter(&dir, pret(recent.id, None))
        .await
        .unwrap();
    c.ent
        .materiel_intervention_ouvrir(
            &prof,
            InterventionSaisie {
                bien_id: Some(ancien.id),
                lieu_libelle: None,
                nature: "panne".into(),
                urgence: Some("haute".into()),
                description: "Ne s'allume plus".into(),
            },
        )
        .await
        .unwrap();

    // Droits : la direction seule voit le tableau.
    assert!(c.ent.materiel_tableau(&prof).await.is_err());
    assert!(c.ent.materiel_restitutions(&parent).await.is_err());
    let t = c.ent.materiel_tableau(&dir).await.unwrap();
    let inf = t
        .parc
        .iter()
        .find(|x| x.categorie == "informatique")
        .unwrap();
    assert_eq!(
        (inf.total, inf.en_service, inf.prets_ouverts, inf.anciens),
        (2, 2, 1, 1)
    );
    assert_eq!(t.parc[0].categorie, "informatique");
    assert_eq!(t.parc.len(), 2);
    assert_eq!(
        (
            t.prets_en_retard,
            t.interventions_ouvertes,
            t.interventions_urgentes,
            t.restitutions_a_faire
        ),
        (0, 1, 1, 0)
    );

    // Départ de l'élève : le manuel apparaît à récupérer, rien n'est bloqué ni notifié.
    assert!(c.ent.materiel_restitutions(&dir).await.unwrap().is_empty());
    sqlx::query("UPDATE ent_eleve SET statut = 'sorti' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(c.eleves[0])
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let a_rendre = c.ent.materiel_restitutions(&dir).await.unwrap();
    assert_eq!(a_rendre.len(), 1);
    assert_eq!(a_rendre[0].id, p.id);
    assert_eq!(
        c.ent
            .materiel_tableau(&dir)
            .await
            .unwrap()
            .restitutions_a_faire,
        1
    );
    // Le retour par le geste habituel solde la restitution.
    c.ent
        .materiel_retour(
            &dir,
            p.id,
            crate::materiel_m1::RetourSaisie { etat_retour: None },
        )
        .await
        .unwrap();
    assert!(c.ent.materiel_restitutions(&dir).await.unwrap().is_empty());
}
