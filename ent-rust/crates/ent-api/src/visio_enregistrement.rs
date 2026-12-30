//! Routes du socle 33, lot VI8 : enregistrement des cours. **Aucun service réel** : sans la feature `labo` il n'y a
//! aucun service et démarrer répond 503 ; en labo, le service SIMULÉ exige `ENT_ENV` non productif et
//! `ENT_VISIO_ENREGISTREMENT=simule`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_db::{AccordPresent, Enregistrement};
use ent_visio::enregistrement::ServiceEnregistrement;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/visio/enregistrement/autorisation", put(autoriser))
        .route(
            "/visio/enregistrement/sessions/{session}/accords",
            get(accords),
        )
        .route(
            "/visio/enregistrement/sessions/{session}/demarrer",
            post(demarrer),
        )
        .route("/visio/enregistrement/{id}", get(voir))
        .route("/visio/enregistrement/{id}/arreter", post(arreter))
        .route("/visio/enregistrement/{id}/publier", post(publier))
        .route("/visio/enregistrement/{id}/retirer", post(retirer))
}

/// Le service d'enregistrement, s'il y en a un. **Binaire de production : toujours `None`.**
#[cfg(not(feature = "labo"))]
pub(crate) fn service() -> Option<&'static (dyn ServiceEnregistrement + Sync)> {
    None
}

#[cfg(feature = "labo")]
pub(crate) fn service() -> Option<&'static (dyn ServiceEnregistrement + Sync)> {
    static SIMULE: std::sync::OnceLock<ent_db::EnregistrementSimule> = std::sync::OnceLock::new();
    let permis = ent_db::simulation_permise(
        std::env::var("ENT_ENV").ok().as_deref(),
        std::env::var("ENT_VISIO_ENREGISTREMENT").ok().as_deref(),
    );
    permis.then(|| SIMULE.get_or_init(Default::default) as &(dyn ServiceEnregistrement + Sync))
}

fn exiger_service() -> Res<&'static (dyn ServiceEnregistrement + Sync)> {
    service().ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "enregistrement non configuré".to_string(),
    ))
}

#[derive(Deserialize)]
struct Autorisation {
    permis: bool,
}

async fn autoriser(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Autorisation>,
) -> Res<StatusCode> {
    s.ent
        .visio_enregistrement_autoriser_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.permis,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accords(
    State(s): State<AppState>,
    se: EntSession,
    Path(session): Path<Uuid>,
) -> Res<Json<Vec<AccordPresent>>> {
    Ok(Json(
        s.ent
            .visio_enregistrement_accords_a(
                se.etablissement_id,
                se.user_id,
                &se.role,
                session,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct Demarrage {
    #[serde(default)]
    salle_entiere: bool,
    #[serde(default)]
    annonce_faite: bool,
}

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

async fn demarrer(
    State(s): State<AppState>,
    se: EntSession,
    Path(session): Path<Uuid>,
    Json(b): Json<Demarrage>,
) -> Res<(StatusCode, Json<Cree>)> {
    let id = s
        .ent
        .visio_enregistrement_demarrer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            session,
            b.salle_entiere,
            b.annonce_faite,
            exiger_service()?,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(Cree { id })))
}

async fn arreter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .visio_enregistrement_arreter_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            exiger_service()?,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .visio_enregistrement_publier_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Retrait {
    motif: String,
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Retrait>,
) -> Res<StatusCode> {
    s.ent
        .visio_enregistrement_retirer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.motif,
            exiger_service()?,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn voir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Enregistrement>> {
    Ok(Json(
        s.ent
            .visio_enregistrement_voir_a(se.etablissement_id, se.user_id, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests {
    /// Garde-fou de production : le service simulé n'existe que derrière la feature `labo` (ou les tests), et le
    /// `Dockerfile` de production compile sans elle et refuse un binaire qui porte sa marque.
    #[test]
    fn simulation_absente_de_la_production() {
        let lib = include_str!("../../ent-db/src/lib.rs");
        assert!(
            lib.contains("#[cfg(any(test, feature = \"labo\"))]\nmod visio_enregistrement_simule;")
        );
        let simule = include_str!("../../ent-db/src/visio_enregistrement_simule.rs");
        assert!(simule.contains("\"SERVICE_ENREGISTREMENT_SIMULE\""));
        let docker = include_str!("../../../Dockerfile");
        assert!(docker.contains("'SERVICE_ENREGISTREMENT_SIMULE'"));
        let build = docker
            .lines()
            .find(|l| l.contains("cargo build --release -p ent-api"))
            .unwrap();
        assert!(
            !build.contains("labo"),
            "la production ne se compile pas avec la feature labo"
        );
    }

    #[cfg(not(feature = "labo"))]
    #[test]
    fn sans_labo_aucun_service() {
        assert!(super::service().is_none());
    }
}
