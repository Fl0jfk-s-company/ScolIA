//! Socle 14, « élève introuvable » et demandes de sortie vues par la famille, contre la base locale (feature `labo`) ; sans
//! `ENT_DATABASE_URL`, scénarios ignorés en local.

use crate::tests_agenda_ag0::labo;
use chrono::Utc;
use ent_types::recherche_eleve::*;

const ACC: &str = "accueil";

#[tokio::test]
async fn recherche_de_bout_en_bout() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let ouverture = RechercheOuvertureDto {
        eleve_id: eleve,
        origine: "portail".into(),
    };
    assert!(ent
        .ouvrir_recherche_a(
            etab,
            cast.parent_lea.user_id,
            "parent",
            &ouverture,
            Utc::now()
        )
        .await
        .is_err());
    let d = ent
        .ouvrir_recherche_a(etab, acc, ACC, &ouverture, Utc::now())
        .await
        .unwrap();
    assert!(!d.contacts.is_empty());
    assert!(d.controle.iter().all(|c| !c.faite));
    assert!(ent
        .ouvrir_recherche_a(etab, acc, ACC, &ouverture, Utc::now())
        .await
        .is_err());
    let id = d.recherche.id;
    let etape = EtapeSaisieDto {
        code: "alerte_simulee".into(),
        note: "direction".into(),
    };
    let d = ent
        .noter_etape_recherche_a(etab, acc, ACC, id, &etape, Utc::now())
        .await
        .unwrap();
    assert!(d
        .controle
        .iter()
        .any(|c| c.code == "alerte_simulee" && c.faite));
    let fin = ClotureRechercheDto {
        issue: "retrouve".into(),
        compte_rendu: "Au CDI.".into(),
    };
    let d = ent
        .clore_recherche_a(etab, acc, ACC, id, &fin, Utc::now())
        .await
        .unwrap();
    assert!(d.recherche.cloture_le.is_some());
    assert!(
        d.contacts.is_empty() && d.lieux.is_empty(),
        "close : plus de téléphones ni de lieux"
    );
    assert!(ent
        .clore_recherche_a(etab, acc, ACC, id, &fin, Utc::now())
        .await
        .is_err());
    assert!(ent
        .noter_etape_recherche_a(etab, acc, ACC, id, &etape, Utc::now())
        .await
        .is_err());
}

#[tokio::test]
async fn eleve_mineur_ne_demande_pas_sa_propre_sortie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let user = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
         VALUES ($1, $2, 'x', 'Lea', now(), now())",
    )
    .bind(user)
    .bind(format!("lea-{user}@labo.invalid"))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)
                 ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let refus = ent
        .demander_sortie_exceptionnelle_for_actor(
            "eleve",
            domain_eleve::DemanderSortieExceptionnelle {
                etablissement_id: etab,
                eleve_id: eleve,
                jour: domain_eleve::horloge::jour_paris() + chrono::Duration::days(1),
                creneau: domain_eleve::SortieCreneau::Matin,
                motif: "RDV".into(),
                actor_user_id: user,
            },
        )
        .await;
    assert!(matches!(refus, Err(crate::service::EntDbError::Forbidden)));
    // Le responsable et la vie scolaire, eux, le peuvent toujours.
    for (role, acteur) in [
        ("parent", cast.parent_lea.user_id),
        ("direction", cast.direction.user_id),
    ] {
        ent.demander_sortie_exceptionnelle_for_actor(
            role,
            domain_eleve::DemanderSortieExceptionnelle {
                etablissement_id: etab,
                eleve_id: eleve,
                jour: domain_eleve::horloge::jour_paris() + chrono::Duration::days(1),
                creneau: domain_eleve::SortieCreneau::Matin,
                motif: "RDV".into(),
                actor_user_id: acteur,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{role} : {e:?}"));
    }
}
