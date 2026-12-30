//! Socle 6, lot P16 (PRS-116 à PRS-118) : prise de fonctions, procès-verbal signé, dossier d'arrivée. Migration 7023.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::documents_pieces::ResultatAnalyse;
use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::ref_commun::Acteur;
use crate::tests_personnels_p8::{
    agent_de, est_conflit, est_interdit, est_introuvable, est_invalide, Cadre,
};
use chrono::Duration;
use ent_object::upload::{AnalyseurAntivirus, ContexteAnalyse, VerdictAnalyse};
use ent_types::personnels_installation::*;
use std::sync::Arc;
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

struct Sain;
impl AnalyseurAntivirus for Sain {
    fn nom(&self) -> &'static str {
        "test"
    }
    fn analyser(&self, _: &ContexteAnalyse<'_>) -> VerdictAnalyse {
        VerdictAnalyse::Sain
    }
}

const PDF: &[u8] = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>\nendobj\ntrailer\n<< /Root 1 0 R >>\nstartxref\n0\n%%EOF\n";

async fn compte_de(c: &Cadre, agent: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(c.etab)
    .bind(agent)
    .fetch_one(c.ent.pool())
    .await
    .expect("compte de l'agent")
}

#[tokio::test]
async fn prise_de_fonctions_et_proces_verbal_signe() {
    let Some(c) = Cadre::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let a_user = compte_de(&c, c.a).await;
    let dir_agent = agent_de(&c.ent, c.etab, c.dir).await;
    let dir = Acteur {
        etablissement_id: c.etab,
        user_id: c.dir,
        role: "direction",
    };
    let agent = Acteur {
        etablissement_id: c.etab,
        user_id: a_user,
        role: "prof",
    };
    let autre = Acteur {
        etablissement_id: c.etab,
        user_id: c.prof,
        role: "prof",
    };
    let ctx = ContexteSignature {
        moteur: crate::tests_stages_convention::moteur(),
        horodatage: &HorodatageAucun,
    };
    let d = c.ent.dossier_arrivee_for_actor(&dir, c.a).await.unwrap();
    let (engagement, du) = (d.engagement_id.expect("engagement"), d.du.unwrap());
    let le = |jour, proces_verbal| InstallerBody {
        installe_le: jour,
        proces_verbal,
    };

    assert!(est_interdit(
        &c.ent
            .installer_agent_for_actor(&agent, engagement, &le(c.jour, true), &ctx)
            .await
            .unwrap_err()
    ));
    for faux in [du - Duration::days(1), c.jour + Duration::days(1)] {
        assert!(est_invalide(
            &c.ent
                .installer_agent_for_actor(&dir, engagement, &le(faux, true), &ctx)
                .await
                .unwrap_err()
        ));
    }
    let d = c
        .ent
        .installer_agent_for_actor(&dir, engagement, &le(c.jour, true), &ctx)
        .await
        .unwrap();
    let pv = d.proces_verbal.expect("procès-verbal");
    assert_eq!(
        (d.installe_le, pv.statut.as_str(), pv.a_mon_tour),
        (Some(c.jour), "a_signer", false)
    );
    assert!(
        est_conflit(
            &c.ent
                .installer_agent_for_actor(&dir, engagement, &le(c.jour, true), &ctx)
                .await
                .unwrap_err()
        ),
        "déjà établi"
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type = 'personnel.installe'")
        .bind(c.etab)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(n, 1);

    assert!(c
        .ent
        .installation_pdf_for_actor(&agent, pv.id)
        .await
        .unwrap()
        .starts_with(b"%PDF"));
    assert!(c
        .ent
        .exiger_mon_arrivee(&agent, None, Some(pv.id))
        .await
        .is_ok());
    assert!(c
        .ent
        .exiger_mon_arrivee(&autre, None, Some(pv.id))
        .await
        .is_err());
    assert!(est_introuvable(
        &c.ent
            .installation_pdf_for_actor(&autre, pv.id)
            .await
            .unwrap_err()
    ));
    assert!(
        c.ent
            .installation_defi_for_actor(&dir, pv.id)
            .await
            .is_err(),
        "l'agent d'abord"
    );
    for (qui, apres) in [(&agent, "a_contresigner"), (&dir, "signe")] {
        let origine = url::Url::parse("http://localhost:3000").unwrap();
        let mut cle = WebauthnAuthenticator::new(SoftPasskey::new(true));
        let (jeton, options) = c
            .ent
            .passkey_register_start_for_actor(c.etab, qui.user_id)
            .await
            .expect("enrôlement");
        let reg = cle
            .do_registration(origine.clone(), serde_json::from_value(options).unwrap())
            .unwrap();
        c.ent
            .passkey_register_finish_for_actor(
                c.etab,
                qui.user_id,
                &jeton,
                &reg,
                Some("Clé".into()),
            )
            .await
            .expect("clé");
        let defi = c
            .ent
            .installation_defi_for_actor(qui, pv.id)
            .await
            .expect("défi");
        let preuve = cle
            .do_authentication(
                origine,
                serde_json::from_value(defi.options.clone()).unwrap(),
            )
            .unwrap();
        c.ent
            .installation_signer_for_actor(qui, pv.id, defi.defi_id, &preuve, &ctx)
            .await
            .expect("signature");
        let m = c
            .ent
            .mon_dossier_arrivee_for_actor(&agent)
            .await
            .unwrap()
            .proces_verbal
            .unwrap();
        assert_eq!(m.statut, apres);
    }
    let fige = sqlx::query(
        "UPDATE ent_agent_installation SET installe_le = installe_le - 1 WHERE id = $1",
    )
    .bind(pv.id)
    .execute(c.ent.pool())
    .await;
    assert!(fige.is_err(), "procès-verbal figé");

    // La direction seule ne se contresigne pas ; la date s'enregistre sans procès-verbal.
    let e = c
        .ent
        .dossier_arrivee_for_actor(&dir, dir_agent)
        .await
        .unwrap()
        .engagement_id;
    if let Some(e) = e {
        assert!(est_conflit(
            &c.ent
                .installer_agent_for_actor(&dir, e, &le(c.jour, true), &ctx)
                .await
                .unwrap_err()
        ));
        let d = c
            .ent
            .installer_agent_for_actor(&dir, e, &le(c.jour, false), &ctx)
            .await
            .unwrap();
        assert!(d.installe_le == Some(c.jour) && d.proces_verbal.is_none());
    }
}

#[tokio::test]
async fn dossier_d_arrivee_demande_depose_refuse_puis_accepte() {
    let Some(c) = Cadre::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let a_user = compte_de(&c, c.a).await;
    let dir_agent = agent_de(&c.ent, c.etab, c.dir).await;
    let dir = Acteur {
        etablissement_id: c.etab,
        user_id: c.dir,
        role: "direction",
    };
    let agent = Acteur {
        etablissement_id: c.etab,
        user_id: a_user,
        role: "prof",
    };
    let autre = Acteur {
        etablissement_id: c.etab,
        user_id: c.prof,
        role: "prof",
    };

    let vide = c.ent.dossier_arrivee_for_actor(&dir, c.a).await.unwrap();
    assert!(vide.pieces.is_empty() && !vide.complet && vide.types.iter().any(|t| t.conseillee));
    assert!(est_interdit(
        &c.ent
            .dossier_arrivee_for_actor(&agent, c.a)
            .await
            .unwrap_err()
    ));
    let types = |l: &[&str]| DemanderPiecesBody {
        types: l.iter().map(|t| t.to_string()).collect(),
        echeance: Some(c.jour + Duration::days(15)),
    };
    assert!(
        est_invalide(
            &c.ent
                .demander_pieces_arrivee_for_actor(&dir, c.a, &types(&["acte_naissance"]))
                .await
                .unwrap_err()
        ),
        "pièce d'élève"
    );
    assert!(est_interdit(
        &c.ent
            .demander_pieces_arrivee_for_actor(&autre, c.a, &types(&["agent_diplome"]))
            .await
            .unwrap_err()
    ));
    let d = c
        .ent
        .demander_pieces_arrivee_for_actor(&dir, c.a, &types(&["agent_diplome", "agent_identite"]))
        .await
        .unwrap();
    assert_eq!(d.pieces.len(), 2);
    let d = c
        .ent
        .demander_pieces_arrivee_for_actor(&dir, c.a, &types(&["agent_diplome"]))
        .await
        .unwrap();
    assert_eq!(d.pieces.len(), 2, "une demande ouverte n'est pas doublée");

    let mien = c.ent.mon_dossier_arrivee_for_actor(&agent).await.unwrap();
    assert!(
        mien.types.is_empty(),
        "l'agent ne se demande rien à lui-même"
    );
    let demande = |code: &str| {
        mien.pieces
            .iter()
            .find(|p| p.type_code == code)
            .unwrap()
            .demande_id
    };
    let diplome = demande("agent_diplome");
    assert!(
        c.ent
            .deposer_piece_arrivee_for_actor(&autre, diplome, vec![PDF.to_vec()])
            .await
            .is_err(),
        "pièce d'un autre"
    );

    let deposer = async |demande: Uuid| {
        let p = c
            .ent
            .deposer_piece_arrivee_for_actor(&agent, demande, vec![PDF.to_vec()])
            .await
            .expect("dépôt")
            .piece_id;
        assert!(
            c.ent.lire_piece_arrivee_for_actor(&agent, p).await.is_err(),
            "quarantaine"
        );
        assert_eq!(
            c.ent
                .analyser_piece(c.etab, p, Arc::new(Sain))
                .await
                .unwrap(),
            ResultatAnalyse::Recue
        );
        p
    };
    let p = deposer(diplome).await;
    assert!(c
        .ent
        .lire_piece_arrivee_for_actor(&agent, p)
        .await
        .unwrap()
        .octets
        .starts_with(b"%PDF"));
    assert!(c.ent.lire_piece_arrivee_for_actor(&dir, p).await.is_ok());
    // Avant le premier jour, un rôle de gestion n'ouvre pas la pièce d'un collègue.
    assert!(c
        .ent
        .exiger_mon_arrivee(&agent, Some(p), None)
        .await
        .is_ok());
    assert!(c.ent.exiger_mon_arrivee(&dir, Some(p), None).await.is_err());
    assert!(est_introuvable(
        &c.ent
            .lire_piece_arrivee_for_actor(&autre, p)
            .await
            .unwrap_err()
    ));

    let refus = ControlerPieceArriveeBody {
        motif: Some("illisible".into()),
        ..Default::default()
    };
    assert!(est_interdit(
        &c.ent
            .controler_piece_arrivee_for_actor(&agent, p, &refus)
            .await
            .unwrap_err()
    ));
    let d = c
        .ent
        .controler_piece_arrivee_for_actor(&dir, p, &refus)
        .await
        .unwrap();
    let l = d.pieces.iter().find(|x| x.demande_id == diplome).unwrap();
    assert_eq!(
        (l.etat.as_str(), l.refus_motif.as_deref()),
        ("refusee", Some("illisible"))
    );

    let ok = ControlerPieceArriveeBody {
        accepter: true,
        ..Default::default()
    };
    let d = c
        .ent
        .controler_piece_arrivee_for_actor(&dir, deposer(diplome).await, &ok)
        .await
        .unwrap();
    assert_eq!(
        d.pieces
            .iter()
            .filter(|x| x.etat == "acceptee" && x.piece_id.is_some())
            .count(),
        1
    );
    // La pièce d'identité est effacée une fois vérifiée.
    let identite = deposer(demande("agent_identite")).await;
    let d = c
        .ent
        .controler_piece_arrivee_for_actor(&dir, identite, &ok)
        .await
        .unwrap();
    assert!(d
        .pieces
        .iter()
        .any(|x| x.type_code == "agent_identite" && x.etat == "acceptee" && x.piece_id.is_none()));
    assert!(c
        .ent
        .lire_piece_arrivee_for_actor(&dir, identite)
        .await
        .is_err());

    // Personne ne contrôle sa propre pièce.
    let d = c
        .ent
        .demander_pieces_arrivee_for_actor(&dir, dir_agent, &types(&["agent_diplome"]))
        .await
        .unwrap();
    let demande = d.pieces[0].demande_id;
    let p = c
        .ent
        .deposer_piece_arrivee_for_actor(&dir, demande, vec![PDF.to_vec()])
        .await
        .unwrap()
        .piece_id;
    c.ent
        .analyser_piece(c.etab, p, Arc::new(Sain))
        .await
        .unwrap();
    assert!(est_conflit(
        &c.ent
            .controler_piece_arrivee_for_actor(&dir, p, &ok)
            .await
            .unwrap_err()
    ));
    c.ent
        .annuler_demande_arrivee_for_actor(&dir, demande)
        .await
        .unwrap();
    assert!(c
        .ent
        .dossier_arrivee_for_actor(&dir, dir_agent)
        .await
        .unwrap()
        .pieces
        .is_empty());
}
