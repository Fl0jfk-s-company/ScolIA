//! Socle 39, lot ST1 (c) : validation de la préconvention, convention PDF, signatures par lien personnel et code, papier.
//! Contre la base locale de labo ; sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::documents::*;
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::tests_stages_st1b::*;
use base64::Engine;
use ent_types::stages::*;
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

const BASE: &str = "http://labo.test";

struct Cachet;
impl CachetEtablissement for Cachet {
    fn sceller(&self, _: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test".into(),
        })
    }
}

pub(crate) fn moteur() -> Moteur<'static> {
    Moteur {
        rendu: &RenduPdfDocuments,
        cachet: &Cachet,
        url_verification: "http://labo.test/verifier",
    }
}

/// Le dernier lien personnel envoyé à cette adresse.
fn jeton(ent: &PgEnt, adresse: &str) -> Option<String> {
    ent.mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .filter(|(a, ..)| a == adresse)
        .find_map(|(_, _, t)| {
            t.split("/web/signature-stage/")
                .nth(1)
                .map(|x| x.chars().take(64).collect())
        })
}

fn code(ent: &PgEnt) -> String {
    let (_, _, texte) = ent
        .mailer()
        .dry_run_corps()
        .pop()
        .expect("un code est parti");
    texte
        .split(|c: char| !c.is_ascii_digit())
        .find(|m| m.len() == 6)
        .expect("code")
        .to_string()
}

pub(crate) async fn dossier_a_valider(
    ent: &PgEnt,
    cast: &LaboCast,
    pool: &sqlx::PgPool,
) -> (Uuid, i32) {
    let etab = cast.etablissement_id;
    let adm = cast.administratif.user_id;
    let dec = decor(ent, cast, pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(cast, &dec))
        .await
        .unwrap();
    let s = ent
        .modifier_dossier_stage_for_actor(etab, adm, "administratif", s.id, corps_fiche(1, &dec))
        .await
        .unwrap();
    let h = DefinirHorairesBody {
        version: s.version,
        semaine_type: semaine(vec![plage(9, 12), plage(13, 16)]),
        exceptions: vec![],
    };
    let s = ent
        .definir_horaires_stage_for_actor(etab, adm, "administratif", s.id, h)
        .await
        .unwrap();
    let mut s = s;
    for vers in ["en_preparation", "a_valider"] {
        s = ent
            .transition_stage_for_actor(
                etab,
                adm,
                "administratif",
                s.id,
                TransitionStageBody {
                    version: s.version,
                    vers: vers.into(),
                    motif: None,
                },
            )
            .await
            .unwrap();
    }
    (s.id, s.version)
}

#[tokio::test]
async fn st1c_validation_signatures_par_lien_papier_et_convention_signee() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    crate::tests_demandes::fiche(&ent, etab, cast.direction.user_id, "direction", true).await;
    let (stage, version) = dossier_a_valider(&ent, &cast, &pool).await;
    let ctx = ContexteSignature {
        moteur: moteur(),
        horodatage: &HorodatageAucun,
    };

    // Un professeur ne valide pas.
    let prof = Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    let r = ent
        .valider_stage_for_actor(
            &prof,
            stage,
            ValiderStageBody {
                version,
                signataire_agent_id: None,
            },
            &ctx,
            BASE,
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");

    let envois = ent
        .valider_stage_for_actor(
            &adm,
            stage,
            ValiderStageBody {
                version,
                signataire_agent_id: None,
            },
            &ctx,
            BASE,
        )
        .await
        .expect("validation");
    assert!(envois.envoyes >= 2, "{envois:?}");
    let suivi = ent.convention_stage_for_actor(&adm, stage).await.unwrap();
    assert_eq!(suivi.etat, "a_signer");
    let roles: Vec<&str> = suivi.signataires.iter().map(|s| s.role.as_str()).collect();
    for r in ["titulaire", "eleve", "externe", "etablissement"] {
        assert!(roles.contains(&r), "{roles:?}");
    }
    let pdf = ent
        .pdf_convention_stage_for_actor(&adm, stage)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    let texte = ent_pdf::releve::texte(&pdf);
    for attendu in [
        "Ollivander",
        "Fred Weasley",
        "Article 13",
        "MAE",
        "09:00 - 12:00",
    ] {
        assert!(texte.contains(attendu), "{attendu} absent : {texte}");
    }

    // Le tuteur (sans compte) lit, reçoit son code, se trompe, puis signe.
    let j = jeton(&ent, "fred@wwws.example").expect("lien du tuteur");
    let page = ent.lien_signature_stage(etab, &j).await.unwrap();
    assert_eq!(page.etat, "a_signer");
    assert!(ent
        .lien_pdf_stage(etab, &j)
        .await
        .unwrap()
        .starts_with(b"%PDF-"));
    let defi = ent.lien_demander_code_stage(etab, &j).await.unwrap();
    assert!(defi.contact.contains('•'), "{defi:?}");
    let bon = code(&ent);
    let faux = if bon == "000000" { "111111" } else { "000000" };
    let r = ent
        .lien_signer_stage(
            etab,
            &j,
            SignerLienBody {
                defi_id: defi.defi_id,
                code: faux.into(),
            },
            &ctx,
            BASE,
        )
        .await;
    assert!(r.is_err());
    ent.lien_signer_stage(
        etab,
        &j,
        SignerLienBody {
            defi_id: defi.defi_id,
            code: bon,
        },
        &ctx,
        BASE,
    )
    .await
    .expect("signature du tuteur");
    assert_eq!(
        ent.lien_signature_stage(etab, &j).await.unwrap().etat,
        "signe"
    );
    // Un jeton inventé : 404.
    assert!(ent
        .lien_signature_stage(etab, &"a".repeat(64))
        .await
        .is_err());

    // Une relance renvoie le même lien.
    let attendus: Vec<_> = ent
        .convention_stage_for_actor(&adm, stage)
        .await
        .unwrap()
        .signataires
        .into_iter()
        .filter(|s| s.etat == "invite")
        .collect();
    let envois = ent
        .relancer_convention_stage_for_actor(&adm, stage, RelanceConventionBody::default(), BASE)
        .await
        .unwrap();
    assert!(
        envois.envoyes + envois.sans_adresse.len() as u32 >= 1,
        "{envois:?}"
    );

    // STG-241 : un scan déposé se lit puis s'accepte ou se refuse à part ; la saisie groupée ne le valide pas
    // à l'aveugle.
    let un = attendus
        .iter()
        .find(|s| s.role != "etablissement")
        .expect("un signataire attendu")
        .id;
    let depose = ent_pdf::Document::new(ent_pdf::Meta::default()).octets();
    let groupe = PapierConventionBody {
        signataires: vec![un],
        fichier_base64: base64::engine::general_purpose::STANDARD.encode(&depose),
    };
    ent.deposer_papier_for_actor(&adm, un, &depose)
        .await
        .expect("dépôt");
    assert!(ent
        .papier_convention_stage_for_actor(&adm, stage, groupe, &ctx, BASE)
        .await
        .is_err());
    assert!(ent
        .lire_papier_stage_for_actor(&prof, stage, un)
        .await
        .is_err());
    assert_eq!(
        ent.lire_papier_stage_for_actor(&adm, stage, un)
            .await
            .unwrap(),
        depose
    );
    ent.controler_papier_stage_for_actor(
        &adm,
        stage,
        un,
        Some("Page manquante".into()),
        &ctx,
        BASE,
    )
    .await
    .expect("refus");
    let etat = |s: &ConventionStageSuiviDto| {
        s.signataires
            .iter()
            .find(|x| x.id == un)
            .unwrap()
            .etat
            .clone()
    };
    let suivi = ent.convention_stage_for_actor(&adm, stage).await.unwrap();
    assert_eq!(etat(&suivi), "invite", "{suivi:?}");
    assert!(ent
        .lire_papier_stage_for_actor(&adm, stage, un)
        .await
        .is_err());

    // Tous les autres sur un même scan ; l'établissement compris, qui signe alors sur le même papier.
    let scan = base64::engine::general_purpose::STANDARD
        .encode(ent_pdf::Document::new(ent_pdf::Meta::default()).octets());
    ent.papier_convention_stage_for_actor(
        &adm,
        stage,
        PapierConventionBody {
            signataires: attendus.iter().map(|s| s.id).collect(),
            fichier_base64: scan,
        },
        &ctx,
        BASE,
    )
    .await
    .expect("papier");
    let suivi = ent.convention_stage_for_actor(&adm, stage).await.unwrap();
    assert_eq!(suivi.etat, "signee", "{suivi:?}");
    let d = ent
        .dossier_stage_for_actor(etab, adm.user_id, adm.role, stage)
        .await
        .unwrap();
    assert_eq!(d.etat, "signe");
    assert!(ent
        .pdf_convention_stage_for_actor(&adm, stage)
        .await
        .unwrap()
        .starts_with(b"%PDF-"));

    // Le responsable voit la convention de son enfant ; le professeur n'en voit aucune.
    let parent = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_lea.user_id,
        role: "parent",
    };
    let miennes = ent.mes_conventions_stage_for_actor(&parent).await.unwrap();
    assert_eq!(miennes.len(), 1, "{miennes:?}");
    assert!(ent
        .mon_pdf_convention_stage_for_actor(&parent, stage)
        .await
        .unwrap()
        .starts_with(b"%PDF-"));
    assert!(ent
        .mes_conventions_stage_for_actor(&prof)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn st1c_renvoyer_le_dossier_coupe_les_liens() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    crate::tests_demandes::fiche(&ent, etab, cast.direction.user_id, "direction", true).await;
    let (stage, version) = dossier_a_valider(&ent, &cast, &pool).await;
    let ctx = ContexteSignature {
        moteur: moteur(),
        horodatage: &HorodatageAucun,
    };
    ent.valider_stage_for_actor(
        &adm,
        stage,
        ValiderStageBody {
            version,
            signataire_agent_id: None,
        },
        &ctx,
        BASE,
    )
    .await
    .expect("validation");
    let j = jeton(&ent, "fred@wwws.example").expect("lien du tuteur");

    // Un signataire retiré n'ouvre plus rien, même avec son lien.
    let (responsable, jp) = jeton_de(&pool, etab, "titulaire").await;
    let jp = jp.expect("lien du responsable");
    assert!(ent.lien_pdf_stage(etab, &jp).await.is_ok());
    sqlx::query("UPDATE ent_doc_signataire SET etat = 'retire' WHERE id = $1")
        .bind(responsable)
        .execute(&pool)
        .await
        .unwrap();
    assert!(ent.lien_signature_stage(etab, &jp).await.is_err());
    assert!(ent.lien_pdf_stage(etab, &jp).await.is_err());

    let d = ent
        .dossier_stage_for_actor(etab, adm.user_id, adm.role, stage)
        .await
        .unwrap();
    ent.transition_stage_for_actor(
        etab,
        adm.user_id,
        adm.role,
        stage,
        TransitionStageBody {
            version: d.version,
            vers: "a_corriger".into(),
            motif: Some("Dates à revoir".into()),
        },
    )
    .await
    .expect("renvoi");
    assert_eq!(
        ent.convention_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .etat,
        "aucune"
    );
    assert!(
        ent.lien_demander_code_stage(etab, &j).await.is_err(),
        "lien coupé"
    );
    assert!(
        ent.lien_pdf_stage(etab, &j).await.is_err(),
        "PDF coupé après annulation"
    );
}

/// Jeton du lien d'un signataire, relu dans le coffre (comme le ferait l'envoi).
async fn jeton_de(pool: &sqlx::PgPool, etab: Uuid, role: &str) -> (Uuid, Option<String>) {
    let (sid, scelle): (Uuid, Option<String>) = sqlx::query_as(
        "SELECT id, lien_scelle FROM ent_doc_signataire WHERE etablissement_id = $1 AND role = $2 ORDER BY id LIMIT 1",
    )
    .bind(etab)
    .bind(role)
    .fetch_one(pool)
    .await
    .unwrap();
    let j = scelle.map(|x| {
        crate::champs_chiffres::ChampsSensibles::depuis_env()
            .ouvrir("ent_doc_signataire", "lien_scelle", sid, &x)
            .unwrap()
    });
    (sid, j)
}

#[tokio::test]
async fn st1c_liens_coupes_et_chef_signe_avec_sa_passkey() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    let dir = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    crate::tests_demandes::fiche(&ent, etab, cast.direction.user_id, "direction", true).await;
    let (stage, version) = dossier_a_valider(&ent, &cast, &pool).await;
    let ctx = ContexteSignature {
        moteur: moteur(),
        horodatage: &HorodatageAucun,
    };
    // Double clic : une seule convention, un seul circuit.
    let corps = || ValiderStageBody {
        version,
        signataire_agent_id: None,
    };
    let (un, deux) = tokio::join!(
        ent.valider_stage_for_actor(&adm, stage, corps(), &ctx, BASE),
        ent.valider_stage_for_actor(&adm, stage, corps(), &ctx, BASE)
    );
    assert!(un.is_ok() != deux.is_ok(), "{un:?} {deux:?}");
    let ouverts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_doc_circuit WHERE etablissement_id = $1 AND etat = 'ouvert'",
    )
    .bind(etab)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ouverts, 1);

    // Le chef n'a aucun lien, ni ne signe tant que les autres n'ont pas signé.
    assert!(jeton_de(&pool, etab, "etablissement").await.1.is_none());
    assert!(
        !ent.convention_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .je_signe
    );
    assert!(
        ent.convention_stage_for_actor(&dir, stage)
            .await
            .unwrap()
            .je_signe
    );
    assert!(
        ent.demarrer_signature_etablissement_stage_for_actor(&dir, stage)
            .await
            .is_err(),
        "pas avant les autres"
    );

    // Un responsable dont le droit est suspendu : ni lecture, ni PDF, ni dépôt, ni relance.
    let (parent, jp) = jeton_de(&pool, etab, "titulaire").await;
    let jp = jp.expect("lien du responsable");
    assert!(ent.lien_signature_stage(etab, &jp).await.is_ok());
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = now(), suspension_motif = 'test' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    assert!(ent.lien_signature_stage(etab, &jp).await.is_err());
    assert!(ent.lien_pdf_stage(etab, &jp).await.is_err());
    assert!(ent
        .relancer_convention_stage_for_actor(
            &adm,
            stage,
            RelanceConventionBody {
                signataire_id: Some(parent)
            },
            BASE
        )
        .await
        .is_ok_and(|e| e.envoyes == 0));
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = NULL, suspension_motif = NULL WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();

    // Un lien échu ne s'ouvre plus ; la relance le rend de nouveau valable.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_doc_signataire SET lien_expire_le = now() - interval '1 day' WHERE id = $1",
    )
    .bind(parent)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert!(ent.lien_signature_stage(etab, &jp).await.is_err());
    let cible = RelanceConventionBody {
        signataire_id: Some(parent),
    };
    ent.relancer_convention_stage_for_actor(&adm, stage, cible, BASE)
        .await
        .unwrap();
    assert!(ent.lien_signature_stage(etab, &jp).await.is_ok());

    // Les autres signent sur papier, puis le chef avec sa passkey.
    let attendus: Vec<Uuid> = ent
        .convention_stage_for_actor(&adm, stage)
        .await
        .unwrap()
        .signataires
        .into_iter()
        .filter(|s| s.etat == "invite" && s.role != "etablissement")
        .map(|s| s.id)
        .collect();
    let scan = base64::engine::general_purpose::STANDARD
        .encode(ent_pdf::Document::new(ent_pdf::Meta::default()).octets());
    ent.papier_convention_stage_for_actor(
        &adm,
        stage,
        PapierConventionBody {
            signataires: attendus,
            fichier_base64: scan,
        },
        &ctx,
        BASE,
    )
    .await
    .expect("papier");

    let origine = url::Url::parse("http://localhost:3000").unwrap();
    let mut cle = WebauthnAuthenticator::new(SoftPasskey::new(true));
    let (jeton_cle, options) = ent
        .passkey_register_start_for_actor(etab, dir.user_id)
        .await
        .expect("enrôlement");
    let ccr: ent_auth::CreationChallengeResponse = serde_json::from_value(options).unwrap();
    let reg = cle.do_registration(origine.clone(), ccr).unwrap();
    ent.passkey_register_finish_for_actor(etab, dir.user_id, &jeton_cle, &reg, Some("Clé".into()))
        .await
        .expect("clé");

    let defi = ent
        .demarrer_signature_etablissement_stage_for_actor(&dir, stage)
        .await
        .expect("défi");
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(defi.options.clone()).unwrap();
    let preuve = cle.do_authentication(origine, rcr).unwrap();
    assert!(ent
        .signer_etablissement_stage_for_actor(&adm, stage, defi.defi_id, &preuve, &ctx, BASE)
        .await
        .is_err());
    ent.signer_etablissement_stage_for_actor(&dir, stage, defi.defi_id, &preuve, &ctx, BASE)
        .await
        .expect("signature du chef");
    assert_eq!(
        ent.convention_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .etat,
        "signee"
    );

    // Circuit complété hors de ce module : la lecture du suivi met le dossier à jour.
    for sql in [
        "UPDATE ent_stage_convention SET etat = 'a_signer', signee_le = NULL WHERE etablissement_id = $1",
        "UPDATE ent_stage SET etat = 'a_signer' WHERE etablissement_id = $1",
    ] {
        sqlx::query(sql).bind(etab).execute(&pool).await.unwrap();
    }
    assert_eq!(
        ent.convention_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .etat,
        "signee"
    );
    let d = ent
        .dossier_stage_for_actor(etab, adm.user_id, adm.role, stage)
        .await
        .unwrap();
    assert_eq!(d.etat, "signe");

    // R-SG1 : signée, l'élève est attendu « en stage » ; sans signature complète, au lycée.
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    sqlx::query("UPDATE ent_stage SET du = $2, au = $2 WHERE etablissement_id = $1")
        .bind(etab)
        .bind(jour)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_stage_horaire_type WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    let eleve: Uuid = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(&pool)
    .await
    .unwrap();
    let en_stage = "SELECT count(*) FROM ent_asd_situation WHERE etablissement_id = $1 AND eleve_id = $2
                    AND origine_ref_type = 'socle_stage' AND nature = 'pfmp' AND etat = 'active' AND debut_jour = $3";
    for (signature, attendu) in [("a_signer", 0_i64), ("signee", 1)] {
        sqlx::query("UPDATE ent_stage_convention SET etat = $2 WHERE etablissement_id = $1")
            .bind(etab)
            .bind(signature)
            .execute(&pool)
            .await
            .unwrap();
        let mut tx = pool.begin().await.unwrap();
        crate::assiduite_attendus::synchroniser(&mut tx, etab, jour, &[eleve])
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let n: i64 = sqlx::query_scalar(en_stage)
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, attendu, "{signature}");
    }
}
