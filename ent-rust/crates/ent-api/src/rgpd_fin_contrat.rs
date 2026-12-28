//! Socle 27, G10 : routes **Fin de contrat** (export vérifié, archives remises, double approbation) et vue
//! **Plusieurs établissements**. Les droits sont contrôlés par le service. La suppression elle-même n'a aucune route :
//! elle se lance par l'outil d'exploitation (`ent-api supprimer-etablissement`).

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::conservation::{
    AnnoncerFinContratReq, ArchivesRemisesReq, ConfirmationReq, ConformiteEtablissementDto,
    ConservationMotifReq, ExportVerifieReq, FinContratPageDto,
};

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/rgpd/fin-contrat", get(page).post(annoncer))
        .route("/rgpd/fin-contrat/export", post(export))
        .route("/rgpd/fin-contrat/archives", post(archives))
        .route("/rgpd/fin-contrat/approbation", post(approuver))
        .route("/rgpd/fin-contrat/annulation", post(annuler))
        .route("/rgpd/mes-etablissements", get(mes_etablissements))
}

async fn lire(s: &AppState, se: &EntSession) -> Res<Json<FinContratPageDto>> {
    Ok(Json(
        s.ent
            .conservation_fin_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn page(State(s): State<AppState>, se: EntSession) -> Res<Json<FinContratPageDto>> {
    lire(&s, &se).await
}

async fn annoncer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AnnoncerFinContratReq>,
) -> Res<Json<FinContratPageDto>> {
    s.ent
        .conservation_annoncer_fin_contrat(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.contrat_termine_le,
            b.suppression_prevue_le,
        )
        .await
        .map_err(map_db)?;
    lire(&s, &se).await
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ExportVerifieReq>,
) -> Res<Json<FinContratPageDto>> {
    s.ent
        .conservation_verifier_export_final(se.etablissement_id, se.user_id, &se.role, &b.reference)
        .await
        .map_err(map_db)?;
    lire(&s, &se).await
}

async fn archives(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ArchivesRemisesReq>,
) -> Res<Json<FinContratPageDto>> {
    s.ent
        .conservation_constater_remise_archives(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.remises_a,
            b.le,
        )
        .await
        .map_err(map_db)?;
    lire(&s, &se).await
}

/// Geste irréversible : mot de passe actuel ou preuve de passkey, sinon refus.
async fn approuver(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ConfirmationReq>,
) -> Res<Json<FinContratPageDto>> {
    s.ent
        .verifier_mot_de_passe_actuel(se.etablissement_id, se.user_id, &b.confirmation)
        .await
        .map_err(map_db)?;
    s.ent
        .conservation_approuver_suppression(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    lire(&s, &se).await
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ConservationMotifReq>,
) -> Res<Json<FinContratPageDto>> {
    s.ent
        .conservation_annuler_fin_contrat(se.etablissement_id, se.user_id, &se.role, &b.motif)
        .await
        .map_err(map_db)?;
    lire(&s, &se).await
}

async fn mes_etablissements(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<ConformiteEtablissementDto>>> {
    Ok(Json(
        s.ent
            .conformite_mes_etablissements(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}
