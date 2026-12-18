//! Socle 30, lot CH1 : réglages de l'IA (migration 2600), coupe-circuit et porte de décision, contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Désactivée par défaut ; le coupe-circuit coupe tout, instantanément, sans rien effacer | `defaut_coupe_et_coupe_circuit` |
//! | Garde-fous SQL de la migration 2600 (bornes, profils, fournisseur en vigueur unique, langues) | `garde_fous_de_la_migration` |
//! | Droits : paramétrer et lire le réglage ; l'assistant n'a pas plus que la personne | `droits_et_decision` |

use super::*;
use crate::ia_repo::IaReglageModif;
use crate::tests_paie_rh1::donner;
use ent_ia::{Mode, NiveauConfirmation, Profil, Refus};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn essai(ent: &PgEnt, etab: Uuid, sql: &str, binds: &[Uuid]) -> Result<(), sqlx::Error> {
    let mut tx = ent.pool_verif().begin().await?;
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await?;
    let mut q = sqlx::query(sql);
    for b in binds {
        q = q.bind(*b);
    }
    q.execute(&mut *tx).await?;
    tx.commit().await
}

#[tokio::test]
async fn defaut_coupe_et_coupe_circuit() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    donner(
        &ent,
        etab,
        adm,
        &["ia.parametrer", "ia.utiliser", "ia.journal.lire"],
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    sqlx::query("DELETE FROM ent_ia_reglage WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // Sans ligne : coupée, valeurs par défaut.
    let r = ent.ia_reglage(etab, adm, "admin").await.unwrap();
    assert_eq!(
        (
            r.actif,
            r.conservation_jours,
            r.plafond_mensuel_centimes,
            r.quota_personnel_jour
        ),
        (false, 30, 5000, 60)
    );
    assert_eq!(
        ent.ia_decider(etab, prof, "prof", Profil::Personnel, "assistant.etat")
            .await
            .unwrap(),
        Err(Refus::IaDesactivee)
    );

    // Activation : le déterministe répond au personnel, sans modèle.
    let r = ent
        .ia_parametrer(
            etab,
            adm,
            "admin",
            &IaReglageModif {
                actif: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(r.actif);
    let d = ent
        .ia_decider(etab, prof, "prof", Profil::Personnel, "assistant.etat")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(d.mode, Mode::SansModele);

    // Coupe-circuit : instantané, la ligne reste (rien n'est effacé), la tâche est refusée.
    let r = ent.ia_desactiver(etab, adm, "admin").await.unwrap();
    assert!(!r.actif);
    assert_eq!(
        ent.ia_decider(etab, prof, "prof", Profil::Personnel, "assistant.etat")
            .await
            .unwrap(),
        Err(Refus::IaDesactivee)
    );
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_ia_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 1);
    // Redemander sans effet : pas de nouvelle trace.
    ent.ia_desactiver(etab, adm, "admin").await.unwrap();
    let traces: Vec<(String,)> = sqlx::query_as(
        "SELECT action FROM ent_journal_modif WHERE etablissement_id = $1 AND domaine = 'ia' ORDER BY created_at, action",
    ).bind(etab).fetch_all(ent.pool_verif()).await.unwrap();
    let actions: Vec<&str> = traces.iter().map(|(a,)| a.as_str()).collect();
    assert_eq!(actions.iter().filter(|a| **a == "ia.active").count(), 1);
    assert_eq!(actions.iter().filter(|a| **a == "ia.desactive").count(), 1);

    // Bornes : durée de conservation et quotas.
    assert!(ent
        .ia_parametrer(
            etab,
            adm,
            "admin",
            &IaReglageModif {
                conservation_jours: Some(31),
                ..Default::default()
            }
        )
        .await
        .is_err());
    assert!(ent
        .ia_parametrer(
            etab,
            adm,
            "admin",
            &IaReglageModif {
                quota_eleve_jour: Some(1001),
                ..Default::default()
            }
        )
        .await
        .is_err());
    let r = ent
        .ia_parametrer(
            etab,
            adm,
            "admin",
            &IaReglageModif {
                conservation_jours: Some(7),
                quota_personnel_jour: Some(100),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!((r.conservation_jours, r.quota_personnel_jour), (7, 100));
}

#[tokio::test]
async fn droits_et_decision() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof, dir) = (
        cast.admin.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    donner(&ent, etab, adm, &["ia.parametrer"]).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    donner(&ent, etab, dir, &["ia.utiliser", "ia.journal.lire"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // Paramétrer : réservé à `ia.parametrer` ; lire le réglage : usage ou paramétrage ; un parent n'a rien.
    assert!(matches!(
        ent.ia_parametrer(etab, prof, "prof", &IaReglageModif::default())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.ia_desactiver(etab, prof, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent.ia_reglage(etab, prof, "prof").await.is_ok());
    assert!(matches!(
        ent.ia_reglage(etab, cast.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Décision : le parent n'a pas `ia.utiliser` ; le professeur n'a pas `ia.journal.lire` ; la direction a les deux.
    assert_eq!(
        ent.ia_decider(
            etab,
            cast.parent_lea.user_id,
            "parent",
            Profil::Personnel,
            "assistant.etat"
        )
        .await
        .unwrap(),
        Err(Refus::ProfilNonPrevu)
    );
    assert_eq!(
        ent.ia_decider(etab, prof, "prof", Profil::Personnel, "assistant.journal")
            .await
            .unwrap(),
        Err(Refus::DroitAbsent(ent_auth::Action::IaJournalLire))
    );
    assert!(ent
        .ia_decider(
            etab,
            dir,
            "direction",
            Profil::Personnel,
            "assistant.journal"
        )
        .await
        .unwrap()
        .is_ok());
    assert!(ent
        .ia_decider(etab, dir, "direction", Profil::Personnel, "inconnue.tache")
        .await
        .is_err());
    // Un profil famille n'a aucune tâche prévue.
    assert_eq!(
        ent.ia_decider(
            etab,
            dir,
            "direction",
            Profil::Responsable,
            "assistant.etat"
        )
        .await
        .unwrap(),
        Err(Refus::ProfilNonPrevu)
    );

    // Fermer une tâche, ou relever sa confirmation (jamais la descendre : l'ordre N1 < N3 est tenu par le type).
    ent.ia_tache_ouvrir(
        etab,
        adm,
        "admin",
        "assistant.etat",
        Profil::Personnel,
        false,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.ia_decider(etab, prof, "prof", Profil::Personnel, "assistant.etat")
            .await
            .unwrap(),
        Err(Refus::TacheFermee)
    );
    ent.ia_tache_ouvrir(
        etab,
        adm,
        "admin",
        "assistant.etat",
        Profil::Personnel,
        true,
        Some(NiveauConfirmation::N3),
    )
    .await
    .unwrap();
    let d = ent
        .ia_decider(etab, prof, "prof", Profil::Personnel, "assistant.etat")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(d.plancher, Some(NiveauConfirmation::N3));
    assert!(ent
        .ia_tache_ouvrir(
            etab,
            adm,
            "admin",
            "inconnue.tache",
            Profil::Personnel,
            true,
            None
        )
        .await
        .is_err());
    assert!(ent
        .ia_tache_ouvrir(
            etab,
            adm,
            "admin",
            "assistant.etat",
            Profil::EleveMineur,
            true,
            None
        )
        .await
        .is_err());
    assert!(matches!(
        ent.ia_tache_ouvrir(
            etab,
            prof,
            "prof",
            "assistant.etat",
            Profil::Personnel,
            true,
            None
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn garde_fous_de_la_migration() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;

    // Réglage : bornes de conservation et de quotas, attestation d'AIPD complète.
    let faux = Uuid::new_v4();
    let sql = |colonne: &str, valeur: &str| {
        format!("INSERT INTO ent_ia_reglage (etablissement_id, {colonne}) VALUES ($1, {valeur})")
    };
    assert!(essai(&ent, faux, &sql("conservation_jours", "31"), &[faux])
        .await
        .is_err());
    assert!(essai(&ent, faux, &sql("quota_eleve_jour", "-1"), &[faux])
        .await
        .is_err());
    assert!(
        essai(&ent, faux, &sql("aipd_attestee_le", "now()"), &[faux])
            .await
            .is_err(),
        "date sans personne"
    );
    assert!(essai(&ent, faux, &sql("conservation_jours", "0"), &[faux])
        .await
        .is_ok());

    // Fournisseur : classe fermée ; un seul en vigueur par classe ; clé jamais stockée (aucune colonne de clé).
    let ins = |classe: &'static str| {
        format!("INSERT INTO ent_ia_fournisseur_autorise (id, etablissement_id, classe, fournisseur_code, modele_code) VALUES ($1, $2, '{classe}', 'scaleway', 'm')")
    };
    assert!(essai(&ent, etab, &ins("inconnue"), &[Uuid::new_v4(), etab])
        .await
        .is_err());
    assert!(essai(&ent, etab, &ins("standard"), &[Uuid::new_v4(), etab])
        .await
        .is_ok());
    assert!(
        essai(&ent, etab, &ins("standard"), &[Uuid::new_v4(), etab])
            .await
            .is_err(),
        "un seul fournisseur en vigueur par classe (pas de repli)"
    );
    assert!(essai(&ent, etab, &ins("sensible"), &[Uuid::new_v4(), etab])
        .await
        .is_ok());

    // Tâche ouverte : profil et niveau fermés, une ligne par tâche × profil.
    let t = |profil: &'static str, niveau: &'static str| {
        format!("INSERT INTO ent_ia_tache_ouverte (id, etablissement_id, tache_code, profil, ouverte, niveau_minimal) VALUES ($1, $2, 'essai.x', '{profil}', true, {niveau})")
    };
    assert!(
        essai(&ent, etab, &t("adulte", "NULL"), &[Uuid::new_v4(), etab])
            .await
            .is_err()
    );
    assert!(
        essai(&ent, etab, &t("personnel", "'N0'"), &[Uuid::new_v4(), etab])
            .await
            .is_err()
    );
    assert!(
        essai(&ent, etab, &t("personnel", "'N2'"), &[Uuid::new_v4(), etab])
            .await
            .is_ok()
    );
    assert!(
        essai(&ent, etab, &t("personnel", "NULL"), &[Uuid::new_v4(), etab])
            .await
            .is_err()
    );

    // Ouverture : public fermé, une par public, motif seulement avec suspension.
    let o = |public: &'static str, extra: &'static str| {
        format!("INSERT INTO ent_ia_ouverture (id, etablissement_id, public_vise, ouverte_le, ouverte_par{extra}) VALUES ($1, $2, '{public}', now(), $3{})", if extra.is_empty() { "" } else { ", 'incident'" })
    };
    assert!(essai(
        &ent,
        etab,
        &o("tout_le_monde", ""),
        &[Uuid::new_v4(), etab, Uuid::new_v4()]
    )
    .await
    .is_err());
    assert!(
        essai(
            &ent,
            etab,
            &o("responsables", ", motif_suspension"),
            &[Uuid::new_v4(), etab, Uuid::new_v4()]
        )
        .await
        .is_err(),
        "motif sans suspension"
    );
    assert!(essai(
        &ent,
        etab,
        &o("responsables", ""),
        &[Uuid::new_v4(), etab, Uuid::new_v4()]
    )
    .await
    .is_ok());
    assert!(essai(
        &ent,
        etab,
        &o("responsables", ""),
        &[Uuid::new_v4(), etab, Uuid::new_v4()]
    )
    .await
    .is_err());

    // Langues : code BCP 47, ordre unique.
    let l = |code: &'static str, ordre: u8| {
        format!("INSERT INTO ent_ia_langue (id, etablissement_id, code_langue, ordre) VALUES ($1, $2, '{code}', {ordre})")
    };
    assert!(
        essai(&ent, etab, &l("Francais", 1), &[Uuid::new_v4(), etab])
            .await
            .is_err()
    );
    assert!(essai(&ent, etab, &l("ar", 1), &[Uuid::new_v4(), etab])
        .await
        .is_ok());
    assert!(
        essai(&ent, etab, &l("zh-Hans", 1), &[Uuid::new_v4(), etab])
            .await
            .is_err(),
        "ordre déjà pris"
    );
    assert!(
        essai(&ent, etab, &l("ar", 2), &[Uuid::new_v4(), etab])
            .await
            .is_err(),
        "langue déjà présente"
    );
}
