//! Routes de la prévention des atteintes aux élèves (`/prevention/*`, migration 7010). L'autorité est `ent-db`
//! (`prevention.rs` : action `prevention.gerer`, désignation sur une campagne, autorité parentale pour les familles).
//! Aucune réponse d'élève ne transite ici.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::EntDbError;
use ent_types::prevention::*;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/prevention/reglages", get(reglages).post(regler))
        .route("/prevention/campagnes", get(campagnes).post(creer))
        .route("/prevention/campagnes/{id}", get(campagne))
        .route("/prevention/campagnes/{id}/cloture", post(clore))
        .route("/prevention/campagnes/{id}/designations", post(designer))
        .route(
            "/prevention/designations/{id}/retrait",
            post(retirer_designe),
        )
        .route("/prevention/campagnes/{id}/seances", post(prevoir))
        .route("/prevention/seances/{id}/etat", post(seance_etat))
        .route("/prevention/enveloppes", post(sceller))
        .route("/prevention/enveloppes/{id}/destruction", post(detruire))
        .route(
            "/prevention/campagnes/{id}/information-familles",
            post(informer),
        )
        .route(
            "/prevention/campagnes/{id}/oppositions",
            post(opposition_papier),
        )
        .route(
            "/prevention/oppositions/{id}/retrait",
            post(retirer_opposition),
        )
        .route(
            "/prevention/campagnes/{id}/entretiens",
            post(ouvrir_entretien),
        )
        .route("/prevention/entretiens/{id}/fait", post(entretien_fait))
        .route("/prevention/famille", get(famille))
        .route(
            "/prevention/famille/campagnes/{id}/opposition",
            post(famille_opposer),
        )
        .route(
            "/prevention/famille/campagnes/{id}/retrait",
            post(famille_retirer),
        )
        .route("/prevention/faits-graves", get(faits).post(noter_fait))
        .route(
            "/prevention/faits-graves/{id}/transmission",
            post(transmettre),
        )
        .route(
            "/prevention/faits-graves/sources",
            get(sources).post(noter_depuis_source),
        )
        .route("/prevention/faits-graves/types", get(types_incident))
        .route("/prevention/faits-graves/types/{id}", post(regler_type))
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn reglages(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglagesPreventionDto>> {
    json(
        st.ent
            .prev_reglages_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<ReglagesPreventionDto>,
) -> Res<Json<ReglagesPreventionDto>> {
    json(
        st.ent
            .prev_regler_for_actor(s.etablissement_id, s.user_id, &s.role, &e)
            .await,
    )
}

async fn campagnes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CampagneDto>>> {
    json(
        st.ent
            .prev_campagnes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<NouvelleCampagneBody>,
) -> Res<(StatusCode, Json<CampagneDto>)> {
    st.ent
        .prev_creer_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, &e)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn campagne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CampagneDetailDto>> {
    json(
        st.ent
            .prev_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn clore(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_clore_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<DesignerBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_designer_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e)
            .await,
    )
}

async fn retirer_designe(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_retirer_designe_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn prevoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<NouvelleSeanceBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_prevoir_seance_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e)
            .await,
    )
}

async fn seance_etat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EtatSeanceBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_seance_etat_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e)
            .await,
    )
}

async fn sceller(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<NouvelleEnveloppeBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_sceller_for_actor(s.etablissement_id, s.user_id, &s.role, &e)
            .await,
    )
}

async fn detruire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_detruire_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Serialize)]
struct Prevenus {
    prevenus: usize,
}

async fn informer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Prevenus>> {
    json(
        st.ent
            .prev_informer_familles_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|prevenus| Prevenus { prevenus }),
    )
}

async fn opposition_papier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<OppositionBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_opposition_papier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
            )
            .await,
    )
}

async fn retirer_opposition(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_retirer_opposition_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ouvrir_entretien(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<NouvelEntretienBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_ouvrir_entretien_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e)
            .await,
    )
}

async fn entretien_fait(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EntretienFaitBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_entretien_fait_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e)
            .await,
    )
}

async fn famille(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CampagneFamilleDto>>> {
    json(
        st.ent
            .prev_famille_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn famille_opposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<OppositionBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_famille_opposition_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
                true,
            )
            .await,
    )
}

async fn famille_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<OppositionBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_famille_opposition_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
                false,
            )
            .await,
    )
}

async fn faits(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<FaitGraveDto>>> {
    json(
        st.ent
            .prev_faits_graves_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn noter_fait(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<NouveauFaitGraveBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_noter_fait_grave_for_actor(s.etablissement_id, s.user_id, &s.role, &e)
            .await,
    )
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<TransmissionFaitBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .prev_transmettre_fait_grave_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e)
            .await,
    )
}

async fn sources(
    State(st): State<AppState>,
    s: EntSession,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let v = st
        .ent
        .prev_faits_sources(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(crate::routes::map_db)?;
    Ok(Json(serde_json::json!(v
        .iter()
        .map(|x| serde_json::json!({"source_type": x.source_type, "source_id": x.source_id, "date_faits": x.date_faits, "libelle": x.libelle}))
        .collect::<Vec<_>>())))
}

#[derive(serde::Deserialize)]
struct SourceBody {
    source_type: String,
    source_id: Uuid,
    categorie: String,
    resume: String,
}

async fn noter_depuis_source(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SourceBody>,
) -> Result<axum::http::StatusCode, (axum::http::StatusCode, String)> {
    st.ent
        .prev_noter_fait_depuis_source(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.source_type,
            b.source_id,
            &b.categorie,
            &b.resume,
        )
        .await
        .map_err(crate::routes::map_db)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

async fn types_incident(
    State(st): State<AppState>,
    s: EntSession,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let v = st
        .ent
        .prev_types_incident(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(crate::routes::map_db)?;
    Ok(Json(serde_json::json!(v
        .iter()
        .map(|x| serde_json::json!({"id": x.id, "libelle": x.libelle, "a_verifier": x.a_verifier}))
        .collect::<Vec<_>>())))
}

#[derive(serde::Deserialize)]
struct ReglerTypeBody {
    a_verifier: bool,
}

async fn regler_type(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglerTypeBody>,
) -> Result<axum::http::StatusCode, (axum::http::StatusCode, String)> {
    st.ent
        .prev_type_incident_regler(s.etablissement_id, s.user_id, &s.role, id, b.a_verifier)
        .await
        .map_err(crate::routes::map_db)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
