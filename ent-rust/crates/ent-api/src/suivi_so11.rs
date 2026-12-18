//! Routes du lot SO11 du socle 36 : conservation (durées, échéances, destruction décidée par un humain, journal des destructions).
//!
//! L'autorité est `ent-db` (`suivi_so11.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::suivi_so11::{Destruction, DureeConservation, Echeance};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/suivi/conservation/durees", get(durees).post(fixer_duree))
        .route("/suivi/conservation/echeances", get(echeances))
        .route("/suivi/conservation/destruction", post(detruire))
        .route("/suivi/conservation/journal", get(journal))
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
struct Duree {
    categorie: String,
    mois: i32,
}

#[derive(Debug, Deserialize)]
struct Cible {
    categorie: String,
    objet_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
struct Detruit {
    supprimes: u64,
}

async fn durees(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DureeConservation>>> {
    json(
        st.ent
            .conservation_durees_lire(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn fixer_duree(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Duree>,
) -> Res<StatusCode> {
    st.ent
        .conservation_duree_ecrire(s.etablissement_id, s.user_id, &s.role, &d.categorie, d.mois)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn echeances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<Echeance>>> {
    json(
        st.ent
            .conservation_echeances(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn detruire(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Cible>,
) -> Res<Json<Detruit>> {
    st.ent
        .conservation_detruire(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &c.categorie,
            c.objet_id,
        )
        .await
        .map(|supprimes| Json(Detruit { supprimes }))
        .map_err(map_db)
}

async fn journal(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<Destruction>>> {
    json(
        st.ent
            .conservation_journal(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
