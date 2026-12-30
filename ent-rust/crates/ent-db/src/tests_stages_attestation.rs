//! Attestation de stage (socle 39, lot ST5) : préparation, signature du tuteur par son lien, coffre, contestation,
//! papier, décompte des semaines et évaluation de l'accueil.

use super::*;
use crate::documents::*;
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use base64::Engine;
use ent_types::stages::*;
use ent_types::stages_attestation::*;
use uuid::Uuid;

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

fn moteur() -> Moteur<'static> {
    Moteur {
        rendu: &RenduPdfDocuments,
        cachet: &Cachet,
        url_verification: "http://labo.test/verifier",
    }
}

fn jeton(ent: &PgEnt) -> String {
    ent.mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .find_map(|(_, _, t)| {
            t.split("/web/suivi-stage/")
                .nth(1)
                .map(|x| x.chars().take(64).collect())
        })
        .expect("lien du tuteur")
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

#[tokio::test]
async fn attestation_signee_contestee_puis_semaines_et_accueil() {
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
    let parent = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_lea.user_id,
        role: "parent",
    };
    let ctx = ContexteSignature {
        moteur: moteur(),
        horodatage: &HorodatageAucun,
    };
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            corps_creation(&cast, &dec),
        )
        .await
        .unwrap();
    let stage = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            s.id,
            corps_fiche(1, &dec),
        )
        .await
        .unwrap()
        .id;
    sqlx::query("UPDATE ent_stage SET etat = 'signe', dispositif_code = 'pfmp' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();
    let corps = PreparerAttestationBody::default;
    // Avant le dernier jour, rien à attester.
    assert!(ent
        .preparer_attestation_stage_for_actor(&adm, stage, corps(), &moteur(), BASE)
        .await
        .is_err());
    ent.envoyer_lien_tuteur_for_actor(&adm, stage, BASE)
        .await
        .unwrap();
    ent.lien_tuteur_signaler(
        etab,
        &jeton(&ent),
        SignalerStageBody {
            type_signalement: "absence".into(),
            jour: Some(d(2098, 12, 9)),
            heure: None,
            motif: None,
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE ent_stage SET etat = 'termine' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();

    // Un jour arrêté ou passé au lycée n'est pas un jour en entreprise.
    let arret = |du: Option<chrono::NaiveDate>| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "DELETE FROM ent_stage_arret WHERE etablissement_id = $1 AND stage_id = $2",
            )
            .bind(etab)
            .bind(stage)
            .execute(&pool)
            .await
            .unwrap();
            if let Some(du) = du {
                sqlx::query(
                    "INSERT INTO ent_stage_arret (id, etablissement_id, stage_id, type, du, motif_code, etat_avant, decide_par)
                     VALUES ($3, $1, $2, 'rupture', $4, 'commun_accord', 'signe', $3)",
                )
                .bind(etab)
                .bind(stage)
                .bind(Uuid::new_v4())
                .bind(du)
                .execute(&pool)
                .await
                .unwrap();
            }
        }
    };
    let (du,): (chrono::NaiveDate,) = sqlx::query_as("SELECT du FROM ent_stage WHERE id = $1")
        .bind(stage)
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut tx = crate::tenant_tx::TenantTx::begin(&pool, etab)
        .await
        .unwrap();
    let prevus: Vec<_> = (0..5).map(|n| du + chrono::Duration::days(n)).collect();
    arret(Some(prevus[2])).await;
    let (retires, ouvert) = crate::stages_attestation::jours_retires(&mut tx, etab, stage, &prevus)
        .await
        .unwrap();
    assert_eq!((retires.len(), ouvert), (3, Some(prevus[2])));
    tx.commit().await.unwrap();
    // Rompu dès le premier jour : rien à attester.
    arret(Some(du)).await;
    assert!(ent
        .preparer_attestation_stage_for_actor(&adm, stage, corps(), &moteur(), BASE)
        .await
        .is_err());
    arret(None).await;

    let a = ent
        .preparer_attestation_stage_for_actor(&adm, stage, corps(), &moteur(), BASE)
        .await
        .unwrap();
    assert_eq!(
        (
            a.jours_prevus,
            a.jours_effectifs,
            a.semaines_dixiemes,
            a.numero
        ),
        (5, 4, 8, 1)
    );
    assert_eq!(a.jours_absents, vec![d(2098, 12, 9)]);
    assert!(ent
        .preparer_attestation_stage_for_actor(&adm, stage, corps(), &moteur(), BASE)
        .await
        .is_err());

    // Le tuteur signe depuis son lien de suivi, avec un code.
    let j = jeton(&ent);
    assert_eq!(
        ent.lien_attestation_stage(etab, &j)
            .await
            .unwrap()
            .unwrap()
            .etat,
        "a_signer"
    );
    assert!(!ent
        .lien_attestation_pdf_stage(etab, &j)
        .await
        .unwrap()
        .is_empty());
    let defi = ent.lien_attestation_code_stage(etab, &j).await.unwrap();
    let signature = SignerLienBody {
        defi_id: defi.defi_id,
        code: code(&ent),
    };
    ent.lien_attestation_signer_stage(etab, &j, signature.clone(), &ctx)
        .await
        .unwrap();
    assert_eq!(
        ent.lien_attestation_stage(etab, &j)
            .await
            .unwrap()
            .unwrap()
            .etat,
        "signee"
    );
    assert!(ent
        .lien_attestation_signer_stage(etab, &j, signature, &ctx)
        .await
        .is_err());
    let coffre = || async {
        sqlx::query_as::<_, (i64,)>(
            "SELECT count(*) FROM ent_doc_mise_a_disposition m
               JOIN ent_doc_document d ON d.etablissement_id = m.etablissement_id AND d.id = m.document_id
              WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND d.nature_code = 'stages.attestation_stage'
                AND m.retiree_le IS NULL",
        )
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .fetch_one(&pool)
        .await
        .unwrap()
        .0
    };
    assert_eq!(coffre().await, 1);

    // La famille conteste un jour ; l'établissement accepte et refait l'attestation.
    ent.contester_attestation_stage_for_actor(
        &parent,
        stage,
        ContesterAttestationBody {
            jours: vec![d(2098, 12, 9)],
            motif: "Elle était présente".into(),
        },
    )
    .await
    .unwrap();
    let vu = ent.attestation_stage_for_actor(&adm, stage).await.unwrap();
    assert_eq!(vu.contestations.len(), 1);
    ent.traiter_contestation_stage_for_actor(
        &adm,
        stage,
        vu.contestations[0].id,
        TraiterContestationBody {
            acceptee: true,
            reponse: "Vérifié avec le tuteur".into(),
        },
    )
    .await
    .unwrap();
    let corrigee = PreparerAttestationBody {
        jours_absents: Some(vec![]),
        activites: None,
        motif_correction: Some("Jour vérifié avec le tuteur".into()),
    };
    let b = ent
        .preparer_attestation_stage_for_actor(&adm, stage, corrigee, &moteur(), BASE)
        .await
        .unwrap();
    assert_eq!(
        (b.numero, b.jours_effectifs, b.etat.as_str()),
        (2, 5, "a_signer")
    );
    assert_eq!(coffre().await, 0);

    // Convention rompue après deux jours : l'attestation ne porte que les jours faits.
    let rompre = |etat: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE ent_stage SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(stage)
                .bind(etat)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    rompre("rompu").await;
    arret(Some(prevus[2])).await;
    let refaite = |motif: &str| PreparerAttestationBody {
        jours_absents: Some(vec![]),
        activites: None,
        motif_correction: Some(motif.into()),
    };
    let c = ent
        .preparer_attestation_stage_for_actor(&adm, stage, refaite("Rupture"), &moteur(), BASE)
        .await
        .unwrap();
    assert_eq!((c.jours_prevus, c.jours_effectifs), (2, 2));
    rompre("termine").await;
    arret(None).await;
    let b = ent
        .preparer_attestation_stage_for_actor(&adm, stage, refaite("Rétabli"), &moteur(), BASE)
        .await
        .unwrap();
    assert_eq!(b.jours_effectifs, 5);

    // Sur papier cette fois.
    let pdf = ent
        .pdf_attestation_stage_for_actor(&adm, stage)
        .await
        .unwrap();
    let scan = PapierAttestationBody {
        fichier_base64: base64::engine::general_purpose::STANDARD.encode(pdf),
    };
    ent.papier_attestation_stage_for_actor(&dir, stage, scan, &ctx)
        .await
        .unwrap();
    assert_eq!(
        ent.attestation_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .attestation
            .unwrap()
            .etat,
        "signee"
    );
    assert_eq!(coffre().await, 1);

    // Semaines : dues par la classe, certifiées par la direction seule.
    sqlx::query("UPDATE ent_eleve SET classe = '1MELEC' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .execute(&pool)
        .await
        .unwrap();
    ent.fixer_semaines_dues_stage_for_actor(&dir, "1MELEC", SemainesDuesBody { semaines: 6 })
        .await
        .unwrap();
    assert!(matches!(
        ent.certifier_decompte_stage_for_actor(&adm, cast.eleve_lea_id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.certifier_decompte_stage_for_actor(&dir, cast.eleve_lea_id)
        .await
        .unwrap();
    let t = ent
        .semaines_classe_stage_for_actor(&dir, "1MELEC")
        .await
        .unwrap();
    let ligne = t
        .eleves
        .iter()
        .find(|x| x.eleve_id == cast.eleve_lea_id)
        .unwrap();
    assert_eq!(
        (ligne.semaines_dixiemes, ligne.manquantes_dixiemes),
        (10, 50)
    );
    assert!(ligne.certifie_le.is_some() && !ligne.certification_perimee);

    // L'avis sur l'accueil : l'élève seul, une fois, lu en agrégat.
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND (eleve_id = $2 OR user_id = $3)")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(cast.cpe.user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(cast.cpe.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let eleve = Acteur {
        etablissement_id: etab,
        user_id: cast.cpe.user_id,
        role: "eleve",
    };
    let avis = AvisAccueilBody {
        accueil: 4,
        encadrement: 3,
        activites: 2,
        securite: 4,
        recommande: true,
        commentaire: Some("Bonne équipe".into()),
    };
    assert!(matches!(
        ent.evaluer_accueil_eleve_for_actor(&parent, stage, avis.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let mes = ent.mes_attestations_stage_for_actor(&eleve).await.unwrap();
    assert!(mes
        .iter()
        .any(|m| m.stage_id == stage && m.peut_evaluer_accueil));
    ent.evaluer_accueil_eleve_for_actor(&eleve, stage, avis.clone())
        .await
        .unwrap();
    assert!(ent
        .evaluer_accueil_eleve_for_actor(&eleve, stage, avis)
        .await
        .is_err());
    let agregat = ent.accueil_organismes_stage_for_actor(&dir).await.unwrap();
    assert_eq!(
        (
            agregat[0].reponses,
            agregat[0].accueil,
            agregat[0].recommandent
        ),
        (1, 40, 1)
    );
}
