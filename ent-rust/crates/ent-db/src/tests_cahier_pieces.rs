//! L31 ET8 : pièces jointes d'un travail du cahier, contre la base locale de test (feature `labo`).

use super::*;
use chrono::Duration;
use ent_types::cahier_c2::*;

async fn cours_a(fx: &Fx) -> Uuid {
    sqlx::query_scalar("SELECT cours_id FROM ent_service_enseignement WHERE id = $1")
        .bind(fx.service_a)
        .fetch_one(fx.ent.pool())
        .await
        .unwrap()
}

async fn travail(fx: &Fx, eleves: Vec<Uuid>, publication: &str) -> Uuid {
    let jour = fx.ent.jour_etab(fx.cast.etablissement_id).await.unwrap();
    let jour: NaiveDate = sqlx::query_scalar(
        "SELECT d::date FROM generate_series($2::date, $2::date + 60, interval '1 day') AS d
          WHERE NOT ent_cdt_jour_ferme($1, d::date) ORDER BY 1 LIMIT 1",
    )
    .bind(fx.cast.etablissement_id)
    .bind(jour + Duration::days(5))
    .fetch_one(fx.ent.pool())
    .await
    .unwrap();
    let body = TravailC2Body {
        cours_ids: vec![cours_a(fx).await],
        seance_donnee_id: None,
        echeance_seance_id: None,
        echeance_prochaine_seance: false,
        echeance_jour: Some(jour),
        echeance_heure: NaiveTime::from_hms_opt(18, 0, 0),
        nature: "exercices".into(),
        titre: format!("Fiche {}", &Uuid::new_v4().to_string()[..8]),
        consigne: "Lisez la fiche jointe.".into(),
        duree_estimee_min: Some(20),
        rendu: "aucun".into(),
        retard_accepte: true,
        formats: vec![],
        eleve_ids: eleves,
        ia_autorisee: "non".into(),
        publication: publication.into(),
        publie_a: None,
        publie_jour: None,
        publie_heure: None,
    };
    let id = fx
        .ent
        .cdt_travaux_creer(&fx.prof(), body)
        .await
        .unwrap()
        .travaux[0]
        .id;
    // La plage calme peut différer la visibilité : le test ne dépend pas de l'heure.
    sqlx::query("UPDATE ent_cdt_travail SET visible_a = now() - interval '1 minute' WHERE id = $1 AND visible_a > now() - interval '1 minute'")
        .bind(id)
        .execute(fx.ent.pool())
        .await
        .unwrap();
    id
}

fn fiche() -> FichierDepot {
    FichierDepot {
        nom: "fiche.pdf".into(),
        mime_type: "application/pdf".into(),
        contenu: b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec(),
    }
}

#[tokio::test]
async fn piece_deposee_par_le_professeur_et_ouverte_par_le_public_seulement() {
    let Some(fx) = fixture().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let id = travail(&fx, vec![fx.x.id], "maintenant").await;
    let prof = fx.prof();
    let dto = fx
        .ent
        .cdt_travail_piece_ajouter(&prof, id, fiche())
        .await
        .unwrap();
    assert_eq!(dto.pieces.len(), 1);
    assert_eq!(dto.pieces[0].nom, "fiche.pdf");
    let piece = dto.pieces[0].id;

    for a in [&prof, &fx.eleve(&fx.x), &fx.parent(&fx.x)] {
        fx.ent.cahier_lien_piece(a, piece).await.unwrap();
    }
    // Public restreint : un camarade de classe hors liste et une autre classe n'ouvrent rien.
    for a in [&fx.eleve(&fx.w), &fx.eleve(&fx.y)] {
        assert!(fx.ent.cahier_lien_piece(a, piece).await.is_err());
    }
    for a in [&fx.prof2(), &fx.eleve(&fx.x)] {
        assert!(matches!(
            fx.ent.cdt_travail_piece_ajouter(a, id, fiche()).await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            fx.ent.cdt_travail_piece_retirer(a, id, piece).await,
            Err(EntDbError::Forbidden)
        ));
    }

    let apres = fx
        .ent
        .cdt_travail_piece_retirer(&prof, id, piece)
        .await
        .unwrap();
    assert!(apres.pieces.is_empty());
    assert!(fx
        .ent
        .cahier_lien_piece(&fx.eleve(&fx.x), piece)
        .await
        .is_err());
}

#[tokio::test]
async fn brouillon_ferme_aux_familles_et_plafond_de_dix_pieces() {
    let Some(fx) = fixture().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let prof = fx.prof();
    let brouillon = travail(&fx, vec![], "brouillon").await;
    let dto = fx
        .ent
        .cdt_travail_piece_ajouter(&prof, brouillon, fiche())
        .await
        .unwrap();
    assert!(fx
        .ent
        .cahier_lien_piece(&fx.eleve(&fx.x), dto.pieces[0].id)
        .await
        .is_err());
    for _ in 1..10 {
        fx.ent
            .cdt_travail_piece_ajouter(&prof, brouillon, fiche())
            .await
            .unwrap();
    }
    assert!(fx
        .ent
        .cdt_travail_piece_ajouter(&prof, brouillon, fiche())
        .await
        .is_err());

    // Travail publié à toute la classe : la pièce se voit aussi dans l'agenda de l'élève.
    let publie = travail(&fx, vec![], "maintenant").await;
    let dto = fx
        .ent
        .cdt_travail_piece_ajouter(&prof, publie, fiche())
        .await
        .unwrap();
    let vu = fx
        .ent
        .cahier_travail(&fx.eleve(&fx.x), publie)
        .await
        .unwrap();
    assert_eq!(
        vu.travail.pieces.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![dto.pieces[0].id]
    );
}
