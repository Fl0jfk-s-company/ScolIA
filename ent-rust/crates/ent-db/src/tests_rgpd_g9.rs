//! Socle 27, palier G9 : questionnaire pré-rempli, AIPD assistée (rédaction, liens, validation, révision), revue
//! annuelle et rapport annuel. Base exigée sous `CI` ou `ENT_EXIGER_BASE` (RG-D03). Chaque test a son propre
//! établissement de labo ; aucun ne lit la liste globale des sous-traitants autrement qu'en comptant.

use super::*;
use crate::conformite_aipd::{SaisiePointRevue, ValeurReponse, QUESTIONS};
use sqlx::Row;
use uuid::Uuid;

const DIR: &str = "direction";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {
    })
    .await;
    Some((ent, cast))
}

fn non() -> Option<ValeurReponse> {
    Some(ValeurReponse::Code("non".into()))
}

fn oui() -> Option<ValeurReponse> {
    Some(ValeurReponse::Code("oui".into()))
}

/// Répond « non » à toutes les questions oui / non encore à répondre.
async fn repondre_tout_non(ent: &PgEnt, etab: Uuid, dir: Uuid) {
    let q = ent.questionnaire_conformite(etab, dir, DIR).await.unwrap();
    for x in q.questions.iter().filter(|x| x.statut == "a_repondre") {
        if QUESTIONS.iter().any(|qq| {
            qq.code == x.code && qq.type_question == crate::conformite_aipd::TypeQuestion::OuiNon
        }) {
            ent.repondre_question(etab, dir, DIR, x.code, non())
                .await
                .unwrap_or_else(|e| panic!("{} : {e}", x.code));
        }
    }
}

async fn module_sante(ent: &PgEnt, cast: &LaboCast, actif: bool) {
    // Socle 34, lot S1 : l'administrateur n'ouvre plus le module ; N-1 de labo (attestation fictive) ou retour en N-0.
    ent.sante_niveau_labo(cast.etablissement_id, actif)
        .await
        .expect("module santé");
}

#[tokio::test]
async fn g9_questionnaire_pre_rempli_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    module_sante(&ent, &cast, false).await;
    for (u, role) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        assert!(matches!(
            ent.questionnaire_conformite(etab, u, role).await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.repondre_question(etab, u, role, "biometrie", oui())
                .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.etat_aipd(etab, u, role).await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.rapport_annuel_conformite(etab, u, role, None).await,
            Err(EntDbError::Forbidden)
        ));
    }
    // Gouvernance non posée : le profil n'est qu'une valeur par défaut, il n'est pas « connu » (M5) ; il ne se
    // saisit pas ici pour autant (sa source est la gouvernance), et la reprise se fait à l'étape « profil ».
    let q = ent.questionnaire_conformite(etab, dir, DIR).await.unwrap();
    assert_eq!(q.etape_courante, "profil");
    assert!(q
        .questions
        .iter()
        .any(|x| x.code == "profil_etablissement" && x.statut == "a_repondre"));
    assert!(matches!(
        ent.repondre_question(
            etab,
            dir,
            DIR,
            "profil_etablissement",
            Some(ValeurReponse::Texte("public".into()))
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Gouvernance posée (DPO désigné) : le profil et le DPO sont connus, on reprend aux traitements sensibles.
    ent.designer_dpo(etab, dir, DIR, "DPO de labo", "dpo@labo.test", true)
        .await
        .unwrap();
    let q = ent.questionnaire_conformite(etab, dir, DIR).await.unwrap();
    assert_eq!(q.etape_courante, "traitements_sensibles");
    assert!(q
        .questions
        .iter()
        .any(|x| x.code == "profil_etablissement" && x.statut == "connu"));
    assert!(q
        .questions
        .iter()
        .any(|x| x.code == "sante" && x.statut == "a_repondre"));
    // Une question connue n'est pas redemandée.
    assert!(matches!(
        ent.repondre_question(etab, dir, DIR, "dpo_designe", oui())
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Type et question contrôlés.
    assert!(matches!(
        ent.repondre_question(etab, dir, DIR, "biometrie", Some(ValeurReponse::Nombre(3)))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.repondre_question(etab, dir, DIR, "inconnue", oui())
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let q = ent
        .repondre_question(etab, dir, DIR, "biometrie", oui())
        .await
        .unwrap();
    assert!(q
        .questions
        .iter()
        .any(|x| x.code == "biometrie" && x.statut == "repondu"));
    // Réponse modifiée puis effacée : une seule ligne, puis aucune.
    ent.repondre_question(etab, dir, DIR, "biometrie", non())
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM rgp_questionnaire_reponse WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    let q = ent
        .repondre_question(etab, dir, DIR, "biometrie", None)
        .await
        .unwrap();
    assert!(q
        .questions
        .iter()
        .any(|x| x.code == "biometrie" && x.statut == "a_repondre"));
    // Nombre et texte.
    ent.repondre_question(
        etab,
        dir,
        DIR,
        "nombre_personnels",
        Some(ValeurReponse::Nombre(85)),
    )
    .await
    .unwrap();
    ent.repondre_question(
        etab,
        dir,
        DIR,
        "mesures_complementaires",
        Some(ValeurReponse::Texte(
            "  Armoire forte au secrétariat.  ".into(),
        )),
    )
    .await
    .unwrap();
    // Module santé actif : la question santé devient connue et n'est plus saisissable.
    module_sante(&ent, &cast, true).await;
    let q = ent.questionnaire_conformite(etab, dir, DIR).await.unwrap();
    assert!(q
        .questions
        .iter()
        .any(|x| x.code == "sante" && x.statut == "connu"));
    assert!(matches!(
        ent.repondre_question(etab, dir, DIR, "sante", non()).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    repondre_tout_non(&ent, etab, dir).await;
    let q = ent.questionnaire_conformite(etab, dir, DIR).await.unwrap();
    assert_eq!(q.etape_courante, "synthese");
    assert_eq!(q.nb_a_repondre, 0);
}

#[tokio::test]
async fn g9_aipd_redaction_validation_revision() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    module_sante(&ent, &cast, false).await;
    ent.initialiser_registre(etab, dir, DIR).await.unwrap();
    // Avant le questionnaire : deux critères déduits (évaluation, mineurs) suffisent, l'AIPD est requise.
    let e = ent.etat_aipd(etab, dir, DIR).await.unwrap();
    assert!(e.requise);
    assert_eq!(e.nb_remplis, 2);
    assert!(!e.a_declarer.is_empty());
    assert!(!e.texte.to_lowercase().contains("est conforme"));
    assert!(matches!(
        ent.rediger_aipd(etab, dir, DIR, None).await,
        Err(EntDbError::ConflitDossierDetail(_))
    ));
    let points = ent.points_ouverts(etab, dir, DIR).await.unwrap().points;
    assert!(points.iter().any(|p| p.code == "aipd_non_validee"));
    assert!(points.iter().any(|p| p.code == "questionnaire_incomplet"));
    repondre_tout_non(&ent, etab, dir).await;
    // Rédaction : brouillon, critères figés, fiches concernées liées d'office.
    let e = ent
        .rediger_aipd(etab, dir, DIR, Some("Registre papier sous clé."))
        .await
        .unwrap();
    let b = e.brouillon.clone().expect("brouillon");
    assert_eq!(b.version, 1);
    assert_eq!(b.criteres.len(), 9);
    assert!(b.a_jour);
    assert!(b.traitements.iter().any(|t| t == "evaluations_bulletins"));
    assert!(
        !b.traitements.iter().any(|t| t == "sante"),
        "module santé inactif"
    );
    // Recalcul du brouillon : même version, pas de doublon de critères, mesures locales gardées (M1).
    let e = ent.rediger_aipd(etab, dir, DIR, None).await.unwrap();
    assert_eq!(e.brouillon.as_ref().unwrap().version, 1);
    assert_eq!(e.brouillon.as_ref().unwrap().criteres.len(), 9);
    assert_eq!(
        e.brouillon.as_ref().unwrap().mesures_locales.as_deref(),
        Some("Registre papier sous clé.")
    );
    // Validation : droit `conformite.valider` (le professeur ne l'a pas).
    assert!(matches!(
        ent.valider_aipd(etab, cast.prof.user_id, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    let e = ent.valider_aipd(etab, dir, DIR).await.unwrap();
    assert!(e.brouillon.is_none());
    let v = e.en_vigueur.clone().expect("en vigueur");
    assert_eq!((v.version, v.etat.as_str(), v.a_jour), (1, "validee", true));
    let docs = ent.documents_conformite(etab, dir, DIR).await.unwrap();
    assert!(docs
        .iter()
        .any(|(c, _, etat)| c == "aipd" && etat == "valide"));
    assert!(!ent
        .points_ouverts(etab, dir, DIR)
        .await
        .unwrap()
        .points
        .iter()
        .any(|p| p.code.starts_with("aipd")));
    assert_eq!(ent.reviser_aipd_si_change(etab).await.unwrap(), None);
    // La version validée est figée, critères compris (base, propriétaire).
    let err = sqlx::query("UPDATE rgp_aipd SET mesures_locales = 'x' WHERE id = $1")
        .bind(v.id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("figée"), "{err}");
    let err = sqlx::query("UPDATE rgp_aipd_critere SET rempli = NOT rempli WHERE aipd_id = $1")
        .bind(v.id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("brouillon"), "{err}");
    assert!(sqlx::query("DELETE FROM rgp_aipd WHERE id = $1")
        .bind(v.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Le module santé s'active : la version n'est plus à jour, la révision pose « module_active ».
    module_sante(&ent, &cast, true).await;
    let e = ent.etat_aipd(etab, dir, DIR).await.unwrap();
    assert!(!e.en_vigueur.as_ref().unwrap().a_jour);
    assert!(e.traitements_concernes.contains(&"sante"));
    assert!(ent
        .points_ouverts(etab, dir, DIR)
        .await
        .unwrap()
        .points
        .iter()
        .any(|p| p.code == "aipd_a_revoir"));
    assert_eq!(
        ent.reviser_aipd_si_change(etab).await.unwrap().as_deref(),
        Some("module_active")
    );
    assert_eq!(
        ent.reviser_aipd_si_change(etab).await.unwrap(),
        None,
        "idempotent"
    );
    let e = ent.etat_aipd(etab, dir, DIR).await.unwrap();
    assert_eq!(e.en_vigueur.as_ref().unwrap().etat, "a_revoir");
    // Contre-revue M3 : la base ne laisse pas une version « à revoir » redevenir « validée » sans nouvelle
    // validation, ni le rédacteur d'une version non brouillon se réécrire.
    let err = sqlx::query("UPDATE rgp_aipd SET etat = 'validee' WHERE id = $1")
        .bind(v.id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("figée"), "{err}");
    let err = sqlx::query("UPDATE rgp_aipd SET redige_par_compte_id = $2 WHERE id = $1")
        .bind(v.id)
        .bind(cast.prof.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("figée"), "{err}");
    // Nouvelle rédaction puis validation : la version 1 est remplacée.
    let e = ent.rediger_aipd(etab, dir, DIR, None).await.unwrap();
    assert_eq!(e.brouillon.as_ref().unwrap().version, 2);
    assert!(e
        .brouillon
        .as_ref()
        .unwrap()
        .traitements
        .iter()
        .any(|t| t == "sante"));
    // Un critère change après la rédaction : la validation est refusée tant que le brouillon n'est pas recalculé.
    ent.repondre_question(etab, dir, DIR, "videosurveillance", oui())
        .await
        .unwrap();
    assert!(matches!(
        ent.valider_aipd(etab, dir, DIR).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Le recalcul lie aussi la fiche nouvellement concernée (vidéosurveillance → comptes et sécurité, M2).
    let e = ent.rediger_aipd(etab, dir, DIR, None).await.unwrap();
    assert!(e.traitements_concernes.contains(&"comptes_securite"));
    assert!(e
        .brouillon
        .as_ref()
        .unwrap()
        .traitements
        .iter()
        .any(|t| t == "comptes_securite"));
    let e = ent.valider_aipd(etab, dir, DIR).await.unwrap();
    assert_eq!(e.en_vigueur.as_ref().unwrap().version, 2);
    assert!(e
        .en_vigueur
        .as_ref()
        .unwrap()
        .traitements
        .iter()
        .any(|t| t == "comptes_securite"));
    let etats: Vec<(i32, String)> = sqlx::query(
        "SELECT version, etat FROM rgp_aipd WHERE etablissement_id = $1 ORDER BY version",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get("version"), r.get("etat")))
    .collect();
    assert_eq!(
        etats,
        vec![(1, "remplacee".to_string()), (2, "validee".to_string())]
    );
}

#[tokio::test]
async fn g9_lier_une_fiche_a_l_aipd() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    module_sante(&ent, &cast, false).await;
    ent.initialiser_registre(etab, dir, DIR).await.unwrap();
    assert!(matches!(
        ent.lier_traitement_aipd(etab, dir, DIR, "communication", true)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    repondre_tout_non(&ent, etab, dir).await;
    ent.rediger_aipd(etab, dir, DIR, None).await.unwrap();
    assert!(matches!(
        ent.lier_traitement_aipd(etab, dir, DIR, "inconnu", true)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let e = ent
        .lier_traitement_aipd(etab, dir, DIR, "communication", true)
        .await
        .unwrap();
    assert!(e
        .brouillon
        .as_ref()
        .unwrap()
        .traitements
        .iter()
        .any(|t| t == "communication"));
    // Lier deux fois ne duplique pas.
    ent.lier_traitement_aipd(etab, dir, DIR, "communication", true)
        .await
        .unwrap();
    // Délier toutes les fiches : la validation d'une AIPD requise est refusée.
    let liees = ent
        .etat_aipd(etab, dir, DIR)
        .await
        .unwrap()
        .brouillon
        .unwrap()
        .traitements;
    for t in &liees {
        ent.lier_traitement_aipd(etab, dir, DIR, t, false)
            .await
            .unwrap();
    }
    assert!(matches!(
        ent.valider_aipd(etab, dir, DIR).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.lier_traitement_aipd(etab, dir, DIR, "evaluations_bulletins", true)
        .await
        .unwrap();
    // Une réponse « non » effacée après la rédaction laisse l'empreinte inchangée : la validation est refusée
    // tant que la question reste à renseigner (F1).
    ent.repondre_question(etab, dir, DIR, "grande_echelle", None)
        .await
        .unwrap();
    assert!(
        ent.etat_aipd(etab, dir, DIR)
            .await
            .unwrap()
            .brouillon
            .unwrap()
            .a_jour
    );
    assert!(matches!(
        ent.valider_aipd(etab, dir, DIR).await,
        Err(EntDbError::ConflitDossierDetail(_))
    ));
    ent.repondre_question(etab, dir, DIR, "grande_echelle", non())
        .await
        .unwrap();
    ent.valider_aipd(etab, dir, DIR).await.unwrap();
    // Une fois validée, plus de lien possible (aucun brouillon).
    assert!(matches!(
        ent.lier_traitement_aipd(etab, dir, DIR, "communication", true)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn g9_revue_annuelle_et_rapport() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    ent.initialiser_registre(etab, dir, DIR).await.unwrap();
    let p = ent.preparer_revue_annuelle(etab, dir, DIR).await.unwrap();
    assert_eq!(p.faits.len(), 4);
    assert!(p.faite.is_none());
    let point = |code, constat, commentaire| SaisiePointRevue {
        code,
        constat,
        commentaire,
    };
    let complets = [
        point("habilitations", "revu_sans_suite", None),
        point(
            "regles_conservation",
            "suite_a_donner",
            Some("Valider les durées avec le DPO."),
        ),
        point("soustraitants", "revu_sans_suite", None),
        point("aipd", "revu_sans_suite", None),
    ];
    // Droit `conformite.valider`.
    assert!(matches!(
        ent.enregistrer_revue_annuelle(etab, cast.prof.user_id, "prof", &complets, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Trois points seulement, un point en double, une suite sans commentaire : refusés.
    assert!(matches!(
        ent.enregistrer_revue_annuelle(etab, dir, DIR, &complets[..3], None)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let double = [complets[0], complets[0], complets[2], complets[3]];
    assert!(matches!(
        ent.enregistrer_revue_annuelle(etab, dir, DIR, &double, None)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let sans_com = [
        complets[0],
        point("regles_conservation", "suite_a_donner", Some("  ")),
        complets[2],
        complets[3],
    ];
    assert!(matches!(
        ent.enregistrer_revue_annuelle(etab, dir, DIR, &sans_com, None)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let r = ent
        .enregistrer_revue_annuelle(
            etab,
            dir,
            DIR,
            &complets,
            Some("Revue faite en conseil de direction."),
        )
        .await
        .unwrap();
    assert_eq!(r.points.len(), 4);
    assert_eq!(r.points[0].code, "habilitations");
    assert!(matches!(
        ent.enregistrer_revue_annuelle(etab, dir, DIR, &complets, None)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let p = ent.preparer_revue_annuelle(etab, dir, DIR).await.unwrap();
    assert!(p.faite.is_some());
    // Revue figée en base.
    assert!(sqlx::query(
        "UPDATE rgp_revue_annuelle SET observations = 'x' WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Rapport annuel : des chiffres, jamais « conforme ».
    let rap = ent
        .rapport_annuel_conformite(etab, dir, DIR, None)
        .await
        .unwrap();
    assert!(rap.revue_faite);
    assert_eq!(rap.annee_scolaire, p.annee_scolaire);
    assert!(rap.fiches_actives > 0);
    assert_eq!(rap.fiches_validees, 0);
    assert!(rap.texte.contains("ne vaut pas attestation"));
    assert!(!rap.texte.to_lowercase().contains("est conforme"));
    assert!(matches!(
        ent.rapport_annuel_conformite(etab, dir, DIR, Some(p.annee_scolaire + 1))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let passe = ent
        .rapport_annuel_conformite(etab, dir, DIR, Some(p.annee_scolaire - 1))
        .await
        .unwrap();
    assert!(!passe.revue_faite);
    // L'état courant est daté : il n'est pas présenté comme celui de l'année passée (M4).
    assert!(passe.texte.contains("État au"));
    assert!(passe
        .texte
        .contains(&passe.etat_au.format("%d/%m/%Y").to_string()));
}

/// E1 : santé déclarée « oui » (infirmerie, PAI papier), AIPD validée, puis module santé activé. Le critère
/// « données sensibles » reste rempli, mais la fiche santé devient concernée : la version validée n'est plus à
/// jour, un point « à revoir » s'ouvre et la révision pose `module_active`.
#[tokio::test]
async fn g9_sante_declaree_puis_module_active_rouvre_l_aipd() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    module_sante(&ent, &cast, false).await;
    ent.initialiser_registre(etab, dir, DIR).await.unwrap();
    ent.repondre_question(etab, dir, DIR, "sante", oui())
        .await
        .unwrap();
    repondre_tout_non(&ent, etab, dir).await;
    let e = ent.rediger_aipd(etab, dir, DIR, None).await.unwrap();
    assert!(e
        .criteres
        .iter()
        .any(|c| c.code == "donnees_sensibles" && c.rempli && c.source == "declare"));
    assert!(!e.traitements_concernes.contains(&"sante"));
    let e = ent.valider_aipd(etab, dir, DIR).await.unwrap();
    assert!(e.en_vigueur.as_ref().unwrap().a_jour);
    assert_eq!(ent.reviser_aipd_si_change(etab).await.unwrap(), None);
    module_sante(&ent, &cast, true).await;
    let e = ent.etat_aipd(etab, dir, DIR).await.unwrap();
    assert!(e
        .criteres
        .iter()
        .any(|c| c.code == "donnees_sensibles" && c.rempli && c.source == "deduit"));
    assert!(e.traitements_concernes.contains(&"sante"));
    assert!(
        !e.en_vigueur.as_ref().unwrap().a_jour,
        "la fiche santé n'est pas couverte"
    );
    assert!(ent
        .points_ouverts(etab, dir, DIR)
        .await
        .unwrap()
        .points
        .iter()
        .any(|p| p.code == "aipd_a_revoir"));
    assert_eq!(
        ent.reviser_aipd_si_change(etab).await.unwrap().as_deref(),
        Some("module_active")
    );
    let e = ent.etat_aipd(etab, dir, DIR).await.unwrap();
    assert_eq!(e.en_vigueur.as_ref().unwrap().etat, "a_revoir");
}

/// F10 : droits sur toutes les fonctions publiques (professeur, parent), puis cloisonnement : ce que la direction
/// de A répond, rédige et valide n'apparaît pas chez B. Le rôle d'un compte sur un autre établissement que le
/// sien est vérifié en amont (session) : les droits par défaut du modèle suivent le rôle de base, comme ailleurs
/// dans les tests de labo, d'où un contrôle par les données et non par `Forbidden`.
#[tokio::test]
async fn g9_droits_complets_et_inter_etablissements() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let autre = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    assert_ne!(autre.etablissement_id, etab);
    let points = [
        SaisiePointRevue {
            code: "habilitations",
            constat: "revu_sans_suite",
            commentaire: None,
        },
        SaisiePointRevue {
            code: "regles_conservation",
            constat: "revu_sans_suite",
            commentaire: None,
        },
        SaisiePointRevue {
            code: "soustraitants",
            constat: "revu_sans_suite",
            commentaire: None,
        },
        SaisiePointRevue {
            code: "aipd",
            constat: "revu_sans_suite",
            commentaire: None,
        },
    ];
    for (u, role) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        let refuse = |r: Result<(), EntDbError>, f: &str| {
            assert!(
                matches!(r, Err(EntDbError::Forbidden)),
                "{role} / {f} : {r:?}"
            );
        };
        refuse(
            ent.questionnaire_conformite(etab, u, role)
                .await
                .map(|_| ()),
            "questionnaire_conformite",
        );
        refuse(
            ent.repondre_question(etab, u, role, "biometrie", oui())
                .await
                .map(|_| ()),
            "repondre_question",
        );
        refuse(ent.etat_aipd(etab, u, role).await.map(|_| ()), "etat_aipd");
        refuse(
            ent.rediger_aipd(etab, u, role, None).await.map(|_| ()),
            "rediger_aipd",
        );
        refuse(
            ent.lier_traitement_aipd(etab, u, role, "communication", true)
                .await
                .map(|_| ()),
            "lier_traitement_aipd",
        );
        refuse(
            ent.valider_aipd(etab, u, role).await.map(|_| ()),
            "valider_aipd",
        );
        refuse(
            ent.preparer_revue_annuelle(etab, u, role).await.map(|_| ()),
            "preparer_revue_annuelle",
        );
        refuse(
            ent.enregistrer_revue_annuelle(etab, u, role, &points, None)
                .await
                .map(|_| ()),
            "enregistrer_revue_annuelle",
        );
        refuse(
            ent.rapport_annuel_conformite(etab, u, role, None)
                .await
                .map(|_| ()),
            "rapport_annuel_conformite",
        );
    }
    // Rien n'a été écrit chez A par ces refus.
    for table in [
        "rgp_questionnaire_reponse",
        "rgp_aipd",
        "rgp_revue_annuelle",
    ] {
        let n: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {table} WHERE etablissement_id = $1"
        ))
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    // A répond, rédige et valide ; B ne voit rien de tout cela.
    let (etab_b, dir_b) = (autre.etablissement_id, autre.direction.user_id);
    module_sante(&ent, &cast, false).await;
    ent.initialiser_registre(etab, dir, DIR).await.unwrap();
    repondre_tout_non(&ent, etab, dir).await;
    ent.rediger_aipd(etab, dir, DIR, Some("Mesures de A."))
        .await
        .unwrap();
    ent.valider_aipd(etab, dir, DIR).await.unwrap();
    let q_b = ent
        .questionnaire_conformite(etab_b, dir_b, DIR)
        .await
        .unwrap();
    assert!(q_b.questions.iter().all(|x| x.statut != "repondu"));
    let e_b = ent.etat_aipd(etab_b, dir_b, DIR).await.unwrap();
    assert!(e_b.brouillon.is_none() && e_b.en_vigueur.is_none());
    assert!(!e_b.a_declarer.is_empty());
    assert!(matches!(
        ent.rediger_aipd(etab_b, dir_b, DIR, None).await,
        Err(EntDbError::ConflitDossierDetail(_))
    ));
    assert!(matches!(
        ent.lier_traitement_aipd(etab_b, dir_b, DIR, "communication", true)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.valider_aipd(etab_b, dir_b, DIR).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let rap_b = ent
        .rapport_annuel_conformite(etab_b, dir_b, DIR, None)
        .await
        .unwrap();
    assert_eq!(rap_b.aipd, "requise, non validée");
    let n_b: i64 = sqlx::query_scalar("SELECT count(*) FROM rgp_aipd WHERE etablissement_id = $1")
        .bind(etab_b)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n_b, 0);
}

/// F10 (e) : chiffres des demandes du rapport, sur l'année scolaire passée (toutes les dates y sont échues) :
/// une close dans le délai, une close après une prolongation dépassée, une ouverte à échéance dépassée.
#[tokio::test]
async fn g9_rapport_compte_les_demandes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let passee = crate::conformite_aipd::annee_scolaire(jour) - 1;
    let d = |mois: u32, j: u32| {
        let an = if mois >= 9 { passee } else { passee + 1 };
        chrono::NaiveDate::from_ymd_opt(an, mois, j).unwrap()
    };
    let midi = |date: chrono::NaiveDate| date.and_hms_opt(12, 0, 0).unwrap().and_utc();
    // (reçue, échéance, prolongée jusqu'au, close le, état)
    let jeu: [(
        chrono::NaiveDate,
        chrono::NaiveDate,
        Option<chrono::NaiveDate>,
        Option<chrono::DateTime<chrono::Utc>>,
        &str,
    ); 3] = [
        (d(9, 10), d(10, 10), None, Some(midi(d(10, 1))), "close"),
        (
            d(9, 15),
            d(10, 15),
            Some(d(12, 15)),
            Some(midi(d(12, 20))),
            "close",
        ),
        (d(10, 1), d(11, 1), None, None, "en_cours"),
    ];
    for (recue, echeance, prolongee, close, etat) in jeu {
        sqlx::query(
            "INSERT INTO rgp_demande
                 (id, etablissement_id, canal, recue_le, echeance_le, demandeur_nom_saisi, qualite, sujet_type,
                  sujet_nom_saisi, etat, close_le, prolongee_jusqu_au, prolongation_motif, prolongee_le)
             VALUES ($1, $2, 'courrier', $3, $4, 'Demandeur de labo', 'tiers', 'inconnu', 'Sujet de labo', $5, $6,
                     $7, CASE WHEN $7::date IS NULL THEN NULL ELSE 'Demande complexe.' END,
                     CASE WHEN $7::date IS NULL THEN NULL ELSE now() END)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(recue)
        .bind(echeance)
        .bind(etat)
        .bind(close)
        .bind(prolongee)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let rap = ent
        .rapport_annuel_conformite(etab, dir, DIR, Some(passee))
        .await
        .unwrap();
    assert_eq!(
        (
            rap.demandes_recues,
            rap.demandes_closes,
            rap.demandes_hors_delai,
            rap.demandes_en_cours
        ),
        (3, 2, 2, 1)
    );
    assert!(rap
        .texte
        .contains("3 demande(s) de droits reçue(s), dont 2 hors délai"));
    // L'année en cours n'en compte aucune.
    let courant = ent
        .rapport_annuel_conformite(etab, dir, DIR, None)
        .await
        .unwrap();
    assert_eq!(courant.demandes_recues, 0);
}
