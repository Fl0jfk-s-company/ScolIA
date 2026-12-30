//! Routes `/voyages/*` du lot VE-A (socle 42) : engagement des familles **dans leur espace** (aucune route
//! publique). Gestion par l'organisateur (aperçu, envoi confirmé, suivi, révocation) et côté titulaire
//! (mes engagements, lecture, calendrier, signature).
//!
//! Aucune règle ici : droits, états, cloisonnement, journal et notifications sont dans `ent-db`
//! (`voyages_engagement.rs`) ; la décision est écrite par le moteur d'exigences du lot V1.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::voyages_budget_repo::DocumentVue;
use ent_db::voyages_cloture::EtatInscriptions;
use ent_db::voyages_engagement::{ApercuEngagement, EngagementFamille, LigneSuiviEngagement};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Organisateur
        .route("/voyages/{id}/engagement/apercu", get(apercu))
        .route("/voyages/{id}/engagement/envoyer", post(envoyer))
        .route("/voyages/{id}/engagement/suivi", get(suivi))
        .route("/voyages/{id}/engagement/revoquer", post(revoquer))
        // Famille (compte du titulaire)
        .route("/voyages-engagements", get(mes_engagements))
        .route("/voyages/{id}/engagement/{participant}", get(lire))
        .route(
            "/voyages/{id}/engagement/{participant}/calendrier",
            get(calendrier),
        )
        .route(
            "/voyages/{id}/engagement/{participant}/signer",
            post(signer),
        )
        .route(
            "/voyages/{id}/engagement/{participant}/opposition",
            post(opposer),
        )
        // Lot VE-A4 : clôture des inscriptions, liste officielle, messages de séjour lus
        .route("/voyages/{id}/inscriptions", get(inscriptions_etat))
        .route(
            "/voyages/{id}/inscriptions/cloture",
            post(inscriptions_cloturer),
        )
        .route(
            "/voyages/{id}/inscriptions/reouverture",
            post(inscriptions_rouvrir),
        )
        .route(
            "/voyages/{id}/inscriptions/prevenir-comptabilite",
            post(prevenir_compta),
        )
        .route(
            "/voyages/{id}/liste-officielle/pdf",
            post(liste_officielle_pdf),
        )
        .route("/voyages-messages/lus", post(messages_lus))
}

async fn apercu(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ApercuEngagement>> {
    Ok(Json(
        s.ent
            .voyage_engagement_apercu(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct EnvoiBody {
    /// L'organisateur a lu l'aperçu.
    confirme: bool,
}

async fn envoyer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnvoiBody>,
) -> Res<Json<ApercuEngagement>> {
    Ok(Json(
        s.ent
            .voyage_engagement_envoyer(&acteur(&session), id, b.confirme)
            .await
            .map_err(map_db)?,
    ))
}

async fn suivi(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneSuiviEngagement>>> {
    Ok(Json(
        s.ent
            .voyage_engagement_suivi(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct RevoqueBody {
    #[serde(default)]
    participant_id: Option<Uuid>,
}

#[derive(Serialize)]
struct Revoquees {
    revoquees: u64,
}

async fn revoquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RevoqueBody>,
) -> Res<Json<Revoquees>> {
    let n = s
        .ent
        .voyage_engagement_revoquer(&acteur(&session), id, b.participant_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Revoquees { revoquees: n }))
}

async fn mes_engagements(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<EngagementFamille>>> {
    Ok(Json(
        s.ent
            .voyages_engagements_famille(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn lire(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, participant)): Path<(Uuid, Uuid)>,
) -> Res<Json<EngagementFamille>> {
    Ok(Json(
        s.ent
            .voyage_engagement_lire(&acteur(&session), id, participant)
            .await
            .map_err(map_db)?,
    ))
}

async fn calendrier(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, participant)): Path<(Uuid, Uuid)>,
) -> Res<Response> {
    let ics = s
        .ent
        .voyage_engagement_ics(&acteur(&session), id, participant)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(ics.into_bytes(), "sortie.ics", "text/calendar")
}

#[derive(Deserialize)]
struct SigneBody {
    /// `accepte` ou `refuse`.
    decision: String,
    /// Prix affiché à la famille, exigé pour accepter une sortie dont le prix est annoncé.
    #[serde(default)]
    prix_centimes: Option<i64>,
}

#[derive(Serialize)]
struct Etat {
    etat: String,
}

async fn signer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, participant)): Path<(Uuid, Uuid)>,
    Json(b): Json<SigneBody>,
) -> Res<Json<Etat>> {
    let etat = s
        .ent
        .voyage_engagement_signer(
            &acteur(&session),
            id,
            participant,
            &b.decision,
            b.prix_centimes,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(Etat { etat }))
}

/// Un titulaire s'oppose depuis son espace, tant qu'il n'a pas signé : la direction tranche. Aucun titulaire
/// n'est informé de la position de l'autre.
async fn opposer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, participant)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .voyage_engagement_opposer(&acteur(&session), id, participant)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn inscriptions_etat(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatInscriptions>> {
    Ok(Json(
        s.ent
            .voyage_inscriptions_etat(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn inscriptions_cloturer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatInscriptions>> {
    Ok(Json(
        s.ent
            .voyage_inscriptions_cloturer(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(serde::Deserialize)]
struct PrevenirComptaBody {
    #[serde(default)]
    confirme: bool,
}

async fn prevenir_compta(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PrevenirComptaBody>,
) -> Res<Json<serde_json::Value>> {
    if !b.confirme {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            "envoi non confirmé".into(),
        ));
    }
    let n = s
        .ent
        .voyage_cloture_prevenir_compta(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "comptes": n })))
}

async fn inscriptions_rouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatInscriptions>> {
    Ok(Json(
        s.ent
            .voyage_inscriptions_rouvrir(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn liste_officielle_pdf(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<DocumentVue>)> {
    let d = s
        .ent
        .voyage_liste_officielle_pdf(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

#[derive(Serialize)]
struct MessagesLus {
    marques: u64,
}

/// « Tout marquer comme lu » : les messages de séjour de la personne connectée seulement.
async fn messages_lus(State(s): State<AppState>, session: EntSession) -> Res<Json<MessagesLus>> {
    let n = s
        .ent
        .voyages_messages_marquer_lus(&acteur(&session))
        .await
        .map_err(map_db)?;
    Ok(Json(MessagesLus { marques: n }))
}
