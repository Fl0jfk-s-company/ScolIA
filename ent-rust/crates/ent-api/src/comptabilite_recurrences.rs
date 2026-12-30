//! Routes du socle 48, lot CG3b : demandes d'achat récurrentes (`/comptabilite/recurrences/*`), relances du valideur et propositions de
//! regroupement (`/comptabilite/achats/relances/*`, `/comptabilite/achats/regroupables`).
//!
//! Aucune règle ici : droits (`achats.demander` pour ses récurrences et ses relances, `achats.valider`, `budget.voter` et
//! `achats.commander` pour lire, `comptabilite.parametrer` pour les réglages), visibilité et séparation des tâches sont dans `ent-db`.
//! Types JSON : `ent_types::comptabilite_recurrences`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::comptabilite_recurrences::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/comptabilite/recurrences", get(liste).post(creer))
        .route("/comptabilite/recurrences/{id}", get(detail).put(modifier))
        .route("/comptabilite/recurrences/{id}/generer", post(generer))
        .route("/comptabilite/recurrences/{id}/suspendre", post(suspendre))
        .route("/comptabilite/recurrences/{id}/reprendre", post(reprendre))
        .route("/comptabilite/recurrences/{id}/terminer", post(terminer))
        .route(
            "/comptabilite/achats/relances/parametres",
            get(parametres).put(modifier_parametres),
        )
        .route("/comptabilite/achats/relances/en-attente", get(en_attente))
        .route(
            "/comptabilite/achats/relances/{id}/relancer",
            post(relancer),
        )
        .route("/comptabilite/achats/regroupables", get(regroupables))
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRecurrences>,
) -> Res<Json<Vec<RecurrenceDto>>> {
    Ok(Json(
        st.ent
            .cg_recurrences_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerRecurrenceBody>,
) -> Res<(StatusCode, Json<RecurrenceDetailDto>)> {
    let d = st
        .ent
        .cg_creer_recurrence_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RecurrenceDetailDto>> {
    Ok(Json(
        st.ent
            .cg_recurrence_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CreerRecurrenceBody>,
) -> Res<Json<RecurrenceDetailDto>> {
    Ok(Json(
        st.ent
            .cg_modifier_recurrence_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn generer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GenerationRecurrenceDto>> {
    Ok(Json(
        st.ent
            .cg_generer_recurrence_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn changer(
    st: AppState,
    s: EntSession,
    id: Uuid,
    geste: &str,
    b: Option<EtatRecurrenceBody>,
) -> Res<Json<RecurrenceDetailDto>> {
    let b = b.unwrap_or_default();
    Ok(Json(
        st.ent
            .cg_changer_etat_recurrence_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                geste,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn suspendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    b: Option<Json<EtatRecurrenceBody>>,
) -> Res<Json<RecurrenceDetailDto>> {
    changer(st, s, id, "suspendre", b.map(|j| j.0)).await
}

async fn reprendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RecurrenceDetailDto>> {
    changer(st, s, id, "reprendre", None).await
}

async fn terminer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    b: Option<Json<EtatRecurrenceBody>>,
) -> Res<Json<RecurrenceDetailDto>> {
    changer(st, s, id, "terminer", b.map(|j| j.0)).await
}

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<AchatsParametreDto>> {
    Ok(Json(
        st.ent
            .cg_achats_relance_parametres_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ModifierAchatsParametreBody>,
) -> Res<Json<AchatsParametreDto>> {
    Ok(Json(
        st.ent
            .cg_achats_relance_parametres_modifier_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn en_attente(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEnAttente>,
) -> Res<Json<Vec<DemandeEnAttenteDto>>> {
    Ok(Json(
        st.ent
            .cg_demandes_en_attente_a(s.etablissement_id, s.user_id, &s.role, &f, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn relancer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RelanceResultatDto>> {
    Ok(Json(
        st.ent
            .cg_relancer_demande_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn regroupables(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<GroupeRegroupableDto>>> {
    Ok(Json(
        st.ent
            .cg_demandes_regroupables_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}
