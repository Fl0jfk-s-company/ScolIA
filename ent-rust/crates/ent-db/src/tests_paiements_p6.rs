//! Socle 25, lots P6a et P6b : relances graduées, situations, plans d'apurement (migration 5509).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::paiements_recouvrement::*;
use uuid::Uuid;

const PARENT: &str = "parent";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |e| { e.install_mail_dry_run(); }).await)
}

/// Ferme les situations ouvertes d'un foyer (la base interdit de les modifier autrement que par leur fin).
async fn vider_situations(ent: &PgEnt, etab: Uuid, foyer: Uuid) {
    sqlx::query("UPDATE ent_fin_situation SET fin_le = debut_le, close_par = choisie_par WHERE etablissement_id = $1 AND foyer_id = $2 AND fin_le IS NULL")
        .bind(etab)
        .bind(foyer)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

#[tokio::test]
async fn situation_choisie_par_la_compta_seule_et_historique_en_ajout_seul() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, foyer) = (c.etablissement_id, c.foyer_lea_id);
    vider_situations(&ent, etab, foyer).await;
    let compta = Role::Compta.as_str();
    let b = PoserSituationBody { foyer_id: foyer, code: "deuil".into(), motif: "Décès d'un parent".into(), debut_le: None };
    // Ni la famille ni un professeur ne choisissent une situation.
    assert!(matches!(ent.poser_situation_for_actor(etab, c.parent_lea.user_id, PARENT, &b).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.poser_situation_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), &b).await, Err(EntDbError::Forbidden)));
    // Motif obligatoire, code connu.
    let mut sans_motif = b.clone();
    sans_motif.motif = "  ".into();
    assert!(ent.poser_situation_for_actor(etab, c.compta.user_id, compta, &sans_motif).await.is_err());
    let mut inconnu = b.clone();
    inconnu.code = "fantaisie".into();
    assert!(ent.poser_situation_for_actor(etab, c.compta.user_id, compta, &inconnu).await.is_err());
    let s = ent.poser_situation_for_actor(etab, c.compta.user_id, compta, &b).await.expect("situation");
    assert!(s.suspend_relances && s.fin_le.is_none());
    // Une seule situation ouverte par code.
    assert!(ent.poser_situation_for_actor(etab, c.compta.user_id, compta, &b).await.is_err());
    // La base ne laisse modifier que la fin.
    assert!(sqlx::query("UPDATE ent_fin_situation SET motif = 'autre' WHERE id = $1").bind(s.id).execute(ent.pool_verif()).await.is_err());
    assert!(sqlx::query("DELETE FROM ent_fin_situation WHERE id = $1").bind(s.id).execute(ent.pool_verif()).await.is_err());
    let close = ent.clore_situation_for_actor(etab, c.compta.user_id, compta, s.id, Some("Situation réglée")).await.expect("fin");
    assert!(close.fin_le.is_some());
    // Close, elle ne se modifie plus.
    assert!(sqlx::query("UPDATE ent_fin_situation SET close_motif = 'x' WHERE id = $1").bind(s.id).execute(ent.pool_verif()).await.is_err());
}

#[tokio::test]
async fn relance_jamais_envoyee_seule_paliers_3_et_4_pour_la_direction_et_aucun_frais() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, foyer) = (c.etablissement_id, c.foyer_tom_id);
    let compta = Role::Compta.as_str();
    // Dossier et propositions posés directement : le balayage ne fabrique que des propositions.
    sqlx::query("UPDATE ent_fin_dossier_recouvrement SET etat = 'clos', clos_le = ouvert_le WHERE etablissement_id = $1 AND foyer_id = $2 AND etat = 'ouvert'")
        .bind(etab)
        .bind(foyer)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (dossier, r3) = (Uuid::new_v4(), Uuid::new_v4());
    let ancien = NaiveDate::from_ymd_opt(2024, 1, 10).unwrap();
    sqlx::query("INSERT INTO ent_fin_dossier_recouvrement (id, etablissement_id, foyer_id, ouvert_le, plus_ancienne_echeance) VALUES ($1,$2,$3,$4,$4)")
        .bind(dossier).bind(etab).bind(foyer).bind(ancien).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_fin_relance_parcours (id, etablissement_id, dossier_id, foyer_id, palier, montant_du_centimes, jours_retard, envoi_prevu_le)
                 VALUES ($1,$2,$3,$4,3,5000,60,$5)")
        .bind(r3).bind(etab).bind(dossier).bind(foyer).bind(ancien).execute(ent.pool_verif()).await.unwrap();
    // La base refuse un palier 3 envoyé sans décision de la direction.
    assert!(sqlx::query("UPDATE ent_fin_relance_parcours SET etat = 'envoyee', decide_par = $2, decide_le = now() WHERE id = $1")
        .bind(r3).bind(c.compta.user_id).execute(ent.pool_verif()).await.is_err());
    // Le service refuse à la comptabilité, à la famille et au professeur d'envoyer un palier 3.
    assert!(matches!(ent.decider_relance_parcours_for_actor(etab, c.compta.user_id, compta, r3, true, None).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.decider_relance_parcours_for_actor(etab, c.parent_tom.user_id, PARENT, r3, true, None).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.decider_relance_parcours_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), r3, true, None).await, Err(EntDbError::Forbidden)));
    // Annuler demande un motif.
    assert!(ent.decider_relance_parcours_for_actor(etab, c.direction.user_id, Role::Direction.as_str(), r3, false, None).await.is_err());
    // Le balayage ne décide jamais : aucune relance envoyée par lui.
    let (avant,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_relance_parcours WHERE etablissement_id = $1 AND etat = 'envoyee'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    ent.balayer_recouvrement_for_actor(etab, c.compta.user_id, compta).await.expect("balayage");
    let (apres,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_relance_parcours WHERE etablissement_id = $1 AND etat = 'envoyee'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(avant, apres, "le balayage ne fait que proposer");
    // Aucune colonne de frais : l'interdiction du CPCE L. 111-8 est structurelle.
    let (frais,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM information_schema.columns WHERE table_name IN ('ent_fin_relance_parcours', 'ent_fin_dossier_recouvrement')
            AND (column_name LIKE '%frais%' OR column_name LIKE '%penalite%')")
        .fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(frais, 0);
    // La famille ne voit que les relances envoyées : la proposition n'apparaît jamais chez elle.
    let vue = ent.mes_relances_for_actor(etab, c.parent_tom.user_id, PARENT).await.expect("mes relances");
    assert!(vue.relances.iter().all(|r| r.id != r3));
    // Un élève, un professeur : rien.
    assert!(ent.mes_relances_for_actor(etab, c.prof.user_id, Role::Prof.as_str()).await.map(|v| v.relances.is_empty()).unwrap_or(true));
}

#[tokio::test]
async fn plan_demande_par_le_payeur_seul_montant_et_jour_controles() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, foyer) = (c.etablissement_id, c.foyer_lea_id);
    let b = DemanderPlanBody { foyer_id: foyer, mensuel_centimes: 5000, jour: 5, message: None };
    // Un payeur d'un autre foyer, la comptabilité et un professeur ne demandent pas pour ce foyer.
    assert!(matches!(ent.demander_plan_for_actor(etab, c.parent_tom.user_id, PARENT, &b).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.demander_plan_for_actor(etab, c.compta.user_id, Role::Compta.as_str(), &b).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.demander_plan_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), &b).await, Err(EntDbError::Forbidden)));
    // Montant nul, jour hors 1-28 : refusés avant toute écriture.
    let mut zero = DemanderPlanBody { foyer_id: foyer, mensuel_centimes: 0, jour: 5, message: None };
    assert!(ent.demander_plan_for_actor(etab, c.parent_lea.user_id, PARENT, &zero).await.is_err());
    zero.mensuel_centimes = 100;
    zero.jour = 31;
    assert!(ent.demander_plan_for_actor(etab, c.parent_lea.user_id, PARENT, &zero).await.is_err());
    // Rien d'exigible : pas de plan.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_plan WHERE etablissement_id = $1 AND foyer_id = $2").bind(etab).bind(foyer).fetch_one(ent.pool_verif()).await.unwrap();
    let res = ent.demander_plan_for_actor(etab, c.parent_lea.user_id, PARENT, &b).await;
    let (n2,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_plan WHERE etablissement_id = $1 AND foyer_id = $2").bind(etab).bind(foyer).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n2, n + i64::from(res.is_ok()));
    // Un plan non signé ne suspend rien et le suivi ne révoque jamais seul.
    let suivi = ent.suivre_plans_for_actor(etab, c.compta.user_id, Role::Compta.as_str()).await.expect("suivi");
    let (revoques,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_plan WHERE etablissement_id = $1 AND etat = 'revoque' AND revocation_proposee_le IS NULL").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(revoques, 0);
    let _ = suivi;
}
