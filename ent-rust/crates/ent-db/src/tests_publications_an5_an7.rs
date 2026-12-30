//! Socle 17, lots AN5 (images et droit à l'image) et AN7 (traductions relues, courriers), contre la base locale.

use crate::publications::ConfirmationPublication;
use crate::publications_an5::{AjoutImage, SignalementImage};
use crate::publications_an7::SaisieTraduction;
use crate::tests_accords_fo1::{saisie, vider_accords};
use crate::tests_evaluations::labo;
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
use ent_auth::Role;
use uuid::Uuid;

/// PNG 1×1 gris : assez pour la signature et le nettoyage des métadonnées.
pub(crate) const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 0x3a, 0x7e, 0x9b, 0x55, 0, 0, 0, 10, b'I', b'D', b'A', b'T',
    0x78, 0x9c, 0x63, 0x60, 0, 0, 0, 2, 0, 1, 0xe2, 0x21, 0xbc, 0x33, 0, 0, 0, 0, b'I', b'E', b'N',
    b'D', 0xae, 0x42, 0x60, 0x82,
];

fn image(content_type: &str, octets: &[u8], eleves: Vec<Uuid>) -> AjoutImage {
    AjoutImage {
        content_type: content_type.into(),
        octets: octets.to_vec(),
        texte_alternatif: "Des élèves au gymnase".into(),
        aucune_personne: eleves.is_empty(),
        eleves,
    }
}

#[tokio::test]
async fn image_servie_seulement_avec_accord_et_masquee_par_signalement_puis_traduction_relue() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lea, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let enfant = cast.eleve_lea_id;
    vider_accords(&ent, etab).await;
    ent.accords_activer_objet(etab, dir, rd, "droit_image")
        .await
        .unwrap();
    ent.accords_publier_version(etab, dir, rd, "droit_image", None)
        .await
        .unwrap();
    let (classe,): (Uuid,) = sqlx::query_as(
        "SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL LIMIT 1",
    )
    .bind(etab)
    .bind(enfant)
    .fetch_one(ent.pool())
    .await
    .unwrap();

    let p = ent
        .pub_creer_for_actor(
            etab,
            dir,
            rd,
            CreerPublication {
                etablissement_id: Uuid::nil(),
                auteur_user_id: Uuid::nil(),
                nature: "annonce".into(),
                rubrique_code: None,
                titre: "Tournoi".into(),
                chapeau: None,
                corps: "Le tournoi a eu lieu.".into(),
                public_vise: "responsables".into(),
                importance: "normale".into(),
                justification_importance: None,
                criteres: vec![CritereAudience {
                    sens: SensCritere::Inclure,
                    type_: TypeCritere::Classe,
                    cible_id: Some(classe),
                }],
            },
        )
        .await
        .unwrap();

    // SVG refusé, texte alternatif obligatoire.
    assert!(ent
        .pub_image_ajouter_for_actor(
            etab,
            dir,
            rd,
            p.id,
            image(
                "image/svg+xml",
                b"<svg xmlns='http://www.w3.org/2000/svg'/>",
                vec![]
            )
        )
        .await
        .is_err());
    let mut sans_alt = image("image/png", PNG, vec![]);
    sans_alt.texte_alternatif = " ".into();
    assert!(ent
        .pub_image_ajouter_for_actor(etab, dir, rd, p.id, sans_alt)
        .await
        .is_err());

    let i = ent
        .pub_image_ajouter_for_actor(etab, dir, rd, p.id, image("image/png", PNG, vec![enfant]))
        .await
        .unwrap();
    assert_eq!(i.etat, "accord_manquant");

    let ap = ent.pub_apercu_for_actor(etab, dir, rd, p.id).await.unwrap();
    let conf = ConfirmationPublication {
        empreinte: ap.empreinte,
        nb_destinataires: ap.nb_destinataires,
    };
    ent.pub_publier_for_actor(etab, dir, rd, p.id, conf)
        .await
        .unwrap();

    // Sans accord : ni listée ni servie à la famille.
    assert!(ent
        .pub_images_for_actor(etab, lea, rp, p.id)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .pub_image_octets_for_actor(etab, lea, rp, p.id, i.id)
        .await
        .is_err());

    ent.accords_decider(
        etab,
        lea,
        saisie("droit_image", enfant, &["fil_classe"], true),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.pub_images_for_actor(etab, lea, rp, p.id)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .pub_image_octets_for_actor(etab, lea, rp, p.id, i.id)
        .await
        .is_ok());

    // Retrait : masquée aussitôt.
    ent.accords_decider(
        etab,
        lea,
        saisie("droit_image", enfant, &["fil_classe"], false),
    )
    .await
    .unwrap();
    assert!(ent
        .pub_image_octets_for_actor(etab, lea, rp, p.id, i.id)
        .await
        .is_err());
    ent.accords_decider(
        etab,
        lea,
        saisie("droit_image", enfant, &["fil_classe"], true),
    )
    .await
    .unwrap();

    // Signalement d'un parent : masquage immédiat, puis la direction tranche.
    let s = SignalementImage {
        motif_code: "mon_enfant_y_est".into(),
        commentaire: None,
    };
    ent.pub_image_signaler_for_actor(etab, lea, rp, p.id, i.id, s)
        .await
        .unwrap();
    assert!(ent
        .pub_image_octets_for_actor(etab, lea, rp, p.id, i.id)
        .await
        .is_err());
    assert!(ent.pub_signalements_for_actor(etab, lea, rp).await.is_err());
    let ouvert = ent.pub_signalements_for_actor(etab, dir, rd).await.unwrap();
    let mien = ouvert.iter().find(|x| x.image_id == i.id).unwrap();
    ent.pub_signalement_traiter_for_actor(etab, dir, rd, mien.id, true)
        .await
        .unwrap();
    assert!(ent
        .pub_image_octets_for_actor(etab, lea, rp, p.id, i.id)
        .await
        .is_ok());

    // Traduction : invisible tant qu'elle n'est pas relue.
    let t = ent
        .pub_traduction_saisir_for_actor(
            etab,
            dir,
            rd,
            p.id,
            SaisieTraduction {
                langue: "en".into(),
                falc: false,
                titre: "Tournament".into(),
                chapeau: None,
                corps: "It took place.".into(),
            },
        )
        .await
        .unwrap();
    assert!(ent
        .pub_traductions_for_actor(etab, lea, rp, p.id)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .pub_traduction_relire_for_actor(etab, lea, rp, p.id, t)
        .await
        .is_err());
    ent.pub_traduction_relire_for_actor(etab, dir, rd, p.id, t)
        .await
        .unwrap();
    assert_eq!(
        ent.pub_traductions_for_actor(etab, lea, rp, p.id)
            .await
            .unwrap()
            .len(),
        1
    );

    // Courriers : réservés aux publieurs ; le PDF est produit.
    assert!(ent
        .pub_courriers_for_actor(etab, lea, rp, p.id)
        .await
        .is_err());
    let lot = ent
        .pub_courriers_for_actor(etab, dir, rd, p.id)
        .await
        .unwrap();
    assert!(lot.pdf.starts_with(b"%PDF"));
    vider_accords(&ent, etab).await;
}
