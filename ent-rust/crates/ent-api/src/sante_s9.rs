//! Routes du lot S9 du socle 34 (santé) : conservation, destruction, gels et dossier de liaison (`34_SANTE.md` §10.14,
//! §18 ; SAN-290, SAN-291).
//!
//! L'autorité est `ent-db` (`sante_s9.rs` : cercle de soins, direction du module, DPO). **Aucun contrôle de rôle codé
//! en dur ici.** Chemins de santé : fermés en N-0, jamais mis en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s9::{
    AccordsLiaison, DestructionVue, Detruire, Detruit, DossierLiaison, DureeVue, Echus, FixerDuree,
    GelVue, PoserGel, PreparerLiaison,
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
        .route("/sante/conservation/durees", get(durees).post(fixer))
        .route("/sante/conservation/echus", get(echus))
        .route(
            "/sante/conservation/destructions",
            get(journal).post(detruire),
        )
        .route("/sante/conservation/objets", post(effacer_objets))
        .route("/sante/conservation/gels", get(gels).post(geler))
        .route("/sante/conservation/gels/{id}/levee", post(lever))
        .route("/sante/liaison/eleves/{id}", get(accords).post(preparer))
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

async fn durees(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DureeVue>>> {
    json(
        st.ent
            .sante_conservation_durees_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn fixer(
    State(st): State<AppState>,
    s: EntSession,
    Json(f): Json<FixerDuree>,
) -> Res<Json<Vec<DureeVue>>> {
    json(
        st.ent
            .sante_conservation_fixer_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}

async fn echus(State(st): State<AppState>, s: EntSession) -> Res<Json<Echus>> {
    json(
        st.ent
            .sante_conservation_echus_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn journal(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DestructionVue>>> {
    json(
        st.ent
            .sante_destructions_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn detruire(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Detruire>,
) -> Res<Json<Detruit>> {
    json(
        st.ent
            .sante_conservation_detruire_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

async fn effacer_objets(State(st): State<AppState>, s: EntSession) -> Res<Json<i64>> {
    json(
        st.ent
            .sante_conservation_effacer_objets_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn gels(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<GelVue>>> {
    json(
        st.ent
            .sante_gels_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn geler(
    State(st): State<AppState>,
    s: EntSession,
    Json(g): Json<PoserGel>,
) -> Res<Json<Vec<GelVue>>> {
    json(
        st.ent
            .sante_gel_poser_for_actor(s.etablissement_id, s.user_id, &s.role, g)
            .await,
    )
}

async fn lever(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<GelVue>>> {
    json(
        st.ent
            .sante_gel_lever_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn accords(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AccordsLiaison>> {
    json(
        st.ent
            .sante_liaison_accords_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn preparer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PreparerLiaison>,
) -> Res<Json<DossierLiaison>> {
    json(
        st.ent
            .sante_liaison_preparer_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
            .await,
    )
}
