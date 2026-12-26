//! Socle 17, lots AN8 et AN12 : représentants, partenaires, écran du hall, contre la base locale (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use ent_types::publications_an8::{
    EcranBody, MandatBody, MarqueEcranBody, PartenaireBody, RedactionRepresentantBody,
};
use uuid::Uuid;

#[tokio::test]
async fn partenaire_ne_part_pas_sans_validation_et_commercial_refuse() {
    let Some((ent, cast)) = labo().await else { return };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let mut b = PartenaireBody {
        partenaire: "Mairie".into(),
        titre: "Travaux rue de l'école".into(),
        corps: "La rue sera fermée.".into(),
        offre_commerciale: true,
        avantage_collectif: false,
        avec_eleves: false,
    };
    assert!(ent.pub_partenaire_creer_for_actor(etab, dir, "direction", b.clone()).await.is_err());
    b.offre_commerciale = false;
    let v = ent.pub_partenaire_creer_for_actor(etab, dir, "direction", b).await.unwrap();
    assert_eq!(v.nature, "partenaire");
    assert_eq!(v.chapeau.as_deref(), Some("Information de Mairie"));
    let direct = sqlx::query("UPDATE ent_pub_publication SET statut = 'publiee' WHERE id = $1")
        .bind(v.id)
        .execute(ent.pool())
        .await;
    assert!(direct.is_err(), "la base refuse une publication de partenaire non validée");
}

#[tokio::test]
async fn sans_mandat_personne_n_ecrit_et_l_ecran_revoque_ne_lit_plus() {
    let Some((ent, cast)) = labo().await else { return };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    let refus = ent
        .pub_rep_creer_for_actor(
            etab,
            parent,
            RedactionRepresentantBody { mandat_id: Uuid::new_v4(), titre: "t".into(), corps: "c".into() },
        )
        .await;
    assert!(refus.is_err());
    // Un parent ne s'accorde pas un mandat.
    let auto = MandatBody {
        email: cast.parent_lea.email.clone(),
        type_mandat: "bureau_association".into(),
        classe_id: None,
        organisation: "Association".into(),
    };
    assert!(ent.pub_mandat_creer_for_actor(etab, parent, "parent", auto.clone()).await.is_err());
    ent.pub_mandat_creer_for_actor(etab, dir, "direction", auto).await.unwrap();
    assert!(!ent.pub_mandats_miens_for_actor(etab, parent).await.unwrap().is_empty());

    let ecran = EcranBody {
        libelle: "Hall".into(),
        emplacement: "Entrée".into(),
        heure_debut: "00:00".into(),
        heure_fin: "23:59".into(),
    };
    assert!(ent.pub_ecran_declarer_for_actor(etab, parent, "parent", ecran.clone()).await.is_err());
    let cree = ent.pub_ecran_declarer_for_actor(etab, dir, "direction", ecran).await.unwrap();
    assert!(ent.pub_ecran_flux(&cree.jeton).await.is_ok());
    assert!(ent.pub_ecran_flux("x").await.is_err());
    let sans_confirmation = MarqueEcranBody { afficher: true, sans_nom_confirme: false };
    assert!(ent
        .pub_ecran_marquer_for_actor(etab, dir, "direction", Uuid::new_v4(), sans_confirmation)
        .await
        .is_err());
    ent.pub_ecran_revoquer_for_actor(etab, dir, "direction", cree.ecran.id).await.unwrap();
    assert!(ent.pub_ecran_flux(&cree.jeton).await.is_err());
}
