//! Routes du lot IN1 du socle 35 (inclusion) : réglages, référents, invités extérieurs, journal des accès
//! (`35_INCLUSION.md` §13.1, INC-100 à INC-106, INC-270).
//!
//! L'autorité est `ent-db` (`inclusion_in1.rs` : direction ou référent, invité actif). **Aucun contrôle de rôle codé en
//! dur ici** (R-INC29 : une seule porte de service). Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_db::inclusion_in1::{
    DesignerReferent, EleveInvite, InviteVue, LigneJournal, MesAcces, ModifierParametres,
    NouvelInvite, Parametres, ReferentVue,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/mes-acces", get(mes_acces))
        .route(
            "/inclusion/parametres",
            get(parametres).put(modifier_parametres),
        )
        .route("/inclusion/referents", get(referents).post(designer))
        .route("/inclusion/referents/{id}", delete(retirer_referent))
        .route("/inclusion/invites", get(invites).post(inviter))
        .route("/inclusion/invites/{id}/revocation", post(revoquer))
        .route("/inclusion/mes-eleves", get(mes_eleves))
        .route("/inclusion/mes-eleves/{eleve}", get(ouvrir_eleve))
        .route("/inclusion/journal", get(journal))
        // Données de gestion de l'inclusion : jamais mises en cache (navigateur, proxy).
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn mes_acces(State(st): State<AppState>, s: EntSession) -> Res<Json<MesAcces>> {
    json(
        st.ent
            .inclusion_mes_acces_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<Parametres>> {
    json(
        st.ent
            .inclusion_parametres_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn modifier_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(m): Json<ModifierParametres>,
) -> Res<Json<Parametres>> {
    json(
        st.ent
            .inclusion_parametres_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, m)
            .await,
    )
}

async fn referents(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ReferentVue>>> {
    json(
        st.ent
            .inclusion_referents_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DesignerReferent>,
) -> Res<(StatusCode, Json<ReferentVue>)> {
    st.ent
        .inclusion_referent_designer_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_referent_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn invites(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<InviteVue>>> {
    json(
        st.ent
            .inclusion_invites_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn inviter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelInvite>,
) -> Res<(StatusCode, Json<InviteVue>)> {
    st.ent
        .inclusion_invite_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn revoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_invite_revoquer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_eleves(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EleveInvite>>> {
    json(
        st.ent
            .inclusion_invite_mes_eleves_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ouvrir_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<EleveInvite>> {
    json(
        st.ent
            .inclusion_invite_eleve_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreJournal {
    eleve: Option<Uuid>,
    limite: Option<i64>,
}

async fn journal(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreJournal>,
) -> Res<Json<Vec<LigneJournal>>> {
    json(
        st.ent
            .inclusion_journal_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve, f.limite)
            .await,
    )
}
