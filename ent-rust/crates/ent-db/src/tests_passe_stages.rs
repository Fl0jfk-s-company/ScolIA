//! Passe de sécurité du 2026-12-25, stages : élève protégé, élève devenu majeur, responsable hors droit, convention
//! annulée et tuteur désactivé. Contre PostgreSQL (feature `labo`).

use crate::documents::{CachetEtablissement, ErreurCachet, Scelle};
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::eleve_confidentialite::PoserConfidentialite;
use crate::service::{EntDbError, PgEnt};
use crate::tests_stages_st1b::{corps_creation, corps_fiche, decor, labo, plage, semaine, Decor};
use crate::{Acteur, LaboCast};
use base64::Engine;
use chrono::Utc;
use domain_eleve::DomainError;
use ent_types::stages::*;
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

fn secretariat(c: &LaboCast) -> Acteur<'static> {
    Acteur {
        etablissement_id: c.etablissement_id,
        user_id: c.administratif.user_id,
        role: "administratif",
    }
}

/// Une convention émise, en attente de toutes ses signatures.
async fn convention_lancee(ent: &PgEnt, cast: &LaboCast, pool: &sqlx::PgPool) -> (Uuid, Decor) {
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    crate::tests_demandes::fiche(ent, etab, cast.direction.user_id, "direction", true).await;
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
    let mut s = ent
        .definir_horaires_stage_for_actor(etab, adm, "administratif", s.id, h)
        .await
        .unwrap();
    for vers in ["en_preparation", "a_valider"] {
        let b = TransitionStageBody {
            version: s.version,
            vers: vers.into(),
            motif: None,
        };
        s = ent
            .transition_stage_for_actor(etab, adm, "administratif", s.id, b)
            .await
            .unwrap();
    }
    let b = ValiderStageBody {
        version: s.version,
        signataire_agent_id: None,
    };
    ent.valider_stage_for_actor(&secretariat(cast), s.id, b, &contexte(), BASE)
        .await
        .expect("validation");
    (s.id, dec)
}

/// Signataire d'un rôle et jeton de son lien personnel, relu dans le coffre.
async fn lien_de(pool: &sqlx::PgPool, etab: Uuid, role: &str, nom: Option<&str>) -> (Uuid, String) {
    let (sid, scelle): (Uuid, Option<String>) = sqlx::query_as(
        "SELECT id, lien_scelle FROM ent_doc_signataire
          WHERE etablissement_id = $1 AND role = $2 AND ($3::text IS NULL OR externe_nom = $3) ORDER BY id LIMIT 1",
    )
    .bind(etab)
    .bind(role)
    .bind(nom)
    .fetch_one(pool)
    .await
    .unwrap();
    let jeton = crate::champs_chiffres::ChampsSensibles::depuis_env()
        .ouvrir(
            "ent_doc_signataire",
            "lien_scelle",
            sid,
            &scelle.expect("lien"),
        )
        .unwrap();
    (sid, jeton)
}

fn scan() -> Vec<u8> {
    ent_pdf::Document::new(ent_pdf::Meta::default()).octets()
}

#[tokio::test]
async fn le_dossier_d_un_eleve_protege_est_introuvable_pour_un_tiers() {
    let Some((ent, cast, pool)) = labo().await else {
        return;
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.direction.user_id,
    );
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(&cast, &dec))
        .await
        .unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: cast.eleve_lea_id,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: Some(jour),
            au: None,
            acteur: dir,
        },
        Utc::now(),
    )
    .await
    .unwrap();
    let filtre = FiltreStagesDossiers::default();
    let liste = ent
        .dossiers_stage_for_actor(etab, adm, "administratif", &filtre)
        .await
        .unwrap();
    assert!(liste.iter().all(|d| d.id != s.id), "{liste:?}");
    for r in [
        ent.dossier_stage_for_actor(etab, adm, "administratif", s.id)
            .await
            .map(|_| ()),
        ent.convention_stage_for_actor(&secretariat(&cast), s.id)
            .await
            .map(|_| ()),
    ] {
        assert!(
            matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
            "{r:?}"
        );
    }
    assert!(ent
        .dossiers_stage_for_actor(etab, dir, "direction", &filtre)
        .await
        .unwrap()
        .iter()
        .any(|d| d.id == s.id));
}

#[tokio::test]
async fn a_la_majorite_les_responsables_sortent_de_la_convention() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = secretariat(&cast);
    let (stage, _) = convention_lancee(&ent, &cast, &pool).await;
    let (responsable, jeton) = lien_de(&pool, etab, "titulaire", None).await;
    assert!(ent.lien_signature_stage(etab, &jeton).await.is_ok());

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = DATE '2000-01-15' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert!(ent.lien_signature_stage(etab, &jeton).await.is_err());
    let parent = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_lea.user_id,
        role: "parent",
    };
    assert!(ent
        .mes_conventions_stage_for_actor(&parent)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .deposer_papier_for_actor(&adm, responsable, &scan())
        .await
        .is_err());

    // La convention se termine sans la signature des responsables.
    let attendus: Vec<Uuid> = ent
        .convention_stage_for_actor(&adm, stage)
        .await
        .unwrap()
        .signataires
        .into_iter()
        .filter(|s| s.etat == "invite" && s.requis)
        .map(|s| s.id)
        .collect();
    assert!(!attendus.contains(&responsable));
    let corps = PapierConventionBody {
        signataires: attendus,
        fichier_base64: base64::engine::general_purpose::STANDARD.encode(scan()),
    };
    ent.papier_convention_stage_for_actor(&adm, stage, corps, &contexte(), BASE)
        .await
        .expect("papier");
    assert_eq!(
        ent.convention_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .etat,
        "signee"
    );
}

#[tokio::test]
async fn le_scan_d_un_responsable_hors_droit_ne_se_valide_plus() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = secretariat(&cast);
    let (stage, _) = convention_lancee(&ent, &cast, &pool).await;
    let (responsable, _) = lien_de(&pool, etab, "titulaire", None).await;
    ent.deposer_papier_for_actor(&adm, responsable, &scan())
        .await
        .expect("dépôt");
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = now(), suspension_motif = 'test' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    let r = ent
        .controler_papier_stage_for_actor(&adm, stage, responsable, None, &contexte(), BASE)
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(..))), "{r:?}");
    // Le scan peut toujours être écarté.
    ent.controler_papier_stage_for_actor(
        &adm,
        stage,
        responsable,
        Some("Droit suspendu".into()),
        &contexte(),
        BASE,
    )
    .await
    .expect("refus du scan");
}

#[tokio::test]
async fn tuteur_desactive_sans_lien_et_convention_annulee_sans_document_emis() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    let (stage, dec) = convention_lancee(&ent, &cast, &pool).await;
    let (_, jeton) = lien_de(&pool, etab, "externe", Some("Fred Weasley")).await;
    assert!(ent.lien_signature_stage(etab, &jeton).await.is_ok());
    let (version,): (i32,) =
        sqlx::query_as("SELECT version FROM ent_entreprise_contact WHERE id = $1")
            .bind(dec.tuteur)
            .fetch_one(&pool)
            .await
            .unwrap();
    ent.desactiver_contact_stage_for_actor(etab, adm, "administratif", dec.tuteur, version)
        .await
        .unwrap();
    assert!(ent.lien_signature_stage(etab, &jeton).await.is_err());

    let d = ent
        .dossier_stage_for_actor(etab, adm, "administratif", stage)
        .await
        .unwrap();
    let b = TransitionStageBody {
        version: d.version,
        vers: "a_corriger".into(),
        motif: Some("Tuteur parti".into()),
    };
    ent.transition_stage_for_actor(etab, adm, "administratif", stage, b)
        .await
        .expect("renvoi");
    let (etat,): (String,) = sqlx::query_as(
        "SELECT d.etat FROM ent_stage_convention v
           JOIN ent_doc_document d ON d.etablissement_id = v.etablissement_id AND d.id = v.document_id
          WHERE v.etablissement_id = $1 AND v.stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(etat, "annule");
}

async fn rendre_majeur(pool: &sqlx::PgPool, cast: &LaboCast) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = DATE '2000-01-15' WHERE etablissement_id = $1 AND id = $2")
        .bind(cast.etablissement_id)
        .bind(cast.eleve_lea_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// Le secrétariat enregistre la signature papier du chef si l'établissement le permet, et le chef en est averti ; il ne
/// manquait plus que les responsables : la convention se clôt à la majorité, sans être renvoyée.
#[tokio::test]
async fn papier_du_chef_sur_reglage_puis_cloture_a_la_majorite() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = secretariat(&cast);
    let (stage, _) = convention_lancee(&ent, &cast, &pool).await;
    let ouvrir = |oui: bool| {
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_booleen, version, socle_proprietaire)
             VALUES ($1, 'signatures.papier_chef_par_secretariat', 'booleen', $2, 1, 35)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_booleen = $2",
        )
        .bind(etab)
        .bind(oui)
    };
    let attendus = |role_chef: bool| {
        let (ent, adm) = (&ent, &adm);
        async move {
            let c = ent.convention_stage_for_actor(adm, stage).await.unwrap();
            c.signataires
                .into_iter()
                .filter(|s| {
                    s.etat == "invite"
                        && s.requis
                        && s.role != "titulaire"
                        && (s.role == "etablissement") == role_chef
                })
                .map(|s| s.id)
                .collect::<Vec<Uuid>>()
        }
    };
    let papier = |signataires: Vec<Uuid>| PapierConventionBody {
        signataires,
        fichier_base64: base64::engine::general_purpose::STANDARD.encode(scan()),
    };
    let autres = attendus(false).await;
    ent.papier_convention_stage_for_actor(&adm, stage, papier(autres), &contexte(), BASE)
        .await
        .expect("autres");
    let chef = attendus(true).await;
    assert_eq!(chef.len(), 1);

    ouvrir(false).execute(&pool).await.unwrap();
    let r = ent
        .papier_convention_stage_for_actor(&adm, stage, papier(chef.clone()), &contexte(), BASE)
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(..))), "{r:?}");
    assert_eq!(attendus(true).await, chef, "rien n'a été déposé");
    ouvrir(true).execute(&pool).await.unwrap();
    ent.papier_convention_stage_for_actor(&adm, stage, papier(chef), &contexte(), BASE)
        .await
        .expect("chef");
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'documents.signature_papier_chef'",
    )
    .bind(cast.direction.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(avis, 1);

    assert!(
        !ent.clore_convention_eleve_majeur_for_actor(&adm, &contexte(), stage, BASE)
            .await
            .unwrap(),
        "encore mineur"
    );
    rendre_majeur(&pool, &cast).await;
    assert!(ent
        .clore_convention_eleve_majeur_for_actor(&adm, &contexte(), stage, BASE)
        .await
        .unwrap());
    assert_eq!(
        ent.convention_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .etat,
        "signee"
    );
    assert!(
        !ent.clore_convention_eleve_majeur_for_actor(&adm, &contexte(), stage, BASE)
            .await
            .unwrap(),
        "une seule fois"
    );
}
