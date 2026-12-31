//! Routes du socle 37 (orientation) pour les personnes sans compte (ORI-130 à 132, ORI-332, ORI-333) : annuaire et
//! invitations des intervenants, envoi du questionnaire de devenir, et les trois routes **publiques** d'un lien nominatif.
//!
//! L'autorité est `ent-db` (`orientation_externes.rs`). Les routes publiques sont dans la liste `PUBLIQUES` de la matrice
//! de séparation et limitées par `anti_abus`. Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_externes::{
    EnvoiQuestionnaire, IntervenantVue, InvitationVue, JetonOri, LienOriPublic, NouvelIntervenant,
    ReponseDevenirLien, ReponseIntervenantLien,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::{mode_tenant, ModeTenant, TenantHote};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/orientation/intervenants",
            get(intervenants).post(intervenant_ajouter),
        )
        .route(
            "/orientation/intervenants/{id}/archivage",
            post(intervenant_archiver),
        )
        .route(
            "/orientation/activites/{id}/intervenants",
            get(invitations).post(inviter),
        )
        .route(
            "/orientation/invitations-intervenants/{id}/retrait",
            post(desinviter),
        )
        .route("/orientation/devenir/questionnaire", post(questionnaire))
        .route(
            "/orientation/lien-externe/{id}/consulter",
            post(lien_consulter),
        )
        .route(
            "/orientation/lien-externe/{id}/intervenant",
            post(lien_intervenant),
        )
        .route("/orientation/lien-externe/{id}/devenir", post(lien_devenir))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Parti {
    envoye: bool,
}

#[derive(Debug, Deserialize)]
struct Archivage {
    archiver: bool,
}

#[derive(Debug, Deserialize)]
struct Invite {
    intervenant_id: Uuid,
}

async fn intervenants(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<IntervenantVue>>> {
    json(
        st.ent
            .orientation_intervenants_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn intervenant_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelIntervenant>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_intervenant_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn intervenant_archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Archivage>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_intervenant_archiver_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                a.archiver,
            )
            .await,
    )
}

async fn invitations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<InvitationVue>>> {
    json(
        st.ent
            .orientation_invitations_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn inviter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Invite>,
) -> Res<Json<Parti>> {
    json(
        st.ent
            .orientation_intervenant_inviter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                i.intervenant_id,
            )
            .await
            .map(|envoye| Parti { envoye }),
    )
}

async fn desinviter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_intervenant_desinviter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn questionnaire(State(st): State<AppState>, s: EntSession) -> Res<Json<EnvoiQuestionnaire>> {
    json(
        st.ent
            .orientation_devenir_questionnaire_envoyer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
            )
            .await,
    )
}

/// Établissement du lien : celui de l'adresse ; à défaut (mode souple), celui du lien.
async fn etab_lien(st: &AppState, tenant: &TenantHote, id: Uuid) -> Res<Uuid> {
    let invalide = || {
        (
            StatusCode::BAD_REQUEST,
            "lien invalide ou expiré".to_string(),
        )
    };
    if let Some(e) = tenant.etablissement_id {
        return Ok(e);
    }
    if mode_tenant() == ModeTenant::Strict {
        return Err(invalide());
    }
    st.ent
        .etablissement_du_lien_ori(id)
        .await
        .map_err(map_db)?
        .ok_or_else(invalide)
}

async fn lien_consulter(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(j): Json<JetonOri>,
) -> Res<Json<LienOriPublic>> {
    let e = etab_lien(&st, &tenant, id).await?;
    json(
        st.ent
            .orientation_lien_externe_consulter(e, id, &j.jeton)
            .await,
    )
}

async fn lien_intervenant(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseIntervenantLien>,
) -> Res<StatusCode> {
    let e = etab_lien(&st, &tenant, id).await?;
    vide(st.ent.orientation_lien_intervenant_repondre(e, id, r).await)
}

async fn lien_devenir(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseDevenirLien>,
) -> Res<StatusCode> {
    let e = etab_lien(&st, &tenant, id).await?;
    vide(st.ent.orientation_lien_devenir_repondre(e, id, r).await)
}
