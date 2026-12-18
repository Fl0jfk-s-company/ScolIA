//! Routes de la recette parallèle de la paie (socle 49, lots RH5 et RH22) : import du résultat « officiel » d'un
//! logiciel de paie reconnu, comparaison avec le calcul ScolIA (K-RH1 net à payer, K-RH2 lignes, K-RH3 cumuls),
//! explication des écarts, clôture et reprise des cumuls.
//!
//! L'autorité est `ent-db` (`paie_rh22.rs`) : droits `paie.calculer`, `paie.valider` et `paie.bulletins.lire`, écarts
//! non effaçables, une seule explication par écart. **Aucun contrôle de rôle codé en dur ici.** Montants en centimes.
//! Données de paie : jamais mises en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh22::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/paie/calculs/{id}/comparaisons",
            get(comparaisons).post(importer),
        )
        .route("/paie/comparaisons/{id}", get(detail))
        .route("/paie/comparaisons/{id}/cloture", post(clore))
        .route("/paie/ecarts/{id}/explication", post(expliquer))
        .route("/paie/cumuls/reprise", post(reprendre_cumuls))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /paie/calculs/{id}/comparaisons` (`paie.bulletins.lire`).
async fn comparaisons(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ComparaisonDto>>> {
    st.ent
        .paie_comparaisons_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/calculs/{id}/comparaisons` (`paie.calculer`) : importe le résultat officiel et compare.
async fn importer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ImporterOfficielBody>,
) -> Res<Json<ComparaisonDetailDto>> {
    st.ent
        .paie_importer_officiel_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/comparaisons/{id}` (`paie.bulletins.lire`).
async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ComparaisonDetailDto>> {
    st.ent
        .paie_comparaison_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/comparaisons/{id}/cloture` (`paie.valider`) : refusée tant qu'un écart reste sans explication.
async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ComparaisonDto>> {
    st.ent
        .paie_clore_comparaison_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/ecarts/{id}/explication` (`paie.valider`) : une seule explication par écart.
async fn expliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ExpliquerEcartBody>,
) -> Res<Json<EcartDto>> {
    st.ent
        .paie_expliquer_ecart_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/cumuls/reprise` (`paie.calculer`) : reprend les cumuls d'un ancien logiciel (année sans bulletin validé).
async fn reprendre_cumuls(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReprendreCumulsBody>,
) -> Res<Json<RepriseCumulsDto>> {
    st.ent
        .paie_reprendre_cumuls_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
