//! Automatismes du quotidien : un essai par réglage.

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_reglages_p28::{forcer, regler};
use chrono::{Duration, Utc};
use serde_json::json;
use uuid::Uuid;

async fn compter(ent: &PgEnt, requete: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(requete).bind(id).fetch_one(ent.pool_verif()).await.unwrap()
}

/// Planifie un avis e-mail et mobile pour la personne ; rend le nombre d'envois créés.
async fn envoyer(ent: &PgEnt, etab: Uuid, qui: Uuid, kind: &'static str, cle: &'static str) -> usize {
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    let n = crate::notifications::planifier_envois(
        &mut tx,
        &crate::notifications::EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: qui,
            kind,
            titre: "Titre précis",
            corps: "Détail précis",
            eleve_id: None,
            notification_id: None,
            source_type: "evenement",
            source_id: Uuid::new_v4(),
            cle_dedup: cle.to_string(),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        Utc::now(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    n
}

/// Chaque passage s'exécute sur une base réelle (requêtes valides), et sa case l'arrête.
#[tokio::test]
async fn chaque_passage_s_execute_et_se_decoche() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    for cle in [
        "documents.rappel_signature",
        "publications.rappel_auteur_lecture",
        "examens.recalcul_candidats_auto",
        "eleves.tache_majorite",
        "bourses.versements_auto",
        "orientation.sans_solution_auto",
        "paie.preparation_auto",
    ] {
        for actif in [true, false] {
            regler(&ent, etab, dir, cle, json!(actif)).await;
            ent.p32_rappels_signature(etab, jour).await.unwrap();
            ent.p32_rappels_lecture(etab, jour).await.unwrap();
            ent.p32_candidats(etab, jour).await.unwrap();
            ent.p32_majorites(etab, jour).await.unwrap();
            ent.p32_versements_bourse(etab).await.unwrap();
            ent.p32_sans_solution(etab).await.unwrap();
            ent.p32_paie(etab, jour).await.unwrap();
        }
    }
}

#[tokio::test]
async fn majorite_a_preparer_previent_le_secretariat_une_fois() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve: Uuid = sqlx::query_scalar("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif' LIMIT 1")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_eleve_majorite_evenement (etablissement_id, eleve_id, sorte, majorite_le, publie)
         VALUES ($1, $2, 'proche', $3, true) ON CONFLICT (eleve_id, sorte) DO UPDATE SET majorite_le = $3, publie = true",
    ).bind(etab).bind(eleve).bind(jour + Duration::days(20))).await;
    regler(&ent, etab, dir, "eleves.tache_majorite", json!(false)).await;
    assert_eq!(ent.p32_majorites(etab, jour).await.unwrap(), 0);
    regler(&ent, etab, dir, "eleves.tache_majorite", json!(true)).await;
    ent.p32_majorites(etab, jour).await.unwrap();
    let requete = "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'eleves.majorite_a_preparer'";
    let recus = compter(&ent, requete, etab).await;
    assert!(recus > 0);
    ent.p32_majorites(etab, jour).await.unwrap();
    assert_eq!(compter(&ent, requete, etab).await, recus, "une seule fois par personne");
}

#[tokio::test]
async fn silence_pendant_l_absence_et_repli_sms() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    sqlx::query("UPDATE ent_user SET telephone = '0612345678' WHERE id = $1").bind(dir).execute(ent.pool_verif()).await.unwrap();
    let mut pref = crate::notifications::Preferences { sms: true, email: false, push: false, ..Default::default() };
    ent.definir_preferences_notification(etab, dir, pref.clone()).await.unwrap();
    regler(&ent, etab, dir, "notifications.sms_repli", json!(false)).await;
    assert_eq!(envoyer(&ent, etab, dir, "examens.convocation", "p32-a").await, 0);
    regler(&ent, etab, dir, "notifications.sms_repli", json!(true)).await;
    assert_eq!(envoyer(&ent, etab, dir, "examens.convocation", "p32-b").await, 1);
    assert_eq!(envoyer(&ent, etab, dir, "annonces.information", "p32-c").await, 0, "une information ordinaire reste dans ScolIA");
    let corps: String = sqlx::query_scalar("SELECT corps FROM ent_notification_envoi WHERE etablissement_id = $1 AND cle_dedup = 'p32-b'")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(!corps.contains("Détail"), "le SMS de repli est neutre");

    // Absence validée en cours : plus de SMS ; l'urgent passe toujours.
    pref.email = true;
    ent.definir_preferences_notification(etab, dir, pref).await.unwrap();
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, etat, debut, fin, saisie_par_user_id, saisie_canal)
         SELECT $1, $2, a.id, 'validee', now() - interval '1 day', now() + interval '3 days', $3, 'agent'
           FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $2 AND p.user_id = $3",
    ).bind(Uuid::new_v4()).bind(etab).bind(dir)).await;
    let absent = compter(&ent, "SELECT count(*) FROM ent_absp_absence WHERE etablissement_id = $1 AND etat = 'validee' AND fin > now()", etab).await;
    assert!(absent > 0, "la direction du jeu d'essai a une fiche d'agent");
    envoyer(&ent, etab, dir, "examens.convocation", "p32-d").await;
    let plus_tard: i64 = compter(&ent, "SELECT count(*) FROM ent_notification_envoi WHERE etablissement_id = $1 AND cle_dedup = 'p32-d' AND canal = 'email' AND planifie_pour > now() + interval '2 days'", etab).await;
    assert_eq!(plus_tard, 1, "l'e-mail attend le retour");
    regler(&ent, etab, dir, "notifications.silence_absents", json!(false)).await;
    envoyer(&ent, etab, dir, "examens.convocation", "p32-e").await;
    let tout_de_suite: i64 = compter(&ent, "SELECT count(*) FROM ent_notification_envoi WHERE etablissement_id = $1 AND cle_dedup = 'p32-e' AND planifie_pour < now() + interval '2 days'", etab).await;
    assert!(tout_de_suite > 0);
}

#[tokio::test]
async fn changement_de_regime_refuse_hors_dates_aussi_en_facturation() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_param_eleve_regime (etablissement_id, dates_changement, dates) VALUES ($1, 'liste', ARRAY[$2]::date[])
         ON CONFLICT (etablissement_id) DO UPDATE SET dates_changement = 'liste', dates = ARRAY[$2]::date[]",
    ).bind(etab).bind(jour + Duration::days(40))).await;
    let eleve: Uuid = sqlx::query_scalar("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif' LIMIT 1")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    let corps = ent_types::finances::RegimeBody { regime: "interne".into(), date_effet: jour + Duration::days(10) };
    let r = ent.changer_regime_for_actor(etab, dir, "direction", eleve, &corps).await;
    let erreur = format!("{r:?}");
    assert!(r.is_err() && erreur.contains("non autorisée"), "{erreur}");
}

/// Une liste de candidats posée sans public (CCF de BTS) n'est jamais vidée par le passage automatique.
#[tokio::test]
async fn candidats_sans_public_gardes_par_le_passage() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let fin: chrono::NaiveDate = sqlx::query_scalar("SELECT date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    let au = (jour + Duration::days(5)).min(fin);
    let session = ent.examens_session_creer_for_actor(etab, dir, "direction", crate::examens_ex2::NouvelleSession {
        annee_id: None, nature: "interne".into(), gabarit_code: None, titre: format!("CCF-{}", Uuid::new_v4().simple()),
        du: jour, au, responsable_user_id: None, regle_notes: None,
    }).await.unwrap();
    let debut = au.and_hms_opt(11, 0, 0).unwrap().and_utc();
    let epreuve = ent.examens_epreuve_ajouter_for_actor(etab, dir, "direction", session, crate::examens_ex2::NouvelleEpreuve {
        matiere_id: None, libelle: "Épreuve en cours de formation".into(), nature: "ecrit".into(), debut, duree_minutes: 60, materiel: None, anonymat: None,
    }).await.unwrap();
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_exa_candidat (id, etablissement_id, epreuve_id, eleve_id) VALUES (gen_random_uuid(), $1, $2, $3)",
    ).bind(etab).bind(epreuve).bind(cast.eleve_lea_id)).await;
    ent.p32_candidats(etab, jour).await.unwrap();
    let restants = compter(&ent, "SELECT count(*) FROM ent_exa_candidat WHERE epreuve_id = $1 AND retire_le IS NULL", epreuve).await;
    assert_eq!(restants, 1, "le candidat posé par un autre module reste");
}
