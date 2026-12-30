//! Routes `/materiel/securite/*` du socle 44, lot RM7 : registre de sécurité, vérifications, commission, prescriptions,
//! dangers graves et imminents. Aucune règle ici : droits et cloisonnement sont dans `ent-db` (`materiel_securite.rs`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_securite::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/securite/tableau", get(tableau))
        .route("/materiel/securite/reglage", post(regler))
        .route(
            "/materiel/securite/controles",
            get(controles).post(controle_creer),
        )
        .route("/materiel/securite/controles/{id}", post(controle_modifier))
        .route(
            "/materiel/securite/controles/{id}/verifications",
            post(verifier),
        )
        .route("/materiel/securite/verifications", get(verifications))
        .route(
            "/materiel/securite/commissions",
            get(commissions).post(commission_creer),
        )
        .route(
            "/materiel/securite/prescriptions",
            get(prescriptions).post(prescription_creer),
        )
        .route("/materiel/securite/prescriptions/{id}/levee", post(lever))
        .route("/materiel/securite/registre", get(registre))
        .route("/materiel/securite/registre/entrees", post(entree_creer))
        .route(
            "/materiel/securite/registre/entrees/{id}/annuler",
            post(entree_annuler),
        )
        .route("/materiel/securite/responsables", get(responsables))
        .route("/materiel/securite/dgi", get(dgi).post(dgi_signaler))
        .route("/materiel/securite/dgi/{id}/suivi", post(dgi_suivre))
}

async fn tableau(State(s): State<AppState>, session: EntSession) -> Res<Json<SecuTableauDto>> {
    Ok(Json(
        s.ent
            .securite_tableau(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn regler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SecuReglageDto>,
) -> Res<Json<SecuReglageDto>> {
    Ok(Json(
        s.ent
            .securite_regler(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn controles(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SecuControleDto>>> {
    Ok(Json(
        s.ent
            .securite_controles(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn controle_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SecuControleSaisieDto>,
) -> Res<(StatusCode, Json<SecuControleDto>)> {
    let v = s
        .ent
        .securite_controle_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn controle_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SecuControleModifDto>,
) -> Res<Json<SecuControleDto>> {
    Ok(Json(
        s.ent
            .securite_controle_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn verifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SecuVerificationSaisieDto>,
) -> Res<(StatusCode, Json<SecuVerificationDto>)> {
    let v = s
        .ent
        .securite_verifier(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn verifications(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SecuVerificationDto>>> {
    Ok(Json(
        s.ent
            .securite_verifications(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn commissions(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SecuCommissionDto>>> {
    Ok(Json(
        s.ent
            .securite_commissions(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn commission_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SecuCommissionSaisieDto>,
) -> Res<(StatusCode, Json<SecuCommissionDto>)> {
    let v = s
        .ent
        .securite_commission_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn prescriptions(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SecuPrescriptionDto>>> {
    Ok(Json(
        s.ent
            .securite_prescriptions(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn prescription_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SecuPrescriptionSaisieDto>,
) -> Res<(StatusCode, Json<SecuPrescriptionDto>)> {
    let v = s
        .ent
        .securite_prescription_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn lever(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SecuLeveeDto>,
) -> Res<Json<SecuPrescriptionDto>> {
    Ok(Json(
        s.ent
            .securite_prescription_lever(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn registre(State(s): State<AppState>, session: EntSession) -> Res<Json<SecuRegistreDto>> {
    Ok(Json(
        s.ent
            .securite_registre(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn entree_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SecuEntreeSaisieDto>,
) -> Res<(StatusCode, Json<SecuEntreeDto>)> {
    let v = s
        .ent
        .securite_entree_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn entree_annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SecuAnnulationDto>,
) -> Res<StatusCode> {
    s.ent
        .securite_entree_annuler(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn responsables(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SecuPersonneDto>>> {
    Ok(Json(
        s.ent
            .securite_responsables(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn dgi(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<SecuDgiDto>>> {
    Ok(Json(
        s.ent
            .securite_dgi(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn dgi_signaler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SecuDgiSaisieDto>,
) -> Res<(StatusCode, Json<SecuDgiDto>)> {
    let v = s
        .ent
        .securite_dgi_signaler(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn dgi_suivre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SecuDgiSuiviDto>,
) -> Res<StatusCode> {
    s.ent
        .securite_dgi_suivre(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
