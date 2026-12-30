//! Socle 7, lot D9 : élimination des documents en fin de conservation, contre la base locale de test.

use chrono::Days;
use uuid::Uuid;

use crate::documents_natures::{EtatVerifie, ReponseVerification};
use crate::service::EntDbError;
use crate::tests_documents_d4::W;

const CAT: &str = "doc.document";

/// Un élève dont un responsable reçoit le certificat.
async fn eleve_relie(w: &W, nom: &str, prenom: &str) -> Uuid {
    let e = w.eleve(nom, prenom).await;
    w.lier(e, &w.lily, true).await;
    e
}

#[tokio::test]
async fn t_effacement_eteint_par_defaut_puis_allume() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (ent, cast, etab) = (&w.ent, &w.cast, w.m.etab);
    let dir = cast.direction.user_id;
    let eleve = w.eleve("Durand", "Nora").await;
    w.lier(eleve, &w.lily, true).await;
    let doc = w.certificat(eleve).await;
    // Un document annulé et un document gelé, dans le même lot.
    let annule = w.certificat(eleve_relie(&w, "Petit", "Hugo").await).await;
    ent.annuler_document_for_actor(&w.adm(), annule.document_id, "Émis pour le mauvais élève")
        .await
        .unwrap();
    let gele = w.certificat(eleve_relie(&w, "Moreau", "Ines").await).await;
    // Une nature qui a sa propre durée légale n'entre pas dans le lot.
    let financier = w.certificat(eleve_relie(&w, "Roux", "Paul").await).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_doc_document SET domaine = 'financier' WHERE id = $1")
        .bind(financier.document_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Sans règle validée : aucun fait, aucune échéance.
    assert_eq!(
        ent.documents_elimination_passer(etab, w.jour)
            .await
            .unwrap()
            .faits,
        0
    );
    ent.charger_catalogue_conservation(etab, dir, "direction")
        .await
        .unwrap();
    let (dpo, role_dpo) = crate::tests_rgpd_g1::donner_role_dpo(ent, cast).await;
    ent.ajuster_regle_conservation(
        etab,
        dir,
        "direction",
        CAT,
        Some(1),
        Some(1),
        None,
        "durée d'essai",
    )
    .await
    .unwrap();
    ent.valider_regle_conservation(etab, dpo, role_dpo, CAT)
        .await
        .unwrap();
    assert!(
        ent.documents_elimination_passer(etab, w.jour)
            .await
            .unwrap()
            .faits
            >= 1
    );

    let tard = w.jour + Days::new(120);
    ent.conservation_passer_en_intermediaire(etab, tard)
        .await
        .unwrap();
    let lot = ent
        .conservation_proposer_lot(etab, dir, "direction", CAT, tard)
        .await
        .unwrap()
        .expect("lot");
    let mut etat_lot = String::new();
    for compte in [cast.comptas[0].user_id, cast.comptas[1].user_id] {
        if etat_lot != "valide" {
            let (r, role) = crate::tests_rgpd_g7::relecteur(ent, cast, compte).await;
            ent.conservation_ouvrir_echantillon(etab, r, role, lot.id)
                .await
                .unwrap();
            etat_lot = ent
                .conservation_valider_lot(etab, r, role, lot.id)
                .await
                .unwrap()
                .etat;
        }
    }
    assert_eq!(etat_lot, "valide");

    // Éteint : rien n'est effacé, le lot attend.
    assert!(!ent
        .documents_elimination_active(etab, dir, "direction")
        .await
        .unwrap());
    assert_eq!(
        ent.documents_elimination_passer(etab, tard)
            .await
            .unwrap()
            .detruits,
        0
    );
    assert!(ent
        .lire_document_for_actor(&w.adm(), doc.document_id, None)
        .await
        .is_ok());
    assert!(matches!(
        ent.documents_elimination_regler(etab, cast.prof.user_id, "prof", true)
            .await,
        Err(EntDbError::Forbidden)
    ));

    ent.documents_elimination_regler(etab, dpo, role_dpo, true)
        .await
        .unwrap();
    // Gelé après la constitution du lot : ses fichiers restent.
    sqlx::query("UPDATE ent_doc_document SET etat = 'gele' WHERE id = $1")
        .bind(gele.document_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let b = ent.documents_elimination_passer(etab, tard).await.unwrap();
    assert!(b.detruits >= 2 && b.refuses == 1, "{b:?}");
    let etat_de = |id| {
        sqlx::query_scalar::<_, String>("SELECT etat FROM ent_doc_document WHERE id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
    };
    assert_eq!(etat_de(gele.document_id).await.unwrap(), "gele");
    assert!(
        ent.lire_document_for_actor(&w.adm(), gele.document_id, None)
            .await
            .is_ok(),
        "fichier intact"
    );
    assert_eq!(etat_de(financier.document_id).await.unwrap(), "emis");
    // Annulé puis éliminé : la vérification publique dit toujours « annulé » ; le document éliminé seul, « valide » sans nom.
    assert_eq!(etat_de(annule.document_id).await.unwrap(), "elimine");
    let v = ent
        .verifier_code_public(etab, annule.code_verification.as_deref().unwrap())
        .await
        .unwrap();
    assert!(
        matches!(
            v,
            ReponseVerification::Authentique {
                etat: EtatVerifie::Annule { .. },
                ..
            }
        ),
        "{v:?}"
    );
    let v = ent
        .verifier_code_public(etab, doc.code_verification.as_deref().unwrap())
        .await
        .unwrap();
    assert!(
        matches!(
            v,
            ReponseVerification::Authentique {
                etat: EtatVerifie::Valide,
                ..
            }
        ),
        "{v:?}"
    );
    let gestes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_doc_journal WHERE etablissement_id = $1 AND action = 'elimination_allumee'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(gestes, 1);
    let (etat, restantes): (String, i64) = sqlx::query_as(
        "SELECT etat, (SELECT count(*) FROM ent_doc_version_donnee x JOIN ent_doc_version v ON v.id = x.version_id
                        WHERE v.document_id = d.id) FROM ent_doc_document d WHERE id = $1",
    )
    .bind(doc.document_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((etat.as_str(), restantes), ("elimine", 0));
    assert!(ent
        .lire_document_for_actor(&w.adm(), doc.document_id, None)
        .await
        .is_err());
    let cles: Vec<String> =
        sqlx::query_scalar("SELECT cle_objet FROM ent_doc_version WHERE document_id = $1")
            .bind(doc.document_id)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
    for c in cles {
        assert!(!ent.objet_existe(&c).await.unwrap());
    }
}
