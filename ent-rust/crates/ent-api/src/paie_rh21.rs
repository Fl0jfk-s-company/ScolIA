//! Routes du lot RH21 du socle 49 (paie) : veille annuelle, campagne de fin d'année et notes de version (RHP-300, RHP-301).
//!
//! L'autorité est `ent-db` (`paie_rh21.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh21::{CampagneDto, EtapeFaiteBody, NoteVersionDto, RedigerNoteBody};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/campagne/{annee}", get(campagne))
        .route(
            "/paie/campagne/{annee}/etapes/{code}/faite",
            post(etape_faite),
        )
        .route("/paie/notes-version", get(notes).post(rediger))
        .route("/paie/notes-version/{id}/signature", post(signer))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /paie/campagne/{annee}` (`rh.parametrer`) : étapes, paramètres manquants, alerte.
async fn campagne(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<i32>,
) -> Res<Json<CampagneDto>> {
    st.ent
        .rh_campagne_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            annee,
            Utc::now().date_naive(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/campagne/{annee}/etapes/{code}/faite` (`rh.parametrer`) : étape faite avec sa preuve (définitif).
async fn etape_faite(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, code)): Path<(i32, String)>,
    Json(b): Json<EtapeFaiteBody>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    st.ent
        .rh_campagne_etape_faite_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            annee,
            &code,
            &b,
            maintenant.date_naive(),
            maintenant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreAnnee {
    annee: i32,
}

/// `GET /paie/notes-version?annee=` (`rh.parametrer`).
async fn notes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<Vec<NoteVersionDto>>> {
    st.ent
        .rh_notes_version_a(s.etablissement_id, s.user_id, &s.role, f.annee)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/notes-version` (`rh.parametrer`) : rédige une note de version.
async fn rediger(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RedigerNoteBody>,
) -> Res<(StatusCode, Json<NoteVersionDto>)> {
    st.ent
        .rh_note_version_rediger_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(|n| (StatusCode::CREATED, Json(n)))
        .map_err(map_db)
}

/// `POST /paie/notes-version/{id}/signature` (`rh.parametrer`) : signature par une autre personne que le rédacteur.
async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_note_version_signer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
