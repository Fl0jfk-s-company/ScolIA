//! Socle 17, lot AN4 : attentes d'une campagne, suivi, papier, exports et `publier_depuis`.
//! Les droits, la portée et le cloisonnement des familles sont jugés par `ent-db`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::publications::PublicationVue;
use ent_db::publications_an4::{
    Attente, AttentesSaisie, ChoixAttentes, Coupon, MonAttente, PapierSaisie, ProlongerAttente,
    PublierDepuis, SuiviAttentes,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (axum::http::StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/publications/mes-attentes", get(mes_attentes))
        .route("/publications/attentes-choix", get(choix))
        .route("/publications/depuis", post(depuis))
        .route("/publications/{id}/attentes", get(attentes).put(definir))
        .route("/publications/{id}/attentes/suivi", get(suivi))
        .route("/publications/{id}/attentes/export.csv", get(export))
        .route("/publications/{id}/attentes/coupons", get(coupons))
        .route("/publications/{id}/attentes/{attente}/papier", post(papier))
        .route(
            "/publications/{id}/attentes/{attente}/prolonger",
            put(prolonger),
        )
        .route(
            "/publications/{id}/attentes/{attente}/cloturer",
            post(cloturer),
        )
}

async fn mes_attentes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MonAttente>>> {
    s.ent
        .pub_mes_attentes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn choix(State(s): State<AppState>, se: EntSession) -> Res<Json<ChoixAttentes>> {
    s.ent
        .pub_attentes_choix_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn depuis(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PublierDepuis>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_publier_depuis_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attentes(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Attente>>> {
    s.ent
        .pub_attentes_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AttentesSaisie>,
) -> Res<Json<Vec<Attente>>> {
    s.ent
        .pub_attentes_definir_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SuiviAttentes>> {
    s.ent
        .pub_attentes_suivi_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let csv = s
        .ent
        .pub_attentes_csv_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    let mut r = axum::response::Response::new(axum::body::Body::from(csv));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"campagne-suivi.csv\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}

async fn coupons(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Coupon>>> {
    s.ent
        .pub_attentes_coupons_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn papier(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, attente)): Path<(Uuid, Uuid)>,
    Json(b): Json<PapierSaisie>,
) -> Res<Json<bool>> {
    s.ent
        .pub_attente_papier_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            attente,
            b.eleve_id,
        )
        .await
        .map(|()| Json(true))
        .map_err(map_db)
}

async fn prolonger(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, attente)): Path<(Uuid, Uuid)>,
    Json(b): Json<ProlongerAttente>,
) -> Res<Json<Vec<Attente>>> {
    s.ent
        .pub_attente_echeance_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            attente,
            Some(b.echeance),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cloturer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, attente)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<Attente>>> {
    s.ent
        .pub_attente_echeance_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            attente,
            None,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
