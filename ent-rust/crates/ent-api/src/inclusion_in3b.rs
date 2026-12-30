//! Routes du lot IN3b du socle 35 (inclusion) : lecture, application et non-application des mesures
//! (`35_INCLUSION.md` §9.5, INC-164 à INC-169).
//!
//! L'autorité est `ent-db` (`inclusion_in3b.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in3b::{
    AccuserLecture, EleveAmenage, MesureServie, MonSignalement, NoterApplication, SignalementVue,
    SignalerNonApplication, SyntheseApplication, TraiterSignalement, VersionSansLecture,
};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/mesures/lecture", post(accuser))
        .route("/inclusion/mesures/non-lues", get(non_lues))
        .route("/inclusion/mes-eleves-amenages", get(mes_eleves_amenages))
        .route("/inclusion/mesures/application", post(noter))
        .route("/inclusion/mesures/application/synthese", get(synthese))
        .route(
            "/inclusion/mesures/signalements",
            get(signalements).post(signaler),
        )
        .route(
            "/inclusion/mesures/signalements/{id}/reponse",
            post(traiter),
        )
        .route("/inclusion/mesures/mes-signalements", get(mes_signalements))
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

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

async fn accuser(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<AccuserLecture>,
) -> Res<Json<Vec<MesureServie>>> {
    json(
        st.ent
            .inclusion_mesures_accuser_for_actor(s.etablissement_id, s.user_id, &s.role, a)
            .await,
    )
}

#[derive(serde::Deserialize)]
struct Parmi {
    /// Identifiants séparés par des virgules (élèves d'une feuille d'appel).
    eleves: Option<String>,
}

async fn mes_eleves_amenages(
    State(st): State<AppState>,
    s: EntSession,
    axum::extract::Query(q): axum::extract::Query<Parmi>,
) -> Res<Json<Vec<EleveAmenage>>> {
    let parmi: Option<Vec<Uuid>> = q.eleves.map(|l| {
        l.split(',')
            .filter_map(|x| Uuid::parse_str(x).ok())
            .take(300)
            .collect()
    });
    json(
        st.ent
            .inclusion_amenages_parmi_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                parmi.as_deref(),
            )
            .await,
    )
}

async fn non_lues(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<VersionSansLecture>>> {
    json(
        st.ent
            .inclusion_mesures_non_lues_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn noter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NoterApplication>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_application_noter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn synthese(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SyntheseApplication>>> {
    json(
        st.ent
            .inclusion_application_synthese_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SignalerNonApplication>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_non_application_signaler_for_actor(s.etablissement_id, s.user_id, &s.role, b)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn signalements(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SignalementVue>>> {
    json(
        st.ent
            .inclusion_signalements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn mes_signalements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonSignalement>>> {
    json(
        st.ent
            .inclusion_mes_signalements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn traiter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TraiterSignalement>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_signalement_traiter_for_actor(s.etablissement_id, s.user_id, &s.role, id, t)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
