//! Mise à l'abri (socle 39, lot ST3a, R-SG28) : chaque canal vers l'organisme coupé, et les rôles refusés. Contre
//! PostgreSQL (feature `labo`).

use crate::documents::{CachetEtablissement, ErreurCachet, Scelle};
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::service::{EntDbError, PgEnt};
use crate::stages_convention::PortCourriel;
use crate::tests_stages_st1b::{corps_creation, corps_fiche, decor, labo, plage, semaine};
use crate::{Acteur, LaboCast};
use ent_types::stages::*;
use ent_types::stages_abri::*;
use ent_types::stages_incidents::ArretStageBody;
use uuid::Uuid;

const BASE: &str = "http://labo.test";
const ORGANISME: &str = "@wwws.example";

struct Cachet;
impl CachetEtablissement for Cachet {
    fn sceller(&self, _: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test".into(),
        })
    }
}

fn contexte() -> ContexteSignature<'static> {
    ContexteSignature {
        moteur: Moteur {
            rendu: &RenduPdfDocuments,
            cachet: &Cachet,
            url_verification: "http://labo.test/verifier",
        },
        horodatage: &HorodatageAucun,
    }
}

fn acteur(cast: &LaboCast, user_id: Uuid, role: &'static str) -> Acteur<'static> {
    Acteur {
        etablissement_id: cast.etablissement_id,
        user_id,
        role,
    }
}

/// Nombre de courriels partis, et ceux partis à l'organisme depuis un repère.
fn partis(ent: &PgEnt) -> usize {
    ent.mailer().dry_run_corps().len()
}

fn vers_organisme(ent: &PgEnt, depuis: usize) -> Vec<(String, String, String)> {
    ent.mailer()
        .dry_run_corps()
        .into_iter()
        .skip(depuis)
        .filter(|(a, ..)| a.ends_with(ORGANISME))
        .collect()
}

fn jeton_suivi(ent: &PgEnt) -> Option<String> {
    ent.mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .find_map(|(_, _, t)| {
            t.split("/web/suivi-stage/")
                .nth(1)
                .map(|x| x.chars().take(64).collect())
        })
}

fn refus_abri<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(&r, Err(EntDbError::Refus(_, m)) if m.contains("suspendus")),
        "{r:?}"
    );
}

#[tokio::test]
async fn abri_coupe_les_liens_de_signature_et_les_relances_puis_se_leve() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = acteur(&cast, cast.administratif.user_id, "administratif");
    let dir = acteur(&cast, cast.direction.user_id, "direction");
    let prof = acteur(&cast, cast.prof.user_id, "prof");

    crate::tests_demandes::fiche(&ent, etab, cast.direction.user_id, "direction", true).await;
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm.user_id, adm.role, corps_creation(&cast, &dec))
        .await
        .unwrap();
    let s = ent
        .modifier_dossier_stage_for_actor(etab, adm.user_id, adm.role, s.id, corps_fiche(1, &dec))
        .await
        .unwrap();
    let h = DefinirHorairesBody {
        version: s.version,
        semaine_type: semaine(vec![plage(9, 12), plage(13, 16)]),
        exceptions: vec![],
    };
    let mut s = ent
        .definir_horaires_stage_for_actor(etab, adm.user_id, adm.role, s.id, h)
        .await
        .unwrap();
    for vers in ["en_preparation", "a_valider"] {
        let b = TransitionStageBody {
            version: s.version,
            vers: vers.into(),
            motif: None,
        };
        s = ent
            .transition_stage_for_actor(etab, adm.user_id, adm.role, s.id, b)
            .await
            .unwrap();
    }
    let stage = s.id;
    let b = ValiderStageBody {
        version: s.version,
        signataire_agent_id: None,
    };
    ent.valider_stage_for_actor(&adm, stage, b, &contexte(), BASE)
        .await
        .expect("validation");

    let jeton_de = |role: &'static str, nom: Option<&'static str>| {
        let pool = pool.clone();
        async move {
            let (sid, scelle): (Uuid, Option<String>) = sqlx::query_as(
                "SELECT id, lien_scelle FROM ent_doc_signataire
                  WHERE etablissement_id = $1 AND role = $2 AND ($3::text IS NULL OR externe_nom = $3) ORDER BY id LIMIT 1",
            )
            .bind(etab)
            .bind(role)
            .bind(nom)
            .fetch_one(&pool)
            .await
            .unwrap();
            let j = crate::champs_chiffres::ChampsSensibles::depuis_env()
                .ouvrir(
                    "ent_doc_signataire",
                    "lien_scelle",
                    sid,
                    &scelle.expect("lien"),
                )
                .unwrap();
            (sid, j)
        }
    };
    let (sid, organisme) = jeton_de("externe", Some("Fred Weasley")).await;
    let (_, famille) = jeton_de("titulaire", None).await;
    assert!(ent.lien_signature_stage(etab, &organisme).await.is_ok());

    // Ni le secrétariat ni un professeur sans lien ne voient ni ne déclenchent.
    for a in [&adm, &prof] {
        assert!(matches!(
            ent.abri_stage_for_actor(a, stage).await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.declencher_abri_stage_for_actor(a, stage).await,
            Err(EntDbError::Forbidden)
        ));
    }
    let repere = partis(&ent);
    ent.declencher_abri_stage_for_actor(&dir, stage)
        .await
        .unwrap();
    // Une seconde fois : sans effet.
    ent.declencher_abri_stage_for_actor(&dir, stage)
        .await
        .unwrap();

    // Lien de signature : lecture, PDF, code, signature, papier, et la route générique des signataires externes.
    assert!(ent.lien_signature_stage(etab, &organisme).await.is_err());
    assert!(ent.lien_pdf_stage(etab, &organisme).await.is_err());
    assert!(ent
        .lien_demander_code_stage(etab, &organisme)
        .await
        .is_err());
    assert!(ent
        .externe_demander_code(etab, &organisme, &PortCourriel(&ent))
        .await
        .is_err());
    assert!(ent
        .externe_signer_code(etab, &contexte(), &organisme, Uuid::new_v4(), "000000")
        .await
        .is_err());
    assert!(ent
        .lien_deposer_papier_stage(
            etab,
            &organisme,
            PapierLienBody {
                fichier_base64: String::new()
            }
        )
        .await
        .is_err());
    // La famille, elle, signe toujours.
    assert!(ent.lien_signature_stage(etab, &famille).await.is_ok());

    // Relance ciblée refusée, relance générale sans rien vers l'organisme.
    refus_abri(
        ent.relancer_convention_stage_for_actor(
            &adm,
            stage,
            RelanceConventionBody {
                signataire_id: Some(sid),
            },
            BASE,
        )
        .await,
    );
    ent.relancer_convention_stage_for_actor(
        &adm,
        stage,
        RelanceConventionBody {
            signataire_id: None,
        },
        BASE,
    )
    .await
    .unwrap();
    assert!(vers_organisme(&ent, repere).is_empty());

    // Le message neutre ne part que sur le geste de la direction, et ne dit aucun motif.
    let vu = ent.abri_stage_for_actor(&dir, stage).await.unwrap();
    assert!(vu.actif && !vu.automatique && vu.peut_agir && vu.prevenu_le.is_none());
    assert!(vu.destinataires.iter().any(|a| a.ends_with(ORGANISME)));
    assert!(matches!(
        ent.prevenir_organisme_abri_stage_for_actor(
            &adm,
            stage,
            PrevenirOrganismeBody { par_courriel: true }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.prevenir_organisme_abri_stage_for_actor(
        &dir,
        stage,
        PrevenirOrganismeBody { par_courriel: true },
    )
    .await
    .unwrap();
    let neutres = vers_organisme(&ent, repere);
    assert!(!neutres.is_empty());
    for (_, sujet, corps) in &neutres {
        let tout = format!("{sujet} {corps}").to_lowercase();
        for mot in ["signalement", "violence", "harcèlement", "danger", "/web/"] {
            assert!(!tout.contains(mot), "{mot} : {tout}");
        }
    }
    assert!(ent
        .abri_stage_for_actor(&dir, stage)
        .await
        .unwrap()
        .prevenu_le
        .is_some());

    // Levée : direction seule, motif obligatoire ; les liens reprennent.
    let motif = |m: &str| LeverAbriBody { motif: m.into() };
    assert!(matches!(
        ent.lever_abri_stage_for_actor(&adm, stage, motif("x"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .lever_abri_stage_for_actor(&dir, stage, motif("  "))
        .await
        .is_err());
    ent.lever_abri_stage_for_actor(&dir, stage, motif("Erreur de dossier"))
        .await
        .unwrap();
    assert!(!ent.abri_stage_for_actor(&dir, stage).await.unwrap().actif);
    assert!(ent.lien_signature_stage(etab, &organisme).await.is_ok());
}

#[tokio::test]
async fn signalement_protege_met_a_l_abri_tout_le_suivi() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = acteur(&cast, cast.administratif.user_id, "administratif");
    let dir = acteur(&cast, cast.direction.user_id, "direction");
    let prof = acteur(&cast, cast.prof.user_id, "prof");
    let parent = acteur(&cast, cast.parent_lea.user_id, "parent");

    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm.user_id, adm.role, corps_creation(&cast, &dec))
        .await
        .unwrap();
    let s = ent
        .modifier_dossier_stage_for_actor(etab, adm.user_id, adm.role, s.id, corps_fiche(1, &dec))
        .await
        .unwrap();
    let stage = s.id;
    sqlx::query("UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();
    let personne: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(prof.user_id)
            .fetch_optional(&pool)
            .await
            .unwrap();
    let referent = match personne {
        Some((p,)) => p,
        None => {
            sqlx::query(
                "UPDATE ent_personne SET user_id = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(dec.referent)
            .bind(prof.user_id)
            .execute(&pool)
            .await
            .unwrap();
            dec.referent
        }
    };
    sqlx::query(
        "UPDATE ent_stage SET referent_personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .bind(referent)
    .execute(&pool)
    .await
    .unwrap();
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
    let eleve = acteur(&cast, cast.cpe.user_id, "eleve");

    ent.envoyer_lien_tuteur_for_actor(&prof, stage, BASE)
        .await
        .unwrap();
    let j = jeton_suivi(&ent).expect("lien du tuteur");
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_ok());

    let repere = partis(&ent);
    ent.alerter_mon_stage_for_actor(
        &eleve,
        stage,
        SignalerStageBody {
            type_signalement: "protege".into(),
            jour: None,
            heure: None,
            motif: Some("Propos et gestes déplacés".into()),
        },
    )
    .await
    .unwrap();

    // Coupé sans geste humain : page, signalements, évaluation, attestation.
    let absence = SignalerStageBody {
        type_signalement: "absence".into(),
        jour: Some(crate::tests_stages_st1b::d(2098, 12, 9)),
        heure: None,
        motif: None,
    };
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());
    assert!(ent.lien_tuteur_signaler(etab, &j, absence).await.is_err());
    assert!(ent
        .lien_tuteur_evaluer(
            etab,
            &j,
            EvaluerStageBody {
                niveaux: vec![],
                commentaire: None
            }
        )
        .await
        .is_err());
    assert!(ent.lien_attestation_stage(etab, &j).await.is_err());
    assert!(ent.lien_attestation_pdf_stage(etab, &j).await.is_err());
    assert!(ent.lien_attestation_code_stage(etab, &j).await.is_err());
    // Plus aucun lien ne part, ni à la main ni avec une demande d'évaluation.
    refus_abri(ent.envoyer_lien_tuteur_for_actor(&prof, stage, BASE).await);
    refus_abri(
        ent.demander_evaluation_stage_for_actor(
            &prof,
            stage,
            DemanderEvaluationStageBody {
                elements: vec![Uuid::new_v4()],
            },
            BASE,
        )
        .await,
    );

    // Le référent et la direction sont prévenus, sans le texte saisi.
    let mails: Vec<_> = ent
        .mailer()
        .dry_run_corps()
        .into_iter()
        .skip(repere)
        .collect();
    assert!(!mails.is_empty(), "personne n'a été prévenu");
    assert!(mails.iter().all(|(_, _, t)| !t.contains("gestes")));

    // Lecture : référent et direction ; ni le secrétariat ni la famille.
    let vu = ent.abri_stage_for_actor(&prof, stage).await.unwrap();
    assert!(vu.actif && vu.automatique && !vu.peut_agir);
    for a in [&adm, &parent] {
        assert!(matches!(
            ent.abri_stage_for_actor(a, stage).await,
            Err(EntDbError::Forbidden)
        ));
    }
    // Le référent voit, la direction seule agit.
    assert!(matches!(
        ent.lever_abri_stage_for_actor(&prof, stage, LeverAbriBody { motif: "x".into() })
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Une rupture ne prévient pas l'organisme d'elle-même.
    let au = s.au.unwrap();
    ent.arreter_stage_for_actor(
        &dir,
        stage,
        "rupture",
        ArretStageBody {
            motif_code: "violence_harcelement".into(),
            date: Some(au - chrono::Duration::days(1)),
        },
    )
    .await
    .unwrap();
    assert!(
        vers_organisme(&ent, repere).is_empty(),
        "rien vers l'organisme"
    );
}

#[tokio::test]
async fn reglages_de_l_abri_reserves_a_la_direction() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = acteur(&cast, cast.administratif.user_id, "administratif");
    let dir = acteur(&cast, cast.direction.user_id, "direction");
    assert_eq!(
        ent.reglages_abri_for_actor(&dir)
            .await
            .unwrap()
            .numero_national,
        "119"
    );
    let b = ReglagesAbriDto {
        numero_national: "3018".into(),
        astreinte_courriel: Some("astreinte@ecole.example".into()),
        astreinte_telephone: Some("06 00 00 00 00".into()),
    };
    assert!(matches!(
        ent.modifier_reglages_abri_for_actor(&adm, b.clone()).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .modifier_reglages_abri_for_actor(
            &dir,
            ReglagesAbriDto {
                numero_national: "12".into(),
                ..b.clone()
            }
        )
        .await
        .is_err());
    assert_eq!(
        ent.modifier_reglages_abri_for_actor(&dir, b.clone())
            .await
            .unwrap(),
        b
    );
    let mut tx = crate::tenant_tx::TenantTx::begin(&pool, etab)
        .await
        .unwrap();
    let m = crate::stages_abri::message_urgence(&mut tx, etab)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    for attendu in ["17", "112", "3018", "06 00 00 00 00"] {
        assert!(m.contains(attendu), "{m}");
    }
}
