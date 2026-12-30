//! Routes du lot IN4a du socle 35 (inclusion) : accompagnement humain — affectation, plages, notes
//! (`35_INCLUSION.md` §9.6, INC-180 à INC-190).
//!
//! L'autorité est `ent-db` (`inclusion_in4a.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in4a::{
    AccompagnementVue, AffecterAccompagnant, DefinirPlages, MonAccompagne, NoteVue, NouvelleNote,
    PlagesDefinies, Remplacer, SyntheseAccompagnement, TerminerAccompagnement,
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
        .route("/inclusion/accompagnements", get(liste).post(affecter))
        .route("/inclusion/accompagnements/{id}/plages", post(plages))
        .route("/inclusion/accompagnements/{id}/fin", post(terminer))
        .route(
            "/inclusion/accompagnements/{id}/remplacement",
            post(remplacer),
        )
        .route(
            "/inclusion/accompagnements/{id}/notes",
            get(notes).post(noter),
        )
        .route("/inclusion/accompagnement-synthese", get(synthese))
        .route("/inclusion/mes-accompagnes", get(mes_accompagnes))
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

#[derive(Debug, Deserialize)]
struct Filtre {
    eleve: Option<Uuid>,
    #[serde(default)]
    clos: bool,
}

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

async fn affecter(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<AffecterAccompagnant>,
) -> Res<(StatusCode, Json<AccompagnementVue>)> {
    st.ent
        .inclusion_accompagnement_affecter_for_actor(s.etablissement_id, s.user_id, &s.role, a)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<AccompagnementVue>>> {
    json(
        st.ent
            .inclusion_accompagnements_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.eleve,
                f.clos,
            )
            .await,
    )
}

async fn plages(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DefinirPlages>,
) -> Res<Json<PlagesDefinies>> {
    json(
        st.ent
            .inclusion_plages_definir_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
            .await,
    )
}

async fn terminer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TerminerAccompagnement>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_accompagnement_terminer_for_actor(s.etablissement_id, s.user_id, &s.role, id, t)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn remplacer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Remplacer>,
) -> Res<Json<AccompagnementVue>> {
    json(
        st.ent
            .inclusion_accompagnement_remplacer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                r,
            )
            .await,
    )
}

async fn notes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<NoteVue>>> {
    json(
        st.ent
            .inclusion_accompagnement_notes_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleNote>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_accompagnement_noter_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn synthese(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SyntheseAccompagnement>>> {
    json(
        st.ent
            .inclusion_accompagnement_synthese_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn mes_accompagnes(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonAccompagne>>> {
    json(
        st.ent
            .inclusion_mes_accompagnes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
