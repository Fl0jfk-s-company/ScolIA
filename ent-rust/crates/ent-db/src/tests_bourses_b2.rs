//! Socle 26, lot B2 : pièces justificatives. Tests d'attaque contre la base locale de test (feature `labo`).

use super::*;
use crate::bourses_b0::{CreerCampagne, OuvrirDossier};
use crate::bourses_b2::{DeposerPiece, JoindrePiece};
use crate::service::PgEnt;
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

async fn document_de(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve_document (id, etablissement_id, eleve_id, tiroir, titre) VALUES ($1, $2, $3, 'administratif', 'Pièce de test')")
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn une_piece_se_joint_une_fois_au_dossier_de_son_eleve_et_se_retire_sans_s_effacer() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    let cmd = CreerCampagne {
        annee_scolaire: format!("{n}-{}", n + 1),
        libelle: "Pièces".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(30),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let d = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_lea_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let (mien, autre) = (
        document_de(&ent, etab, cast.eleve_lea_id).await,
        document_de(&ent, etab, cast.eleve_tom_id).await,
    );
    let joindre = |document_id, nature: &str| JoindrePiece {
        document_id,
        nature: nature.into(),
    };

    // Droit : ni la famille ni le professeur ne joignent.
    assert!(matches!(
        ent.bourses_piece_joindre_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            d.id,
            joindre(mien, "rib")
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Nature inconnue refusée ; document d'un autre élève non révélé.
    assert!(matches!(
        ent.bourses_piece_joindre_for_actor(etab, compta, "compta", d.id, joindre(mien, "selfie"))
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.bourses_piece_joindre_for_actor(etab, compta, "compta", d.id, joindre(autre, "rib"))
            .await,
        Err(EntDbError::Domain(_))
    ));
    // Un document de santé ne se joint pas à une bourse.
    let sante = document_de(&ent, etab, cast.eleve_lea_id).await;
    sqlx::query("UPDATE ent_eleve_document SET confidentialite = 'sante' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(sante).execute(ent.pool_verif()).await.unwrap();
    assert!(matches!(
        ent.bourses_piece_joindre_for_actor(etab, compta, "compta", d.id, joindre(sante, "autre"))
            .await,
        Err(EntDbError::Domain(_))
    ));
    let p = ent
        .bourses_piece_joindre_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            joindre(mien, "avis_imposition"),
        )
        .await
        .unwrap();
    assert_eq!(
        (p.nature_libelle.as_str(), p.retiree),
        ("Avis d'imposition", false)
    );
    assert!(matches!(
        ent.bourses_piece_joindre_for_actor(etab, compta, "compta", d.id, joindre(mien, "rib"))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Retrait daté ; une pièce retirée ne change plus ; jamais de suppression.
    let r = ent
        .bourses_piece_retirer_for_actor(etab, compta, "compta", p.id)
        .await
        .unwrap();
    assert!(r.retiree);
    assert!(matches!(
        ent.bourses_piece_retirer_for_actor(etab, compta, "compta", p.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(sqlx::query("DELETE FROM brs_piece WHERE id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert_eq!(
        ent.bourses_pieces_for_actor(etab, compta, "compta", d.id)
            .await
            .unwrap()
            .len(),
        1
    );

    // La comptabilité n'a pas `documents.deposer` : elle dépose et relit ses pièces par le dossier de bourse, et lui seul.
    let scan = |nature: &str| DeposerPiece {
        nature: nature.into(),
        mime_type: Some("application/pdf".into()),
        contenu_base64: base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b"%PDF-1.4\n%%EOF\n",
        ),
    };
    let p = ent
        .bourses_piece_deposer_for_actor(etab, compta, "compta", d.id, scan("rib"))
        .await
        .unwrap();
    let (doc, octets) = ent
        .bourses_piece_fichier_for_actor(etab, compta, "compta", p.id)
        .await
        .unwrap();
    assert_eq!(
        (doc.eleve_id, octets.starts_with(b"%PDF")),
        (cast.eleve_lea_id, true)
    );
    assert_eq!(
        doc.confidentialite,
        domain_eleve::DocConfidentialite::Restreint
    );
    assert!(ent
        .telecharger_document_bytes_for_actor(etab, compta, "compta", doc.id)
        .await
        .is_err());
    for (qui, role) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.prof.user_id, "prof"),
    ] {
        assert!(matches!(
            ent.bourses_piece_deposer_for_actor(etab, qui, role, d.id, scan("rib"))
                .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.bourses_piece_fichier_for_actor(etab, qui, role, p.id)
                .await,
            Err(EntDbError::Forbidden)
        ));
    }
    ent.bourses_piece_retirer_for_actor(etab, compta, "compta", p.id)
        .await
        .unwrap();
    assert!(ent
        .bourses_piece_fichier_for_actor(etab, compta, "compta", p.id)
        .await
        .is_err());
}
