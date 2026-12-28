//! Routes de la reprise d'un ancien logiciel par fichier tableur. L'autorité (droit
//! `imports.appliquer`) est dans `ent-db` (`reprise_fichiers.rs`). Rien n'est mis en cache.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::reprise_fichiers::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

/// Un fichier de 8 Mo, ses guillemets doublés dans l'enveloppe JSON compris.
const CORPS_MAX: usize = 20 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/reprise-fichiers/colonnes", post(colonnes))
        .route("/reprise-fichiers/convertir", post(convertir))
        .route("/reprise-fichiers/essais", post(essai))
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .route("/reprise-fichiers/lots", get(lots))
        .route("/reprise-fichiers/lots/{id}", get(rapport))
        .route("/reprise-fichiers/lots/{id}/lignes", get(lignes))
        .route("/reprise-fichiers/lots/{id}/appliquer", post(appliquer))
        .route("/reprise-fichiers/lots/{id}/annuler", post(annuler))
        .route(
            "/reprise-fichiers/lots/{id}/comparaison-absences",
            get(comparaison),
        )
        .route("/reprise-fichiers/eleves/{id}/historique", get(historique))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn colonnes(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<LireColonnesBody>,
) -> Res<ColonnesLues> {
    st.ent
        .reprise_colonnes_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn convertir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EssaiBody>,
) -> Res<Converti> {
    st.ent
        .reprise_convertir_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn essai(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EssaiBody>,
) -> Res<RapportLot> {
    st.ent
        .reprise_essai_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lots(State(st): State<AppState>, s: EntSession) -> Res<Vec<LotRepriseDto>> {
    st.ent
        .reprise_lots_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rapport(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RapportLot> {
    st.ent
        .reprise_rapport_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(serde::Deserialize)]
struct Page {
    #[serde(default)]
    decalage: i64,
}

async fn lignes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(p): Query<Page>,
) -> Res<Vec<LigneLot>> {
    st.ent
        .reprise_lignes_for_actor(s.etablissement_id, s.user_id, &s.role, id, p.decalage)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RapportLot> {
    st.ent
        .reprise_appliquer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RapportLot> {
    st.ent
        .reprise_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn comparaison(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ComparaisonAbsences> {
    st.ent
        .reprise_comparer_absences_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn historique(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Vec<LigneHistorique>> {
    st.ent
        .reprise_historique_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
