//! Routes de RH19c (socle 49) : schéma des comptes de la paie, aperçu et transmission en brouillard des écritures au socle 48.
//!
//! L'autorité est `ent-db` (`paie_rh19c.rs`) : droits `paie.bulletins.lire`, `paie.valider` et `comptabilite.parametrer`, puis
//! `comptabilite.saisir` côté comptabilité. **Aucun contrôle de rôle codé en dur ici.** Données de paie : jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh19c::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/schema-comptable", get(schema))
        .route("/paie/schema-comptable/{role}", put(definir))
        .route(
            "/paie/calculs/{id}/ecritures",
            get(apercu_journal).post(transmettre_journal),
        )
        .route(
            "/paie/provisions/{id}/ecritures",
            get(apercu_provision).post(transmettre_provision),
        )
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /paie/schema-comptable` (`paie.bulletins.lire`).
async fn schema(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CompteSchemaDto>>> {
    st.ent
        .paie_schema_comptable_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /paie/schema-comptable/{role}` (`comptabilite.parametrer`).
async fn definir(
    State(st): State<AppState>,
    s: EntSession,
    Path(role): Path<String>,
    Json(b): Json<DefinirCompteBody>,
) -> Res<Json<CompteSchemaDto>> {
    st.ent
        .paie_definir_compte_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &role,
            &b,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/calculs/{id}/ecritures` (`paie.bulletins.lire`).
async fn apercu_journal(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EcriturePaieDto>> {
    st.ent
        .paie_ecriture_journal_apercu_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/calculs/{id}/ecritures` (`paie.valider`) : écriture en brouillard dans la comptabilité, jamais validée.
async fn transmettre_journal(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EcriturePaieDto>> {
    st.ent
        .paie_ecriture_journal_transmettre_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/provisions/{id}/ecritures` (`paie.bulletins.lire`).
async fn apercu_provision(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EcriturePaieDto>> {
    st.ent
        .paie_ecriture_provision_apercu_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/provisions/{id}/ecritures` (`paie.valider`).
async fn transmettre_provision(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EcriturePaieDto>> {
    st.ent
        .paie_ecriture_provision_transmettre_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}
