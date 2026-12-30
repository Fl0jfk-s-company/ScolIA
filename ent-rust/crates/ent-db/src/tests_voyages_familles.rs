//! Espace famille d'une sortie (migration 6939), contre la base locale de test. Sous-module de `tests_voyages_v1`.

use super::*;
use ent_types::voyages_familles::{InfoFamilleDto, PieceDemandeeSaisieDto, ReponseFamilleDto};

fn info(panier: bool, telephone: bool) -> InfoFamilleDto {
    InfoFamilleDto {
        programme: Some("Matin : musée. Après-midi : parc.".into()),
        valise: Some("Bonnes chaussures".into()),
        argent_prevoir: Some("10 euros".into()),
        demander_panier: panier,
        demander_telephone: telephone,
    }
}

#[tokio::test]
async fn familles_page_reponses_pieces_droits_et_cloisonnement() {
    let (Some(c), Some(autre)) = (cadre().await, cadre().await) else {
        return;
    };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    let parent = c.a(c.parent, Role::Parent);
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let p1 = c.participant(s.id, c.eleves[1]).await;

    // Rien n'est demandé : la famille ne peut ni choisir un panier ni donner un téléphone.
    assert!(c
        .ent
        .voyage_famille_repondre(
            &parent,
            s.id,
            p0,
            &ReponseFamilleDto {
                panier: Some("famille".into()),
                telephone: None
            }
        )
        .await
        .is_err());
    // Seul qui gère la sortie écrit la page.
    assert!(c
        .ent
        .voyage_info_famille_ecrire(&parent, s.id, &info(true, true))
        .await
        .is_err());
    assert!(autre
        .ent
        .voyage_info_famille_ecrire(&autre.prof_a(), s.id, &info(true, true))
        .await
        .is_err());
    c.ent
        .voyage_info_famille_ecrire(&prof, s.id, &info(true, true))
        .await
        .unwrap();
    let piece = c
        .ent
        .voyage_piece_demander(
            &prof,
            s.id,
            &PieceDemandeeSaisieDto {
                libelle: "Carte d'identité".into(),
                consigne: None,
                date_limite: None,
            },
        )
        .await
        .unwrap();

    let page = c.ent.voyage_famille_page(&parent, s.id).await.unwrap();
    assert_eq!(page.info.argent_prevoir.as_deref(), Some("10 euros"));
    assert_eq!(page.pieces.len(), 1);
    assert!(page
        .enfants
        .iter()
        .any(|e| e.participant_id == p0 && e.peut_repondre));

    // Réponses : enregistrées, puis visibles de l'organisateur.
    c.ent
        .voyage_famille_repondre(
            &parent,
            s.id,
            p0,
            &ReponseFamilleDto {
                panier: Some("etablissement".into()),
                telephone: None,
            },
        )
        .await
        .unwrap();
    c.ent
        .voyage_famille_repondre(
            &parent,
            s.id,
            p0,
            &ReponseFamilleDto {
                panier: None,
                telephone: Some("06 12 34 56 78".into()),
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .voyage_famille_repondre(
            &parent,
            s.id,
            p0,
            &ReponseFamilleDto {
                panier: None,
                telephone: Some("appelez-moi".into())
            }
        )
        .await
        .is_err());
    // Un parent ne répond pas pour l'enfant d'un autre.
    let (autre_parent, _) = c.titulaire_de(c.eleves[1]).await;
    let ap = c.a(autre_parent, Role::Parent);
    assert!(c
        .ent
        .voyage_famille_repondre(
            &ap,
            s.id,
            p0,
            &ReponseFamilleDto {
                panier: Some("famille".into()),
                telephone: None
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_famille_deposer(&ap, s.id, p0, piece, "x.pdf", &pdf("x"))
        .await
        .is_err());

    // Fichiers : contenu actif refusé, PDF accepté, remplacé, relu par son auteur et par l'organisateur seulement.
    assert!(c
        .ent
        .voyage_famille_deposer(
            &parent,
            s.id,
            p0,
            piece,
            "piege.pdf",
            b"<html><script>alert(1)</script></html>"
        )
        .await
        .is_err());
    c.ent
        .voyage_famille_deposer(&parent, s.id, p0, piece, "cni.pdf", &pdf("premier"))
        .await
        .unwrap();
    c.ent
        .voyage_famille_deposer(&parent, s.id, p0, piece, "cni2.pdf", &pdf("second"))
        .await
        .unwrap();
    let (nom, mime, _) = c
        .ent
        .voyage_famille_piece_contenu(&parent, s.id, p0, piece)
        .await
        .unwrap();
    assert_eq!(
        (nom.as_str(), mime.as_str()),
        ("cni2.pdf", "application/pdf")
    );
    assert!(c
        .ent
        .voyage_famille_piece_contenu(&ap, s.id, p0, piece)
        .await
        .is_err());
    let g = c.ent.voyage_familles_gestion(&prof, s.id).await.unwrap();
    let ligne = g.suivi.iter().find(|l| l.participant_id == p0).unwrap();
    assert_eq!(ligne.panier.as_deref(), Some("etablissement"));
    assert_eq!(ligne.telephones, vec!["06 12 34 56 78".to_string()]);
    assert!(!ligne.sans_compte);
    assert_eq!(ligne.depots.len(), 1);
    let depot = ligne.depots[0].id;
    assert!(c
        .ent
        .voyage_piece_depot_contenu(&prof, s.id, depot)
        .await
        .is_ok());
    assert!(c
        .ent
        .voyage_piece_depot_contenu(&parent, s.id, depot)
        .await
        .is_err());
    assert!(autre
        .ent
        .voyage_piece_depot_contenu(&autre.prof_a(), s.id, depot)
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_familles_gestion(&c.a(c.accueil, Role::Accueil), s.id)
        .await
        .is_err());
    assert!(autre
        .ent
        .voyage_famille_page(&autre.a(autre.parent, Role::Parent), s.id)
        .await
        .is_err());
    let _ = p1;

    // Demande retirée : plus de dépôt possible.
    c.ent
        .voyage_piece_retirer(&prof, s.id, piece)
        .await
        .unwrap();
    assert!(c
        .ent
        .voyage_famille_deposer(&parent, s.id, p0, piece, "cni.pdf", &pdf("trop tard"))
        .await
        .is_err());
}

/// V5 : la réunion d'information des parents, une fois planifiée, se lit sur la page de la famille (rien n'est envoyé) ;
/// déplacée, la page le dit.
#[tokio::test]
async fn la_reunion_des_parents_se_lit_sur_la_page_de_la_famille() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Londres").await;
    let prof = c.prof_a();
    let parent = c.a(c.parent, Role::Parent);
    c.participant(s.id, c.eleves[0]).await;
    assert!(c
        .ent
        .voyage_famille_page(&parent, s.id)
        .await
        .unwrap()
        .reunion
        .is_none());
    let un_jour_avant = s.debut - chrono::Duration::days(1);
    c.ent
        .voyage_reunion_planifier(
            &prof,
            s.id,
            crate::voyages_terrain::ReunionSaisie {
                planifiee_le: un_jour_avant,
                lieu: "Salle polyvalente".into(),
            },
        )
        .await
        .unwrap();
    let r = c
        .ent
        .voyage_famille_page(&parent, s.id)
        .await
        .unwrap()
        .reunion
        .expect("réunion visible");
    assert_eq!((r.lieu.as_str(), r.deplacee), ("Salle polyvalente", false));
    c.ent
        .voyage_reunion_planifier(
            &prof,
            s.id,
            crate::voyages_terrain::ReunionSaisie {
                planifiee_le: un_jour_avant,
                lieu: "Gymnase".into(),
            },
        )
        .await
        .unwrap();
    let r = c
        .ent
        .voyage_famille_page(&parent, s.id)
        .await
        .unwrap()
        .reunion
        .unwrap();
    assert_eq!((r.lieu.as_str(), r.deplacee), ("Gymnase", true));
}
