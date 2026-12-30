//! Socle 17, lots AN8 et AN12 : représentants, partenaires, écran du hall, contre la base locale (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use ent_types::publications_an8::{
    EcranBody, MandatBody, MarqueEcranBody, PartenaireBody, RedactionRepresentantBody,
};
use uuid::Uuid;

#[tokio::test]
async fn partenaire_ne_part_pas_sans_validation_et_commercial_refuse() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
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
    assert!(ent
        .pub_partenaire_creer_for_actor(etab, dir, "direction", b.clone())
        .await
        .is_err());
    b.offre_commerciale = false;
    let v = ent
        .pub_partenaire_creer_for_actor(etab, dir, "direction", b)
        .await
        .unwrap();
    assert_eq!(v.nature, "partenaire");
    assert_eq!(v.chapeau.as_deref(), Some("Information de Mairie"));
    // Les routes du personnel l'exigent aussi, avec un message clair.
    let ap = ent
        .pub_apercu_for_actor(etab, dir, "direction", v.id)
        .await
        .unwrap();
    let conf = crate::publications::ConfirmationPublication {
        empreinte: ap.empreinte,
        nb_destinataires: ap.nb_destinataires,
    };
    let refus = ent
        .pub_publier_for_actor(etab, dir, "direction", v.id, conf)
        .await;
    assert!(matches!(refus, Err(EntDbError::ConflitDossier(m)) if m.contains("partenaire")));
    let direct = sqlx::query("UPDATE ent_pub_publication SET statut = 'publiee' WHERE id = $1")
        .bind(v.id)
        .execute(ent.pool())
        .await;
    assert!(
        direct.is_err(),
        "la base refuse une publication de partenaire non validée"
    );
}

#[tokio::test]
async fn sans_mandat_personne_n_ecrit_et_l_ecran_revoque_ne_lit_plus() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    let refus = ent
        .pub_rep_creer_for_actor(
            etab,
            parent,
            RedactionRepresentantBody {
                mandat_id: Uuid::new_v4(),
                titre: "t".into(),
                corps: "c".into(),
            },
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
    assert!(ent
        .pub_mandat_creer_for_actor(etab, parent, "parent", auto.clone())
        .await
        .is_err());
    ent.pub_mandat_creer_for_actor(etab, dir, "direction", auto)
        .await
        .unwrap();
    assert!(!ent
        .pub_mandats_miens_for_actor(etab, parent)
        .await
        .unwrap()
        .is_empty());

    let ecran = EcranBody {
        libelle: "Hall".into(),
        emplacement: "Entrée".into(),
        heure_debut: "00:00".into(),
        heure_fin: "23:59".into(),
    };
    assert!(ent
        .pub_ecran_declarer_for_actor(etab, parent, "parent", ecran.clone())
        .await
        .is_err());
    let cree = ent
        .pub_ecran_declarer_for_actor(etab, dir, "direction", ecran)
        .await
        .unwrap();
    assert!(ent.pub_ecran_flux(&cree.jeton).await.is_ok());
    assert!(ent.pub_ecran_flux("x").await.is_err());
    let sans_confirmation = MarqueEcranBody {
        afficher: true,
        sans_nom_confirme: false,
    };
    assert!(ent
        .pub_ecran_marquer_for_actor(etab, dir, "direction", Uuid::new_v4(), sans_confirmation)
        .await
        .is_err());
    ent.pub_ecran_revoquer_for_actor(etab, dir, "direction", cree.ecran.id)
        .await
        .unwrap();
    assert!(ent.pub_ecran_flux(&cree.jeton).await.is_err());
}

#[tokio::test]
async fn association_publie_se_suspend_et_ne_passe_pas_par_les_routes_du_personnel() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    let orga = format!("Amicale {}", Uuid::new_v4().simple());
    let mandat = MandatBody {
        email: cast.parent_lea.email.clone(),
        type_mandat: "bureau_association".into(),
        classe_id: None,
        organisation: orga.clone(),
    };
    ent.pub_mandat_creer_for_actor(etab, dir, "direction", mandat.clone())
        .await
        .unwrap();
    assert!(
        ent.pub_mandat_creer_for_actor(etab, dir, "direction", mandat)
            .await
            .is_err(),
        "mandat en double"
    );
    let mandats = ent.pub_mandats_miens_for_actor(etab, parent).await.unwrap();
    let mandat_id = mandats.iter().find(|m| m.organisation == orga).unwrap().id;
    let id = ent
        .pub_rep_creer_for_actor(
            etab,
            parent,
            RedactionRepresentantBody {
                mandat_id,
                titre: "Bourse aux livres".into(),
                corps: "Samedi.".into(),
            },
        )
        .await
        .unwrap();
    // Redemander l'aperçu du même texte ne crée pas un second brouillon.
    let encore = RedactionRepresentantBody {
        mandat_id,
        titre: "Bourse aux livres".into(),
        corps: "Samedi.".into(),
    };
    assert_eq!(
        ent.pub_rep_creer_for_actor(etab, parent, encore)
            .await
            .unwrap(),
        id
    );
    // Ni soumission ni modification par le circuit du personnel, même pour un auteur qui serait aussi agent.
    let r = ent
        .pub_soumettre_for_actor(etab, parent, "direction", id)
        .await;
    assert!(r.is_err());
    let ap = ent
        .pub_rep_apercu_for_actor(etab, parent, id)
        .await
        .unwrap();
    let conf = crate::publications::ConfirmationPublication {
        empreinte: ap.empreinte,
        nb_destinataires: ap.nb_destinataires,
    };
    ent.pub_rep_publier_for_actor(etab, parent, id, conf)
        .await
        .unwrap();
    assert!(ent
        .pub_retirer_for_actor(etab, dir, "direction", id, "non")
        .await
        .is_err());
    assert!(ent
        .pub_courriers_for_actor(etab, dir, "direction", id)
        .await
        .is_err());
    let s = ent_types::publications_an8::SuspensionBody {
        limite: "commercial".into(),
        motif: "Vente".into(),
    };
    ent.pub_suspendre_for_actor(etab, dir, "direction", id, s)
        .await
        .unwrap();
    let etat = |l: Vec<ent_types::publications_an8::PublicationRepresentantDto>| {
        l.into_iter().find(|p| p.id == id).unwrap().suspendue
    };
    assert!(etat(
        ent.pub_rep_liste_for_actor(etab, parent, "parent", false)
            .await
            .unwrap()
    ));
    // Autorité saisie et muette sept jours : la diffusion reprend.
    ent.pub_suspension_suite_for_actor(etab, dir, "direction", id, "autorite")
        .await
        .unwrap();
    sqlx::query("UPDATE ent_pub_suspension SET autorite_saisie_le = autorite_saisie_le - 7 WHERE publication_id = $1")
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(!etat(
        ent.pub_rep_liste_for_actor(etab, parent, "parent", false)
            .await
            .unwrap()
    ));
}
