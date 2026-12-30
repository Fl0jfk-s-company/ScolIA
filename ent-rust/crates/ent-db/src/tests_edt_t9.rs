//! Socle 10 (emploi du temps), lot T9 : abonnements iCal à jeton.
//! Base locale de test (feature `labo`). Chaque test crée son propre établissement.

use super::*;
use crate::edt_modif::{ChangementSeance, CmdModifierSeance};
use crate::tests_edt_t1_t2::{acteur, adm, dir, labo};
use crate::tests_edt_t3::{cadre, seance_du};
use ent_auth::Role;
use uuid::Uuid;

fn jeton(chemin: &str) -> String {
    chemin
        .trim_start_matches("/edt/abonnements/flux/")
        .to_string()
}

fn est_forbidden<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}
fn est_404<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

#[tokio::test]
async fn t9_flux_du_professeur_annule_revocation_et_jeton_hache() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let p = acteur(&cast, cast.prof.user_id, Role::Prof);
    let cree = ent.edt_abonnement_creer(&p, None).await.unwrap();
    assert_eq!(cree.abonnement.cible, "moi");
    let j = jeton(&cree.chemin);
    // Seule l'empreinte est en base : le secret en clair n'y figure nulle part.
    let secret = j
        .split_once('-')
        .unwrap()
        .1
        .trim_end_matches(".ics")
        .to_string();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_edt_abonnement WHERE jeton_hash = $1 OR jeton_hash = $2",
    )
    .bind(&secret)
    .bind(crate::edt_abonnements::empreinte(&secret))
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(n, 1);
    let en_clair: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_edt_abonnement WHERE jeton_hash = $1")
            .bind(&secret)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(en_clair, 0);
    let flux = ent.edt_flux_par_jeton(&j).await.unwrap();
    assert_eq!(flux.fuseau, "Europe/Paris");
    assert!(
        !flux.evenements.is_empty(),
        "les séances du professeur sont dans son flux"
    );
    assert!(flux
        .evenements
        .iter()
        .all(|e| !e.annule && e.uid.ends_with("@scolia-edt")));
    // 8 h–9 h à Paris : 06 h ou 07 h UTC selon l'heure d'été, jamais 08 h.
    assert!(flux
        .evenements
        .iter()
        .all(|e| matches!(chrono::Timelike::hour(&e.debut_utc), 6 | 7)));
    // Une séance annulée reste dans le flux, marquée annulée, avec le même UID.
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let cmd = CmdModifierSeance {
        seance_id: Some(s),
        changement: ChangementSeance::Annulation,
        motif_public_code: "reunion".into(),
        motif_public: None,
        motif_interne: Some("MOTIF-SECRET".into()),
        origine: None,
        origine_ref: None,
        cle: None,
        forcer: None,
        apercu: false,
    };
    ent.edt_modifier_seance(&dir(&cast), &cmd).await.unwrap();
    let apres = ent.edt_flux_par_jeton(&j).await.unwrap();
    let annulee: Vec<_> = apres.evenements.iter().filter(|e| e.annule).collect();
    assert_eq!(annulee.len(), 1, "{apres:?}");
    assert!(annulee[0].resume.starts_with("Annulé"));
    assert!(
        flux.evenements.iter().any(|e| e.uid == annulee[0].uid),
        "UID stable"
    );
    assert!(!format!("{apres:?}").contains("MOTIF-SECRET"));
    // Jeton inconnu ou mal formé : introuvable ; révocation : le flux cesse aussitôt.
    assert!(est_404(ent.edt_flux_par_jeton("nimporte-quoi").await));
    assert!(est_404(
        ent.edt_flux_par_jeton(&format!(
            "{}-{}",
            cast.etablissement_id.simple(),
            "a".repeat(64)
        ))
        .await
    ));
    let autre = acteur(&cast, cast.cpe.user_id, Role::Cpe);
    assert!(est_404(
        ent.edt_abonnement_revoquer(&autre, cree.abonnement.id)
            .await
    ));
    assert_eq!(ent.edt_abonnements(&p).await.unwrap().len(), 1);
    // Accès suspendu (engagement coupé) : la connexion est refusée, l'adresse d'agenda se tait aussi ; elle revient à la reprise.
    let eng: Uuid = sqlx::query_scalar(
        "SELECT e.id FROM ent_agent_engagement e JOIN ent_agent a ON a.id = e.agent_id JOIN ent_personne p ON p.id = a.personne_id
          WHERE e.etablissement_id = $1 AND p.user_id = $2 AND e.annule_le IS NULL",
    )
    .bind(cast.etablissement_id)
    .bind(cast.prof.user_id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let suspension = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_agent_engagement_suspension (id, etablissement_id, engagement_id, du, motif_code, acces_suspendu)
         VALUES ($1, $2, $3, ent_aujourdhui_etab($2), 'disponibilite', true)",
    )
    .bind(suspension)
    .bind(cast.etablissement_id)
    .bind(eng)
    .execute(ent.pool())
    .await
    .unwrap();
    assert!(est_404(ent.edt_flux_par_jeton(&j).await));
    sqlx::query("DELETE FROM ent_agent_engagement_suspension WHERE id = $1")
        .bind(suspension)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(ent.edt_flux_par_jeton(&j).await.is_ok());
    ent.edt_abonnement_revoquer(&p, cree.abonnement.id)
        .await
        .unwrap();
    assert!(est_404(ent.edt_flux_par_jeton(&j).await));
    assert!(ent.edt_abonnements(&p).await.unwrap().is_empty());
}

#[tokio::test]
async fn t9_famille_droits_relus_expiration_et_plafond() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let _ = cadre(&ent, &cast).await;
    let lea = acteur(&cast, cast.parent_lea.user_id, Role::Parent);
    // Un responsable ne s'abonne qu'à ses enfants ; sans élève précisé, il n'a rien à s'abonner.
    assert!(est_forbidden(
        ent.edt_abonnement_creer(&lea, Some(cast.eleve_tom_id))
            .await
    ));
    assert!(ent.edt_abonnement_creer(&lea, None).await.is_err());
    let cree = ent
        .edt_abonnement_creer(&lea, Some(cast.eleve_lea_id))
        .await
        .unwrap();
    assert_eq!(
        (cree.abonnement.cible.as_str(), cree.abonnement.eleve_id),
        ("eleve", Some(cast.eleve_lea_id))
    );
    let j = jeton(&cree.chemin);
    ent.edt_flux_par_jeton(&j).await.unwrap();
    // Un droit qui n'existe pas : comptabilité, comme un professeur qui ne suit pas l'élève.
    let compta = acteur(&cast, cast.compta.user_id, Role::Compta);
    assert!(est_forbidden(ent.edt_abonnement_creer(&compta, None).await));
    // Droits relus : le compte n'a plus de rôle dans l'établissement, le flux devient introuvable.
    sqlx::query(
        "UPDATE ent_membership SET role = 'compta' WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(cast.etablissement_id)
    .bind(cast.parent_lea.user_id)
    .execute(ent.pool())
    .await
    .unwrap();
    assert!(est_404(ent.edt_flux_par_jeton(&j).await));
    // Expiration : un jeton échu ne sert plus.
    let p = acteur(&cast, cast.prof.user_id, Role::Prof);
    let ok = ent.edt_abonnement_creer(&p, None).await.unwrap();
    sqlx::query(
        "UPDATE ent_edt_abonnement SET expire_le = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(ok.abonnement.id)
    .execute(ent.pool())
    .await
    .unwrap();
    assert!(est_404(ent.edt_flux_par_jeton(&jeton(&ok.chemin)).await));
    // Plafond d'abonnements actifs par compte.
    for _ in 0..5 {
        ent.edt_abonnement_creer(&adm(&cast), None).await.unwrap();
    }
    assert!(matches!(
        ent.edt_abonnement_creer(&adm(&cast), None).await,
        Err(EntDbError::Domain(domain_eleve::DomainError::Conflit))
    ));
    let _ = Uuid::nil();
}
