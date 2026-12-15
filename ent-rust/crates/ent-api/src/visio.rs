//! Routes du socle 33 (visio), lot VI1c : entrer dans la salle d'un rendez-vous et admettre depuis la salle d'attente.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` vérifie les droits
//! (`visio.entrer`, `visio.animer`), lit les participants attendus dans le rendez-vous et applique la crate `ent-visio`.
//! Le serveur média (LiveKit auto-hébergé, Q-VI1) se configure par l'environnement : `ENT_LIVEKIT_URL` (adresse
//! publique pour les navigateurs), `ENT_LIVEKIT_CLE_API`, `ENT_LIVEKIT_SECRET_API`. Sans eux : 503. **Aucune route sans session.**

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use chrono::Utc;
use ent_db::EntreeVisio;
use ent_visio::livekit::{ConfigLiveKit, LiveKit};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::visio_transport::TransportUreq;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/visio/rdv/{creneau_id}/rejoindre", post(rejoindre))
        .route("/visio/rdv/{creneau_id}/admettre", post(admettre))
}

/// Configuration du serveur média lue dans l'environnement : (adresse publique, adaptateur).
fn serveur_media() -> Result<(String, LiveKit<TransportUreq>), (StatusCode, String)> {
    let indisponible = || {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "visioconférence non configurée".to_string(),
        )
    };
    let url = std::env::var("ENT_LIVEKIT_URL").map_err(|_| indisponible())?;
    let cle = std::env::var("ENT_LIVEKIT_CLE_API").map_err(|_| indisponible())?;
    let secret = std::env::var("ENT_LIVEKIT_SECRET_API").map_err(|_| indisponible())?;
    let config = ConfigLiveKit::nouvelle(&url, &cle, &secret).map_err(|_| indisponible())?;
    Ok((url, LiveKit::new(config, TransportUreq::new())))
}

/// Le rendez-vous `creneau_id` vient d'être annulé : ferme sa salle de visio s'il y en a une ouverte (R-VI3).
/// Sans serveur média configuré, personne n'a pu entrer : rien à faire. Une erreur ne remonte pas à l'annulation,
/// déjà acquise ; elle est seulement journalisée.
pub(crate) async fn fermer_salle_rdv_annule(s: &AppState, etab: Uuid, creneau_id: Uuid) {
    let Ok((_, media)) = serveur_media() else {
        return;
    };
    if let Err(e) = s
        .ent
        .visio_fermer_rdv_annule_a(etab, creneau_id, &media, Utc::now())
        .await
    {
        tracing::warn!(error = ?e, "fermeture de la salle de visio d'un rendez-vous annulé");
    }
}

#[derive(Debug, Serialize)]
struct EntreeDto {
    /// `attente` ou `admis`.
    etat: &'static str,
    /// Adresse du serveur média, seulement quand l'entrée est permise.
    url: Option<String>,
    salle: Option<String>,
    jeton: Option<String>,
    role: Option<&'static str>,
}

async fn rejoindre(
    State(s): State<AppState>,
    se: EntSession,
    Path(creneau_id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (url, media) = serveur_media()?;
    let r = s
        .ent
        .visio_rejoindre_rdv_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            creneau_id,
            &media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    let dto = match r {
        EntreeVisio::EnAttente { .. } => EntreeDto {
            etat: "attente",
            url: None,
            salle: None,
            jeton: None,
            role: None,
        },
        EntreeVisio::Admis {
            role,
            nom_media,
            jeton,
            ..
        } => EntreeDto {
            etat: "admis",
            url: Some(url),
            salle: Some(nom_media),
            jeton: Some(jeton.jeton),
            role: Some(role.code()),
        },
    };
    // Un jeton ne se garde dans aucun cache.
    let mut rep = Json(dto).into_response();
    rep.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(rep)
}

#[derive(Debug, Deserialize)]
struct Admission {
    personne_id: Uuid,
}

async fn admettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(creneau_id): Path<Uuid>,
    Json(b): Json<Admission>,
) -> Res<StatusCode> {
    s.ent
        .visio_admettre_rdv_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            creneau_id,
            b.personne_id,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
