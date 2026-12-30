//! Socle 49 (paie), lot RH1b : pièces attendues, dossier du salarié, complétude, « mon dossier » (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | RHP-110 pièces attendues : droit fin, liste fermée, remplacement | `pieces_attendues_parametrage` |
//! | RHP-111 dépôt : document RH de CET agent, remplacement tracé, complétude et expiration | `depot_completude_et_remplacement` |
//! | §22.2 « mon dossier » : sans identifiant, jamais celui d'un autre | `mon_dossier_sans_identifiant` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

fn piece(n: &str, o: bool) -> PieceAttendueDto {
    PieceAttendueDto {
        nature_piece: n.into(),
        obligatoire: o,
    }
}

async fn param(ent: &PgEnt, c: &Cadre) {
    ent.rh_parametrer_pieces_a(
        c.etab,
        c.gest,
        SEC,
        &ParametrerPiecesBody {
            type_contrat: "cdi".into(),
            pieces: vec![
                piece("identite", true),
                piece("rib", true),
                piece("diplome", false),
            ],
        },
        t(7, 11),
    )
    .await
    .unwrap();
}

/// Document RH déposé, dont le sujet est l'agent.
async fn document_rh(ent: &PgEnt, etab: Uuid, agent: Uuid, etat: &str) -> Uuid {
    let pool = ent.pool_verif();
    let entite = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_doc_entite (id, etablissement_id, type, raison_sociale) VALUES ($1, $2, 'ensemble', 'Entité RH')")
        .bind(entite)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, agent_id, origine, sensibilite, domaine,
                                       titre, titre_neutre, etat, verification_publique, categorie_conservation)
         VALUES ($1, $2, 'rh.piece', $3, 'agent', $4, $4, 'depose', 'C3', 'rh', 'Pièce RH', 'Document au dossier', $5, 'aucune', 'dossier_rh')",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(agent)
    .bind(etat)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn pieces_attendues_parametrage() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let corps = |t: &str, n: &str| ParametrerPiecesBody {
        type_contrat: t.into(),
        pieces: vec![piece(n, true)],
    };
    interdit(
        ent.rh_parametrer_pieces_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            &corps("cdi", "rib"),
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_parametrer_pieces_a(
            c.etab,
            c.gest,
            SEC,
            &corps("cdi", "dossier_medical"),
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_parametrer_pieces_a(c.etab, c.gest, SEC, &corps("stagiaire", "rib"), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_parametrer_pieces_a(
            c.etab,
            c.gest,
            SEC,
            &ParametrerPiecesBody {
                type_contrat: "cdi".into(),
                pieces: vec![piece("rib", true), piece("rib", false)],
            },
            t(7, 11),
        )
        .await,
    );
    param(&ent, &c).await;
    // Remplacement de la liste.
    let r = ent
        .rh_parametrer_pieces_a(c.etab, c.gest, SEC, &corps("cdi", "carte_vitale"), t(7, 12))
        .await
        .unwrap();
    assert_eq!(r, vec![piece("carte_vitale", true)]);
    let l = ent
        .rh_pieces_attendues_a(c.etab, c.gest, SEC, "cdi")
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    interdit(
        ent.rh_pieces_attendues_a(c.etab, cast.prof.user_id, "prof", "cdi")
            .await,
    );
}

#[tokio::test]
async fn depot_completude_et_remplacement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    param(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    droits_contrat(&ent, &cast).await;
    ent.rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    let d = ent
        .rh_dossier_a(c.etab, c.gest, SEC, s.id, t(7, 13), jour(12, 7))
        .await
        .unwrap();
    assert!(!d.complet);
    assert_eq!(
        d.manquantes,
        vec!["identite".to_string(), "rib".to_string()]
    );
    let dep = |nature: &str, doc: Uuid, exp: Option<NaiveDate>| DeposerPieceBody {
        nature_piece: nature.into(),
        document_id: doc,
        valide_du: None,
        expire_le: exp,
    };
    // Document d'un autre agent, brouillon : refusés ; nature hors liste : refusée.
    let autre = agent_de(&ent, c.etab, c.gest).await;
    let doc_autre = document_rh(&ent, c.etab, autre, "depose").await;
    invalide(
        ent.rh_deposer_piece_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &dep("identite", doc_autre, None),
            t(7, 13),
        )
        .await,
    );
    let brouillon = document_rh(&ent, c.etab, agent, "brouillon").await;
    invalide(
        ent.rh_deposer_piece_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &dep("identite", brouillon, None),
            t(7, 13),
        )
        .await,
    );
    let doc1 = document_rh(&ent, c.etab, agent, "depose").await;
    invalide(
        ent.rh_deposer_piece_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &dep("certificat_medical", doc1, None),
            t(7, 13),
        )
        .await,
    );
    interdit(
        ent.rh_deposer_piece_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            s.id,
            &dep("identite", doc1, None),
            t(7, 13),
        )
        .await,
    );
    // Dépôt : identité (expirée) et RIB.
    let p1 = ent
        .rh_deposer_piece_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &dep("identite", doc1, Some(jour(12, 1))),
            t(7, 13),
        )
        .await
        .unwrap();
    let doc2 = document_rh(&ent, c.etab, agent, "depose").await;
    ent.rh_deposer_piece_a(c.etab, c.gest, SEC, s.id, &dep("rib", doc2, None), t(7, 13))
        .await
        .unwrap();
    let d = ent
        .rh_dossier_a(c.etab, c.gest, SEC, s.id, t(7, 14), jour(12, 7))
        .await
        .unwrap();
    assert!(!d.complet);
    assert_eq!(d.expirees, vec!["identite".to_string()]);
    assert!(d.manquantes.is_empty());
    // Remplacement : nouvelle identité valable ; l'ancienne est retirée, jamais effacée.
    let doc3 = document_rh(&ent, c.etab, agent, "depose").await;
    ent.rh_deposer_piece_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        &dep("identite", doc3, Some(jour(12, 31))),
        t(7, 15),
    )
    .await
    .unwrap();
    let d = ent
        .rh_dossier_a(c.etab, c.gest, SEC, s.id, t(7, 16), jour(12, 7))
        .await
        .unwrap();
    assert!(d.complet, "{d:?}");
    assert_eq!(d.pieces.len(), 2);
    let retiree: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_rh_dossier_piece WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NOT NULL",
    )
    .bind(c.etab)
    .bind(p1.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(retiree, 1);
    // Retrait d'une pièce déjà retirée : introuvable ; la lecture du dossier est journalisée.
    assert!(ent
        .rh_retirer_piece_a(c.etab, c.gest, SEC, s.id, p1.id, t(7, 17))
        .await
        .is_err());
    let lus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND salarie_id = $2 AND action = 'dossier_lu'",
    )
    .bind(c.etab)
    .bind(s.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lus, 3);
}

#[tokio::test]
async fn mon_dossier_sans_identifiant() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    param(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    droits_contrat(&ent, &cast).await;
    ent.rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    let mien = ent
        .rh_mon_dossier_a(c.etab, cast.prof.user_id, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(mien.len(), 1);
    assert_eq!(mien[0].salarie_id, s.id);
    assert_eq!(mien[0].manquantes.len(), 2);
    // Un compte qui n'est pas salarié ne voit rien (et jamais le dossier d'un autre).
    assert!(ent
        .rh_mon_dossier_a(c.etab, cast.compta.user_id, jour(12, 7))
        .await
        .is_err());
    // Un autre établissement : rien.
    assert!(ent
        .rh_mon_dossier_a(Uuid::new_v4(), cast.prof.user_id, jour(12, 7))
        .await
        .is_err());
}
