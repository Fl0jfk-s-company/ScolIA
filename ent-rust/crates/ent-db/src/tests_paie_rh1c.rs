//! Socle 49 (paie), lot RH1c : documents RH d'un agent (liste, téléversement), puis rattachement au dossier (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | téléversement : droit `rh.dossier.gerer`, type réel du fichier, intitulé borné, version 1 au registre | `televersement_controles_et_liste` |
//! | un document téléversé se rattache au dossier, puis n'est plus proposé | `document_televerse_rattachable_une_fois` |
//! | un bulletin de paie n'est ni listé ni rattachable | `bulletin_de_paie_hors_documents_rh` |

use super::*;
use crate::cahier::FichierDepot;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use ent_types::paie_rh::*;
use uuid::Uuid;

const PDF: &[u8] =
    b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n";

fn fichier(contenu: &[u8]) -> FichierDepot {
    FichierDepot {
        nom: "diplome.pdf".into(),
        mime_type: "application/pdf".into(),
        contenu: contenu.to_vec(),
    }
}

#[tokio::test]
async fn televersement_controles_et_liste() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    // Droits : ni la liste ni le dépôt sans le droit du dossier.
    interdit(
        ent.rh_televerser_document_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            s.id,
            "Diplôme",
            fichier(PDF),
            t(7, 11),
        )
        .await,
    );
    interdit(
        ent.rh_documents_agent_a(c.etab, cast.prof.user_id, "prof", s.id, t(7, 11))
            .await,
    );
    // Intitulé vide ou trop long, fichier HTML déguisé en PDF : refusés, rien n'est créé.
    invalide(
        ent.rh_televerser_document_a(c.etab, c.gest, SEC, s.id, "   ", fichier(PDF), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_televerser_document_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &"x".repeat(201),
            fichier(PDF),
            t(7, 11),
        )
        .await,
    );
    let e = ent
        .rh_televerser_document_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "Diplôme",
            fichier(b"<html><script>1</script></html>"),
            t(7, 11),
        )
        .await
        .unwrap_err();
    assert!(matches!(e, EntDbError::Fichier(_)), "{e:?}");
    // Salarié inconnu : introuvable.
    assert!(ent
        .rh_televerser_document_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            "Diplôme",
            fichier(PDF),
            t(7, 11)
        )
        .await
        .is_err());
    let avant = ent
        .rh_documents_agent_a(c.etab, c.gest, SEC, s.id, t(7, 11))
        .await
        .unwrap();
    assert!(avant.is_empty());

    let d = ent
        .rh_televerser_document_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "  Diplôme master  ",
            fichier(PDF),
            t(7, 12),
        )
        .await
        .unwrap();
    assert_eq!(d.titre, "Diplôme master");
    assert_eq!(d.etat, "depose");
    assert!(d.nature_piece.is_none());
    let l = ent
        .rh_documents_agent_a(c.etab, c.gest, SEC, s.id, t(7, 13))
        .await
        .unwrap();
    assert_eq!(l, vec![d.clone()]);
    // La version 1 existe et pointe un objet du registre (aucun nom de fichier conservé).
    let (n, cle): (i64, String) = sqlx::query_as(
        "SELECT count(*), min(cle_objet) FROM ent_doc_version WHERE etablissement_id = $1 AND document_id = $2",
    )
    .bind(c.etab)
    .bind(d.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    assert!(!cle.contains("diplome"), "{cle}");
}

#[tokio::test]
async fn document_televerse_rattachable_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let d = ent
        .rh_televerser_document_a(c.etab, c.gest, SEC, s.id, "RIB", fichier(PDF), t(7, 12))
        .await
        .unwrap();
    let p = ent
        .rh_deposer_piece_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &DeposerPieceBody {
                nature_piece: "rib".into(),
                document_id: d.id,
                valide_du: None,
                expire_le: None,
            },
            t(7, 13),
        )
        .await
        .unwrap();
    assert_eq!(p.document_id, d.id);
    let l = ent
        .rh_documents_agent_a(c.etab, c.gest, SEC, s.id, t(7, 14))
        .await
        .unwrap();
    assert_eq!(l[0].nature_piece.as_deref(), Some("rib"));
    // Le journal garde le téléversement.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND salarie_id = $2 AND action = 'document_televerse'",
    )
    .bind(c.etab)
    .bind(s.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn bulletin_de_paie_hors_documents_rh() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    // Un document déposé crée l'entité émettrice ; le bulletin la réutilise.
    let d = ent
        .rh_televerser_document_a(c.etab, c.gest, SEC, s.id, "RIB", fichier(PDF), t(7, 12))
        .await
        .unwrap();
    let bulletin = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, agent_id, \
                origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, categorie_conservation) \
         SELECT $1, $2, 'paie.bulletin', entite_id, 'agent', $3, $3, 'depose', 'C3', 'rh', 'Bulletin 2026-11', \
                'Document au dossier', 'depose', 'aucune', 'paie_bulletin' FROM ent_doc_document WHERE id = $4",
    )
    .bind(bulletin)
    .bind(c.etab)
    .bind(agent)
    .bind(d.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let l = ent
        .rh_documents_agent_a(c.etab, c.gest, SEC, s.id, t(7, 13))
        .await
        .unwrap();
    assert_eq!(l.iter().map(|x| x.id).collect::<Vec<_>>(), vec![d.id]);
    invalide(
        ent.rh_deposer_piece_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &DeposerPieceBody {
                nature_piece: "rib".into(),
                document_id: bulletin,
                valide_du: None,
                expire_le: None,
            },
            t(7, 13),
        )
        .await,
    );
}
