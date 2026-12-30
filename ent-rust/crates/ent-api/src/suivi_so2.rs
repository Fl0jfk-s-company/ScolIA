//! Routes du lot SO2 du socle 36 : information préoccupante et signalement au procureur.
//!
//! L'autorité est `ent-db` (`suivi_so2.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache. La validation
//! et la transmission d'un signalement exigent une session ouverte avec une passkey : le serveur lit l'assurance de la session.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::suivi_so2::{DossierDetail, DossierProtection, VersionIp};
use ent_db::{AssuranceSession, EntDbError};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/suivi/protection/dossiers", get(liste).post(ouvrir))
        .route("/suivi/protection/relances", get(relances))
        .route("/suivi/protection/dossiers/{id}", get(detail))
        .route(
            "/suivi/protection/dossiers/{id}/redacteurs",
            post(co_redacteur),
        )
        .route(
            "/suivi/protection/dossiers/{id}/versions",
            get(versions).post(version),
        )
        .route("/suivi/protection/dossiers/{id}/validation", post(valider))
        .route(
            "/suivi/protection/dossiers/{id}/information-titulaires",
            post(titulaires),
        )
        .route(
            "/suivi/protection/dossiers/{id}/transmission",
            post(transmettre),
        )
        .route("/suivi/protection/dossiers/{id}/retours", post(retour))
        .route("/suivi/protection/dossiers/{id}/pieces", post(piece))
        .route("/suivi/protection/dossiers/{id}/cloture", post(cloturer))
        .route("/suivi/protection/transmissions/{id}/accuse", post(accuse))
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

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

fn passkey(s: &EntSession) -> bool {
    s.assurance == AssuranceSession::Passkey
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Ouverture {
    eleve_id: Uuid,
    nature: String,
}

#[derive(Debug, Deserialize)]
struct Designation {
    user_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Texte {
    texte: String,
}

#[derive(Debug, Deserialize)]
struct Information {
    informes: bool,
    motif_code: Option<String>,
    moyen: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Transmission {
    canal: String,
    #[serde(default)]
    copie_crip: bool,
}

#[derive(Debug, Deserialize)]
struct Retour {
    nature_code: String,
    recu_le: NaiveDate,
    objet_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Objet {
    objet_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Cloture {
    motif_code: String,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<DossierProtection>>> {
    json(
        st.ent
            .ip_dossiers_lister(s.etablissement_id, s.user_id, &s.role, f.eleve_id)
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<Ouverture>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .ip_ouvrir(
            s.etablissement_id,
            s.user_id,
            &s.role,
            o.eleve_id,
            &o.nature,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn relances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<Uuid>>> {
    json(
        st.ent
            .ip_relances_dues(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierDetail>> {
    json(
        st.ent
            .ip_dossier_lire(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn co_redacteur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Designation>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ip_co_redacteur_designer(s.etablissement_id, s.user_id, &s.role, id, d.user_id)
            .await,
    )
}

async fn versions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VersionIp>>> {
    json(
        st.ent
            .ip_versions_lire(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn version(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<Texte>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .ip_version_ajouter(s.etablissement_id, s.user_id, &s.role, id, &t.texte)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .ip_valider(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            s.session_id,
            passkey(&s),
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn titulaires(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Information>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ip_titulaires_consigner(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                i.informes,
                i.motif_code.as_deref(),
                i.moyen.as_deref(),
            )
            .await,
    )
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<Transmission>,
) -> Res<(StatusCode, Json<Vec<Uuid>>)> {
    st.ent
        .ip_transmettre(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &t.canal,
            t.copie_crip,
            passkey(&s),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retour(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Retour>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .ip_retour_enregistrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &r.nature_code,
            r.recu_le,
            r.objet_id,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<Objet>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ip_piece_ajouter(s.etablissement_id, s.user_id, &s.role, id, o.objet_id)
            .await,
    )
}

async fn cloturer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Cloture>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ip_cloturer(s.etablissement_id, s.user_id, &s.role, id, &c.motif_code)
            .await,
    )
}

async fn accuse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<Objet>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ip_accuse_deposer(s.etablissement_id, s.user_id, &s.role, id, o.objet_id)
            .await,
    )
}
