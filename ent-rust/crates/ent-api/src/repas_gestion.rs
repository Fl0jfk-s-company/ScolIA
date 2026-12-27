//! Routes du socle 40, écrans restants de R1 et lots R6, R7, R8. L'établissement et l'acteur viennent de la
//! session ; `ent-db` juge les droits, les délais et la visibilité des fiches. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::{
    CommandeGroupe, CommandeGroupeSaisie, CommandeSortieRecue, Commensal, CommensalSaisie,
    DemandeRemise, InscriptionRepas, LotInscription, MoisRestauration, MonRepas, NonRepasVue,
    PaniersDuJour, PreferencesEleve, PreferencesVue, RepasCommensal,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // R1 : inscriptions au service et non-repas.
        .route("/repas/inscriptions", get(inscriptions))
        .route("/repas/inscriptions/classe", post(inscrire_classe))
        .route("/repas/inscriptions/reconduction", post(reconduire))
        .route("/eleves/{id}/repas/non-repas", get(non_repas))
        // R6 : le mois, les exports, les remises, la fin d'inscription.
        .route("/repas/mois", get(mois).post(valider_mois))
        .route("/repas/mois/export", get(export_mois))
        .route("/repas/mois/officiel", post(mois_officiel))
        .route("/repas/passages/export", get(export_passages))
        .route("/repas/remises", get(remises_a_decider))
        .route("/repas/remises/{id}/decision", post(decider_remise))
        .route(
            "/eleves/{id}/repas/remises",
            get(remises_eleve).post(demander_remise),
        )
        .route("/repas/fin-inscription", post(fin_inscription))
        // R7 : préférences et commensaux.
        .route(
            "/eleves/{id}/repas/preferences",
            get(preferences_eleve).put(poser_preferences),
        )
        .route(
            "/repas/preferences",
            get(preferences).put(reglage_preferences),
        )
        .route("/repas/commensaux", get(commensaux).post(creer_commensal))
        .route("/repas/commensaux/{id}/actif", post(activer_commensal))
        .route("/repas/commensaux/{id}/repas", post(reserver_commensal))
        .route("/repas/commensaux/repas", get(repas_commensaux))
        .route("/repas/commensaux/repas/export", get(export_commensaux))
        .route("/repas/commensaux/repas/{id}/servi", post(servir_commensal))
        .route(
            "/repas/commensaux/repas/{id}/annuler",
            post(annuler_commensal),
        )
        .route("/repas/mon-repas", get(mon_repas).post(reserver_mon_repas))
        .route("/repas/mon-repas/{id}/annuler", post(annuler_mon_repas))
        // R8 : paniers et commandes.
        .route("/repas/paniers", get(paniers).post(remettre_panier))
        .route("/repas/commandes", get(commandes).post(creer_commande))
        .route("/repas/commandes/{id}/confirmer", post(confirmer_commande))
        .route("/repas/commandes/{id}/annuler", post(annuler_commande))
        .route("/repas/commandes-sorties", get(commandes_sorties))
        .route(
            "/repas/commandes-sorties/{id}/confirmer",
            post(confirmer_commande_sortie),
        )
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Jour {
    jour: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Mois {
    mois: NaiveDate,
}

fn csv(nom: String, contenu: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
        ],
        contenu,
    )
        .into_response()
}

// ── R1 ─────────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct Inscriptions {
    date: NaiveDate,
    #[serde(default)]
    classe: Option<String>,
}

async fn inscriptions(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Inscriptions>,
) -> Res<Json<Vec<InscriptionRepas>>> {
    s.ent
        .repas_inscriptions_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.date,
            q.classe.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct InscrireClasse {
    classe: String,
    activite_id: Uuid,
    /// Lundi à dimanche.
    jours: [bool; 7],
    debut: NaiveDate,
    apercu: bool,
}

async fn inscrire_classe(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<InscrireClasse>,
) -> Res<Json<LotInscription>> {
    s.ent
        .repas_inscrire_classe_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.classe,
            b.activite_id,
            b.jours,
            b.debut,
            b.apercu,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Reconduire {
    du: NaiveDate,
    au: NaiveDate,
    debut: NaiveDate,
    apercu: bool,
}

async fn reconduire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Reconduire>,
) -> Res<Json<LotInscription>> {
    s.ent
        .repas_reconduire_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.du,
            b.au,
            b.debut,
            b.apercu,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn non_repas(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<NonRepasVue>>> {
    s.ent
        .repas_non_repas_eleve_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            p.du,
            p.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ── R6 ─────────────────────────────────────────────────────────────────────────

async fn mois(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Mois>,
) -> Res<Json<MoisRestauration>> {
    s.ent
        .repas_mois_for_actor(se.etablissement_id, se.user_id, &se.role, q.mois)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider_mois(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Mois>,
) -> Res<Json<serde_json::Value>> {
    let version = s
        .ent
        .repas_mois_valider_for_actor(se.etablissement_id, se.user_id, &se.role, b.mois)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "version": version })))
}

async fn export_mois(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Mois>,
) -> Res<Response> {
    let contenu = s
        .ent
        .repas_mois_export_for_actor(se.etablissement_id, se.user_id, &se.role, q.mois)
        .await
        .map_err(map_db)?;
    Ok(csv(
        format!("restauration-{}.csv", q.mois.format("%Y-%m")),
        contenu,
    ))
}

#[derive(Debug, Deserialize)]
struct Officiel {
    mois: NaiveDate,
    csv: String,
}

async fn mois_officiel(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Officiel>,
) -> Res<Json<serde_json::Value>> {
    let n = s
        .ent
        .repas_mois_officiel_for_actor(se.etablissement_id, se.user_id, &se.role, b.mois, &b.csv)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "lignes": n })))
}

async fn export_passages(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Jour>,
) -> Res<Response> {
    let contenu = s
        .ent
        .repas_passages_export_for_actor(se.etablissement_id, se.user_id, &se.role, q.jour)
        .await
        .map_err(map_db)?;
    Ok(csv(format!("passages-{}.csv", q.jour), contenu))
}

async fn remises_a_decider(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<DemandeRemise>>> {
    s.ent
        .repas_remises_for_actor(se.etablissement_id, se.user_id, &se.role, None)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remises_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<DemandeRemise>>> {
    s.ent
        .repas_remises_for_actor(se.etablissement_id, se.user_id, &se.role, Some(eleve))
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct DemanderRemise {
    du: NaiveDate,
    au: NaiveDate,
    motif: String,
}

async fn demander_remise(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<DemanderRemise>,
) -> Res<StatusCode> {
    s.ent
        .repas_remise_demander_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            b.du,
            b.au,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Decision {
    accordee: bool,
}

async fn decider_remise(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Decision>,
) -> Res<StatusCode> {
    s.ent
        .repas_remise_decider_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.accordee)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct FinInscription {
    eleve_id: Uuid,
    date_fin: NaiveDate,
    contact_le: NaiveDate,
    aide_proposee: bool,
}

async fn fin_inscription(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<FinInscription>,
) -> Res<StatusCode> {
    s.ent
        .repas_fin_inscription_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.eleve_id,
            b.date_fin,
            b.contact_le,
            b.aide_proposee,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── R7 ─────────────────────────────────────────────────────────────────────────

async fn preferences_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<PreferencesEleve>> {
    s.ent
        .repas_preferences_eleve_for_actor(se.etablissement_id, se.user_id, &se.role, eleve)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Preferences {
    codes: Vec<String>,
}

async fn poser_preferences(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<Preferences>,
) -> Res<StatusCode> {
    s.ent
        .repas_preferences_poser_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            &b.codes,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn preferences(State(s): State<AppState>, se: EntSession) -> Res<Json<PreferencesVue>> {
    s.ent
        .repas_preferences_vue_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Actives {
    actives: bool,
}

async fn reglage_preferences(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Actives>,
) -> Res<StatusCode> {
    s.ent
        .repas_reglage_preferences_for_actor(se.etablissement_id, &se.role, b.actives)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn commensaux(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<Commensal>>> {
    s.ent
        .repas_commensaux_for_actor(se.etablissement_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_commensal(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CommensalSaisie>,
) -> Res<Json<serde_json::Value>> {
    let id = s
        .ent
        .repas_commensal_creer_for_actor(se.etablissement_id, &se.role, b)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize)]
struct Actif {
    actif: bool,
}

async fn activer_commensal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Actif>,
) -> Res<StatusCode> {
    s.ent
        .repas_commensal_actif_for_actor(se.etablissement_id, &se.role, id, b.actif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct ReserverCommensal {
    activite_id: Uuid,
    jours: Vec<NaiveDate>,
}

async fn reserver_commensal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReserverCommensal>,
) -> Res<Json<serde_json::Value>> {
    let n = s
        .ent
        .repas_commensal_reserver_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.activite_id,
            &b.jours,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "poses": n })))
}

async fn repas_commensaux(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<RepasCommensal>>> {
    s.ent
        .repas_commensaux_repas_for_actor(se.etablissement_id, se.user_id, &se.role, p.du, p.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export_commensaux(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Response> {
    let contenu = s
        .ent
        .repas_commensaux_export_for_actor(se.etablissement_id, se.user_id, &se.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok(csv(format!("commensaux-{}-{}.csv", p.du, p.au), contenu))
}

async fn servir_commensal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_commensal_etat_for_actor(se.etablissement_id, &se.role, id, true)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler_commensal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_commensal_etat_for_actor(se.etablissement_id, &se.role, id, false)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mon_repas(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<MonRepas>>> {
    s.ent
        .repas_mon_repas_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.du,
            p.au,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct MonRepasSaisie {
    activite_id: Uuid,
    jour: NaiveDate,
}

async fn reserver_mon_repas(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<MonRepasSaisie>,
) -> Res<StatusCode> {
    s.ent
        .repas_mon_repas_reserver_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.activite_id,
            b.jour,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler_mon_repas(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_mon_repas_annuler_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── R8 ─────────────────────────────────────────────────────────────────────────

async fn paniers(State(s): State<AppState>, se: EntSession) -> Res<Json<PaniersDuJour>> {
    s.ent
        .repas_paniers_du_jour_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Remettre {
    eleve_id: Uuid,
    activite_id: Uuid,
}

async fn remettre_panier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Remettre>,
) -> Res<StatusCode> {
    s.ent
        .repas_panier_remettre_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.eleve_id,
            b.activite_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn commandes(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<CommandeGroupe>>> {
    s.ent
        .repas_commandes_groupe_for_actor(se.etablissement_id, &se.role, p.du, p.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_commande(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CommandeGroupeSaisie>,
) -> Res<Json<serde_json::Value>> {
    let id = s
        .ent
        .repas_commande_groupe_creer_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

async fn confirmer_commande(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_commande_groupe_statut_for_actor(se.etablissement_id, se.user_id, &se.role, id, true)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler_commande(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_commande_groupe_statut_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            false,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn commandes_sorties(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<CommandeSortieRecue>>> {
    s.ent
        .repas_commandes_sorties_for_actor(se.etablissement_id, &se.role, p.du, p.au)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ConfirmerSortie {
    numero_avis: i32,
}

async fn confirmer_commande_sortie(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmerSortie>,
) -> Res<StatusCode> {
    s.ent
        .repas_commande_sortie_confirmer_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.numero_avis,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
