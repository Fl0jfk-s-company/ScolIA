//! Routes du lot S2b du socle 34 (santé) : écran « famille et remise », appel à la famille, « merci de rappeler
//! l'infirmerie », information neutre de la famille, présentation refusée, remise contrôlée (`34_SANTE.md` §10.3,
//! §14.3 ; SAN-140 à 147).
//!
//! L'autorité est `ent-db` (`sante_s2b.rs` : action `sante.registre.saisir`, cercle de soins, règle unique de remise
//! du socle 4). **Aucun contrôle de rôle codé en dur ici.** Chemins de santé : fermés en N-0 (R-S35).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s2::MouvementVue;
use ent_db::sante_s2b::{
    AccordMajeur, AppelFamille, FamilleVue, Presentation, PresentationRefusee, Remise,
};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/mouvements/{id}/famille", get(famille))
        .route("/sante/mouvements/{id}/famille/appels", post(appeler))
        .route("/sante/mouvements/{id}/famille/rappel", post(rappel))
        .route("/sante/mouvements/{id}/famille/information", post(informer))
        .route("/sante/mouvements/{id}/remise", post(remettre))
        .route("/sante/mouvements/{id}/remise/refus", post(refuser))
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FamilleVue>> {
    json(
        st.ent
            .sante_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn appeler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AppelFamille>,
) -> Res<Json<FamilleVue>> {
    json(
        st.ent
            .sante_appeler_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
            .await,
    )
}

async fn rappel(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AccordMajeur>,
) -> Res<Json<FamilleVue>> {
    json(
        st.ent
            .sante_rappel_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
            .await,
    )
}

#[derive(Serialize)]
struct Information {
    nouvelle: bool,
}

async fn informer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AccordMajeur>,
) -> Res<Json<Information>> {
    st.ent
        .sante_informer_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
        .await
        .map(|nouvelle| Json(Information { nouvelle }))
        .map_err(map_db)
}

async fn remettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Remise>,
) -> Res<Json<MouvementVue>> {
    json(
        st.ent
            .sante_remettre_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}

async fn refuser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<Presentation>,
) -> Res<(StatusCode, Json<PresentationRefusee>)> {
    st.ent
        .sante_presentation_refusee_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}
