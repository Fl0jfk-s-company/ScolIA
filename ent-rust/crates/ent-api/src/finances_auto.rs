//! Routes des automatismes de facturation (`ent-db/finances_auto.rs`) : brouillons à jour et triés, gestes par élève ou foyer,
//! contrôles, crédits d'avance, pauses et relances en lot. Droits et journal dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_types::finances_auto::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/finances/auto/reglages",
            get(reglages).put(modifier_reglages),
        )
        .route("/finances/auto/actualiser", post(actualiser))
        .route("/finances/auto/brouillons", get(brouillons))
        .route("/finances/auto/brouillons/{id}/de-cote", put(de_cote))
        .route(
            "/finances/auto/exceptions",
            get(exceptions).post(creer_exception),
        )
        .route(
            "/finances/auto/exceptions/{id}/{decision}",
            post(decider_exception),
        )
        .route("/finances/auto/controles", get(controles))
        .route("/finances/auto/controles/normal", post(controle_normal))
        .route("/finances/auto/credits", get(credits))
        .route("/finances/auto/credits/deduire", post(deduire))
        .route("/finances/auto/credits/reserver", post(reserver))
        .route("/finances/auto/pauses", get(pauses).post(pauser))
        .route("/finances/auto/pauses/{id}", delete(lever_pause))
        .route("/finances/auto/relances/confirmer", post(confirmer_lot))
        .route("/finances/auto/tarifs/retenus/{eleve}", get(retenus))
        .route("/finances/auto/tarifs/forcer", post(forcer))
        .route("/finances/auto/tarifs/forcer/{id}", delete(retirer_forcage))
        .route("/finances/auto/repas", post(repas))
        .route("/finances/auto/ecarts", get(ecarts))
        .route("/finances/auto/ecarts/preparer", post(preparer))
        .route(
            "/finances/auto/credits/accords",
            get(accords).post(noter_accord),
        )
        .route(
            "/finances/famille/accord-credit",
            get(mes_accords).post(mon_accord),
        )
        .route("/finances/auto/tarifs/choix", get(choix))
        .route("/finances/auto/tarifs/effectifs/{id}", get(effectifs))
}

#[derive(Deserialize)]
struct Annee {
    annee_scolaire: Option<String>,
}

async fn reglages(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ReglagesFacturationAutoDto>> {
    st.ent
        .reglages_facturation_auto_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier_reglages(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglagesFacturationAutoDto>,
) -> Res<StatusCode> {
    st.ent
        .modifier_reglages_facturation_auto_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn actualiser(State(st): State<AppState>, s: EntSession) -> Res<Json<ActualisationDto>> {
    st.ent
        .actualiser_brouillons_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn brouillons(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<BrouillonTriDto>>> {
    st.ent
        .tri_brouillons_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn de_cote(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MiseDeCoteBody>,
) -> Res<StatusCode> {
    st.ent
        .mettre_de_cote_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.mettre_de_cote)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exceptions(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<ExceptionDto>>> {
    st.ent
        .exceptions_facturation_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_scolaire)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_exception(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExceptionBody>,
) -> Res<(StatusCode, Json<ExceptionDto>)> {
    let d = st
        .ent
        .creer_exception_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn decider_exception(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, decision)): Path<(Uuid, String)>,
) -> Res<Json<ExceptionDto>> {
    st.ent
        .decider_exception_for_actor(s.etablissement_id, s.user_id, &s.role, id, &decision)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn controles(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<ControleDto>>> {
    st.ent
        .controles_facturation_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_scolaire)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn controle_normal(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ControleNormalBody>,
) -> Res<StatusCode> {
    st.ent
        .declarer_controle_normal_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn credits(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CreditDeductibleDto>>> {
    st.ent
        .credits_deductibles_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deduire(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeductionsBody>,
) -> Res<Json<i64>> {
    st.ent
        .deduire_credits_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reserver(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReserverCreditBody>,
) -> Res<StatusCode> {
    st.ent
        .reserver_credit_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn pauses(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PauseRelanceDto>>> {
    st.ent
        .pauses_relances_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn pauser(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PauseRelanceBody>,
) -> Res<StatusCode> {
    st.ent
        .mettre_en_pause_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn lever_pause(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .lever_pause_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn confirmer_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RelancesLotBody>,
) -> Res<Json<RelancesLotDto>> {
    st.ent
        .confirmer_relances_lot_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn choix(State(st): State<AppState>, s: EntSession) -> Res<Json<ChoixTarifsDto>> {
    st.ent
        .choix_tarifs_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn effectifs(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EffectifTarifDto>>> {
    st.ent
        .effectifs_tarifs_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retenus(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<TarifRetenuDto>>> {
    let annee = q.annee_scolaire.ok_or((
        StatusCode::BAD_REQUEST,
        "année scolaire obligatoire".to_string(),
    ))?;
    st.ent
        .tarifs_retenus_for_actor(s.etablissement_id, s.user_id, &s.role, &annee, eleve)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn forcer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<TarifForceBody>,
) -> Res<StatusCode> {
    st.ent
        .forcer_tarif_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer_forcage(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .retirer_forcage_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ecarts(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<EcartDto>>> {
    let annee = q.annee_scolaire.ok_or((
        StatusCode::BAD_REQUEST,
        "année scolaire obligatoire".to_string(),
    ))?;
    st.ent
        .ecarts_facturation_for_actor(s.etablissement_id, s.user_id, &s.role, &annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repas(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RepasPeriodeBody>,
) -> Res<Json<RepasPeriodeDto>> {
    st.ent
        .repas_periode_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RegularisationsBody>,
) -> Res<Json<i64>> {
    st.ent
        .preparer_regularisations_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn accords(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AccordCreditDto>>> {
    st.ent
        .accords_credit_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn noter_accord(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AccordCreditBody>,
) -> Res<StatusCode> {
    st.ent
        .noter_accord_credit_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mes_accords(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AccordCreditDto>>> {
    st.ent
        .mes_accords_credit(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_accord(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AccordCreditBody>,
) -> Res<StatusCode> {
    st.ent
        .donner_mon_accord_credit(s.etablissement_id, s.user_id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
