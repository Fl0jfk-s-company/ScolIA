//! Routes `/agenda/sessions*` (socle 19, lot AG6). L'autorité est `ent-db::agenda_sessions` : ces routes
//! ne font que traduire HTTP ↔ service.

use axum::extract::{Path, State};
use axum::http::header;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::agenda_sessions::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agenda/sessions", get(liste).post(creer))
        .route("/agenda/sessions/{id}", get(lire))
        .route("/agenda/sessions/{id}/creneaux", post(creneau))
        .route("/agenda/sessions/{id}/ouvrir", post(ouvrir))
        .route("/agenda/sessions/{id}/fermer", post(fermer))
        .route("/agenda/sessions/{id}/annuler", post(annuler))
        .route(
            "/agenda/sessions/{id}/creneaux/{creneau}/annuler",
            post(annuler_creneau),
        )
        .route("/agenda/sessions/{id}/message", post(message))
        .route("/agenda/session-creneaux/{id}/inscrire", post(inscrire))
        .route("/agenda/session-creneaux/{id}/pointages", put(pointer))
        .route(
            "/agenda/session-inscriptions/{id}/annuler",
            post(desinscrire),
        )
        .route(
            "/agenda/sessions/{id}/lien",
            get(lien_etat).post(lien_activer).delete(lien_revoquer),
        )
        .route("/agenda/sessions/{id}/par-voeux", put(regler_voeux))
        .route("/agenda/sessions/{id}/voeux", put(deposer_voeux))
        .route("/agenda/sessions/{id}/repartition", post(repartir))
        .route("/agenda/sessions/{id}/inscrits.csv", get(export_inscrits))
        .route("/public/seances/consulter", post(seance_publique))
}

/// Sans session : le jeton (dans le corps) fait foi ; rien de nominatif ; débit limité (`anti_abus`).
async fn seance_publique(
    State(s): State<AppState>,
    t: TenantHote,
    Json(j): Json<JetonSeance>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let vue = s
        .ent
        .session_publique(t.etablissement_id, &j.jeton)
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(vue)))
}

async fn lien_etat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<EtatLienSession> {
    s.ent
        .session_lien_etat(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lien_activer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<ActivationLien>,
) -> Res<LienSessionCree> {
    s.ent
        .session_lien_activer(se.etablissement_id, se.user_id, &se.role, id, a)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lien_revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<EtatLienSession> {
    s.ent
        .session_lien_revoquer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler_voeux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReglageVoeux>,
) -> Res<SessionDetail> {
    s.ent
        .session_voeux_regler(se.etablissement_id, se.user_id, &se.role, id, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deposer_voeux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<SaisieVoeux>,
) -> Res<SessionDetail> {
    s.ent
        .session_voeux_deposer(se.etablissement_id, se.user_id, &se.role, id, v)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repartir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemandeRepartition>,
) -> Res<ApercuRepartition> {
    s.ent
        .session_repartir(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export_inscrits(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let csv = s
        .ent
        .session_inscrits_csv(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"inscrits.csv\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        csv,
    ))
}

async fn liste(State(s): State<AppState>, se: EntSession) -> Res<ListeSessions> {
    s.ent
        .sessions_lister(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleSession>,
) -> Res<SessionDetail> {
    s.ent
        .session_creer(se.etablissement_id, se.user_id, &se.role, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<SessionDetail> {
    s.ent
        .session_lire(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creneau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauCreneau>,
) -> Res<SessionDetail> {
    s.ent
        .session_creneau_ajouter(se.etablissement_id, se.user_id, &se.role, id, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<OuvertureSession>,
) -> Res<ResultatEnvoi> {
    s.ent
        .session_ouvrir(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fermer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<SessionDetail> {
    s.ent
        .session_fermer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AnnulationSession>,
) -> Res<ResultatEnvoi> {
    s.ent
        .session_annuler(se.etablissement_id, se.user_id, &se.role, id, None, a)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_creneau(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, creneau)): Path<(Uuid, Uuid)>,
    Json(a): Json<AnnulationSession>,
) -> Res<ResultatEnvoi> {
    s.ent
        .session_annuler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            Some(creneau),
            a,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn message(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MessageSession>,
) -> Res<ResultatEnvoi> {
    s.ent
        .session_message(se.etablissement_id, se.user_id, &se.role, id, m)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn inscrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<InscrireSession>,
) -> Res<SessionDetail> {
    s.ent
        .session_inscrire(se.etablissement_id, se.user_id, &se.role, id, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn pointer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PointagesSession>,
) -> Res<SessionDetail> {
    s.ent
        .session_pointer(se.etablissement_id, se.user_id, &se.role, id, p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn desinscrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<SessionDetail> {
    s.ent
        .session_desinscrire(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
