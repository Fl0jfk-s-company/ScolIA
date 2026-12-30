//! Socle 17, lots AN2b et AN6 contre la base locale (feature `labo`).

use crate::publications::ConfirmationPublication;
use crate::publications_an2b::{texte_avis_retrait, ModifierEtRenvoyer};
use crate::publications_an6::AssemblerLettre;
use crate::tests_evaluations::labo;
use chrono::Duration;
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
use ent_auth::Role;
use uuid::Uuid;

fn tout() -> CritereAudience {
    CritereAudience {
        sens: SensCritere::Inclure,
        type_: TypeCritere::Etablissement,
        cible_id: None,
    }
}

fn cmd(titre: &str) -> CreerPublication {
    CreerPublication {
        etablissement_id: Uuid::nil(),
        auteur_user_id: Uuid::nil(),
        nature: "annonce".into(),
        rubrique_code: None,
        titre: titre.into(),
        chapeau: None,
        corps: "Texte de la publication.".into(),
        public_vise: "responsables".into(),
        importance: "normale".into(),
        justification_importance: None,
        criteres: vec![tout()],
    }
}

#[test]
fn avis_de_retrait_neutre_et_date() {
    let j = chrono::NaiveDate::from_ymd_opt(2027, 3, 12).unwrap();
    assert_eq!(
        texte_avis_retrait(j),
        "Une information du 12 mars a été retirée."
    );
}

#[tokio::test]
async fn le_valideur_modifie_et_l_auteur_accepte() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (adm, ra) = (cast.admin.user_id, Role::Admin.as_str());
    let v = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Portes ouvertes"))
        .await
        .unwrap();
    ent.pub_soumettre_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    let m = ModifierEtRenvoyer {
        titre: "Portes ouvertes".into(),
        chapeau: None,
        corps: "Samedi de 9 h à 12 h.".into(),
        commentaire: "Horaire précisé".into(),
    };
    let r = ent
        .pub_modifier_et_renvoyer_for_actor(etab, adm, ra, v.id, m)
        .await
        .unwrap();
    assert_eq!((r.statut.as_str(), r.version), ("renvoyee", 2));
    assert!(ent
        .pub_accords_attendus_for_actor(etab, dir)
        .await
        .unwrap()
        .iter()
        .any(|p| p.id == v.id));
    assert!(
        ent.pub_accepter_modification_for_actor(etab, adm, v.id, 2)
            .await
            .is_err(),
        "l'auteur seul accepte"
    );
    assert!(
        ent.pub_accepter_modification_for_actor(etab, dir, v.id, 1)
            .await
            .is_err(),
        "version vue exigée"
    );
    let ok = ent
        .pub_accepter_modification_for_actor(etab, dir, v.id, 2)
        .await
        .unwrap();
    assert_eq!(ok.statut, "validee");
    assert!(ok.validee);
}

#[tokio::test]
async fn lettre_assemblee_en_brouillon() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (adm, ra) = (cast.admin.user_id, Role::Admin.as_str());
    let v = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Kermesse de printemps"))
        .await
        .unwrap();
    ent.pub_soumettre_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    let ap = ent.pub_apercu_for_actor(etab, adm, ra, v.id).await.unwrap();
    let cf = ConfirmationPublication {
        empreinte: ap.empreinte,
        nb_destinataires: ap.nb_destinataires,
    };
    ent.pub_valider_for_actor(etab, adm, ra, v.id, cf.clone())
        .await
        .unwrap();
    ent.pub_publier_for_actor(etab, dir, rd, v.id, cf)
        .await
        .unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let l = ent
        .pub_lettre_assembler_for_actor(
            etab,
            dir,
            rd,
            AssemblerLettre {
                titre: "Lettre du mois".into(),
                editorial: Some("Bonjour à tous.".into()),
                du: jour - Duration::days(2),
                au: jour + Duration::days(2),
                publications: vec![v.id],
                public_vise: "responsables".into(),
                criteres: vec![tout()],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (l.nature.as_str(), l.statut.as_str()),
        ("lettre", "brouillon")
    );
    assert!(l.corps.starts_with("Bonjour à tous.") && l.corps.contains("Kermesse de printemps"));
}

#[tokio::test]
async fn preference_du_resume_et_reglage_des_delegations() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lily = cast.parent_lea.user_id;
    ent.pub_resume_preference_definir_for_actor(etab, lily, false)
        .await
        .unwrap();
    assert!(!ent
        .pub_resume_preference_for_actor(etab, lily)
        .await
        .unwrap());
    ent.pub_resume_preference_definir_for_actor(etab, lily, true)
        .await
        .unwrap();
    assert!(ent
        .pub_resume_preference_for_actor(etab, lily)
        .await
        .unwrap());
    // Un parent ne voit ni ne règle les délégations de validation.
    let r = ent
        .pub_delegations_for_actor(etab, lily, Role::Parent.as_str())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn image_ajoutee_apres_la_correction_du_valideur_annule_l_accord() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (adm, ra) = (cast.admin.user_id, Role::Admin.as_str());
    let v = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Fête du sport"))
        .await
        .unwrap();
    ent.pub_soumettre_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    let m = ModifierEtRenvoyer {
        titre: "Fête du sport".into(),
        chapeau: None,
        corps: "Rendez-vous au stade.".into(),
        commentaire: "Lieu précisé".into(),
    };
    ent.pub_modifier_et_renvoyer_for_actor(etab, adm, ra, v.id, m)
        .await
        .unwrap();
    let image = crate::publications_an5::AjoutImage {
        content_type: "image/png".into(),
        octets: crate::tests_publications_an5_an7::PNG.to_vec(),
        texte_alternatif: "Le stade vide".into(),
        aucune_personne: true,
        eleves: vec![],
    };
    ent.pub_image_ajouter_for_actor(etab, dir, rd, v.id, image)
        .await
        .unwrap();
    // Le valideur n'a pas vu l'image : l'auteur soumet de nouveau.
    assert!(ent
        .pub_accepter_modification_for_actor(etab, dir, v.id, 2)
        .await
        .is_err());
    assert_eq!(
        ent.pub_soumettre_for_actor(etab, dir, rd, v.id)
            .await
            .unwrap()
            .statut,
        "soumise"
    );
    assert_eq!(
        ent.pub_images_for_actor(etab, adm, ra, v.id)
            .await
            .unwrap()
            .len(),
        1
    );
}
