//! Gestes d'équipe sur une sortie : fichiers joints, export du suivi des signatures, message libre au
//! transporteur. Contre la base locale de test ; sans `ENT_DATABASE_URL` : ignorés en local.

use crate::tests_voyages_v0a::{actions_journal, est_introuvable, est_refus};
use crate::tests_voyages_v0c::cadre;
use crate::voyages_exigences_repo::CampagneSaisie;
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_prestataires_repo::MessageTransporteurSaisie;
use ent_auth::Role;

fn pdf() -> Vec<u8> {
    rendre("Programme", &[Bloc::Paragraphe("Jour 1".into())])
}

#[tokio::test]
async fn pieces_jointes_droits_type_controle_et_retrait() {
    let Some(c) = cadre().await else { return };
    let s = c.voyage_car("Voyage à Rome").await;
    let prof = c.a(c.prof, Role::Prof);

    // Contenu non reconnu (le type annoncé ne compte pas) et catégorie inconnue : refusés.
    let e = c.ent.voyage_piece_jointe_ajouter(&prof, s.id, "programme", "x.pdf", Some("application/pdf"), b"MZ....").await;
    assert!(est_refus(&e.unwrap_err()));
    let e = c.ent.voyage_piece_jointe_ajouter(&prof, s.id, "autre", "x.pdf", None, &pdf()).await;
    assert!(est_refus(&e.unwrap_err()));

    let v = c.ent.voyage_piece_jointe_ajouter(&prof, s.id, "programme", "prog.pdf", None, &pdf()).await.unwrap();
    assert_eq!(v.pieces.len(), 1);
    let pid = v.pieces[0].id;
    let (nom, octets) = c.ent.voyage_piece_jointe_lire(&prof, s.id, pid).await.unwrap();
    assert_eq!(nom, "prog.pdf");
    assert_eq!(octets, pdf());

    // Un encadrant (prof2) lit, mais n'ajoute ni ne retire.
    let encadrant = c.a(c.prof2, Role::Prof);
    assert!(c.ent.voyage_piece_jointe_lire(&encadrant, s.id, pid).await.is_ok());
    assert!(est_refus(&c.ent.voyage_piece_jointe_retirer(&encadrant, s.id, pid).await.unwrap_err()));
    assert!(c.ent.voyage_piece_jointe_ajouter(&encadrant, s.id, "liste", "l.pdf", None, &pdf()).await.is_err());

    // L'accueil, une famille et un autre établissement ne voient rien.
    let autre = cadre().await.unwrap();
    for a in [c.a(c.accueil, Role::Accueil), c.a(c.parent, Role::Parent), autre.a(autre.dir, Role::Direction)] {
        assert!(est_introuvable(&c.ent.voyage_piece_jointe_lire(&a, s.id, pid).await.unwrap_err()));
        assert!(c.ent.voyage_piece_jointe_ajouter(&a, s.id, "liste", "l.pdf", None, &pdf()).await.is_err());
        assert!(c.ent.voyage_piece_jointe_retirer(&a, s.id, pid).await.is_err());
    }

    let v = c.ent.voyage_piece_jointe_retirer(&prof, s.id, pid).await.unwrap();
    assert!(v.pieces.is_empty());
    assert!(est_introuvable(&c.ent.voyage_piece_jointe_lire(&prof, s.id, pid).await.unwrap_err()));
    let j = actions_journal(&c, s.id).await;
    assert!(j.iter().any(|a| a == "piece_ajoutee") && j.iter().any(|a| a == "piece_retiree"));
}

#[tokio::test]
async fn export_du_suivi_des_signatures_journalise_et_reserve() {
    let Some(c) = cadre().await else { return };
    let s = c.voyage_car("Sortie Lyon").await;
    let prof = c.a(c.prof, Role::Prof);
    c.ent.voyage_participants_ajouter(&prof, s.id, c.eleves.clone()).await.unwrap();
    let _ = c.ent.voyage_campagne_ouvrir(&prof, s.id, CampagneSaisie { avec_image: true, avec_soins: false }).await;
    let csv = c.ent.voyage_suivi_signatures_csv(&prof, s.id).await.unwrap();
    assert!(csv.starts_with('\u{feff}') && csv.lines().count() >= 1 + c.eleves.len());
    assert!(actions_journal(&c, s.id).await.iter().any(|a| a == "liste_exportee"));
    assert!(c.ent.voyage_suivi_signatures_csv(&c.a(c.accueil, Role::Accueil), s.id).await.is_err());
}

#[tokio::test]
async fn message_libre_au_transporteur_apercu_puis_confirmation() {
    let Some(c) = cadre().await else { return };
    let s = c.voyage_car("Voyage Nice").await;
    let prof = c.a(c.prof, Role::Prof);
    let sollicite = c.presta("Alpha").await;
    let etranger = c.presta("Beta").await;
    c.demander(s.id, &[sollicite.id]).await.unwrap();

    let saisie = |p, confirme| MessageTransporteurSaisie {
        prestataire_id: p,
        objet: "Horaires\r\nBcc: x@y.fr".into(),
        message: "Bonjour,\nle départ est avancé.".into(),
        confirme,
    };
    let a = c.ent.voyage_message_transporteur_apercu(&prof, s.id, saisie(sollicite.id, false)).await.unwrap();
    assert!(!a.objet.contains('\n') && !a.objet.contains('\r'), "aucune injection d'en-tête");
    assert!(a.corps.contains("le départ est avancé."));
    assert!(a.statut.is_none());

    // Sans confirmation, ou vers un prestataire non sollicité : rien ne part.
    assert!(c.ent.voyage_message_transporteur_envoyer(&prof, s.id, saisie(sollicite.id, false)).await.is_err());
    assert!(est_refus(&c.ent.voyage_message_transporteur_envoyer(&prof, s.id, saisie(etranger.id, true)).await.unwrap_err()));
    assert!(c.ent.voyage_message_transporteur_envoyer(&c.a(c.prof2, Role::Prof), s.id, saisie(sollicite.id, true)).await.is_err());

    let e = c.ent.voyage_message_transporteur_envoyer(&prof, s.id, saisie(sollicite.id, true)).await.unwrap();
    assert_eq!(e.statut.as_deref(), Some("envoye"));
    assert!(actions_journal(&c, s.id).await.iter().any(|a| a == "message_transporteur"));
}
