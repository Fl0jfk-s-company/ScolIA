//! Routes du lot SO3 du socle 36 : préoccupations entrantes (signaler, file, prise en charge, orientation, ajouts).
//!
//! L'autorité est `ent-db` (`suivi_so3.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache. L'émetteur
//! ne reçoit que le statut de ses préoccupations (R-SOC11) ; la file et le texte vont au seul destinataire.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::suivi_so3::{DetailPreoccupation, LignePreoccupation, StatutPreoccupation};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/suivi/preoccupations", post(signaler))
        .route("/suivi/preoccupations/mes-statuts", get(mes_statuts))
        .route("/suivi/preoccupations/file", get(file))
        .route("/suivi/preoccupations/{id}", get(lire))
        .route("/suivi/preoccupations/{id}/prise", post(prendre))
        .route("/suivi/preoccupations/{id}/orientation", post(orienter))
        .route("/suivi/preoccupations/{id}/ajouts", post(ajouter))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

/// Accusé d'un signalement : `personne_prevenue` à faux renvoie l'émetteur vers le 119, sans la cause.
#[derive(Debug, Serialize)]
struct Accuse {
    id: Uuid,
    personne_prevenue: bool,
}

#[derive(Debug, Deserialize)]
struct Signalement {
    eleve_id: Uuid,
    origine: String,
    origine_ref: Option<Uuid>,
    destinataire_cercle: Option<String>,
    destinataire_agent_id: Option<Uuid>,
    #[serde(default)]
    danger_immediat: bool,
    texte: String,
}

#[derive(Debug, Deserialize)]
struct FiltreFile {
    #[serde(default)]
    ouvertes: bool,
}

#[derive(Debug, Deserialize)]
struct Orientation {
    orientation: String,
    motif_code: Option<String>,
}

#[derive(Debug, Serialize)]
struct Orientee {
    dossier_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Ajout {
    complement: Option<String>,
    eleve_corrige: Option<Uuid>,
    regroupee_avec: Option<Uuid>,
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<Signalement>,
) -> Res<(StatusCode, Json<Accuse>)> {
    let cercle = p.destinataire_cercle.as_deref().unwrap_or("protection");
    st.ent
        .preoccupation_signaler_avec_accuse(
            s.etablissement_id,
            s.user_id,
            &s.role,
            p.eleve_id,
            &p.origine,
            p.origine_ref,
            cercle,
            p.destinataire_agent_id,
            p.danger_immediat,
            &p.texte,
        )
        .await
        .map(|(id, personne_prevenue)| {
            (
                StatusCode::CREATED,
                Json(Accuse {
                    id,
                    personne_prevenue,
                }),
            )
        })
        .map_err(map_db)
}

async fn mes_statuts(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<StatutPreoccupation>>> {
    json(
        st.ent
            .preoccupations_mes_statuts(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn file(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreFile>,
) -> Res<Json<Vec<LignePreoccupation>>> {
    json(
        st.ent
            .preoccupations_file(s.etablissement_id, s.user_id, &s.role, f.ouvertes)
            .await,
    )
}

async fn lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailPreoccupation>> {
    json(
        st.ent
            .preoccupation_lire(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn prendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .preoccupation_prendre(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn orienter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<Orientation>,
) -> Res<Json<Orientee>> {
    st.ent
        .preoccupation_orienter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &o.orientation,
            o.motif_code.as_deref(),
        )
        .await
        .map(|dossier_id| Json(Orientee { dossier_id }))
        .map_err(map_db)
}

async fn ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Ajout>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .preoccupation_ajouter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            a.complement.as_deref(),
            a.eleve_corrige,
            a.regroupee_avec,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}
