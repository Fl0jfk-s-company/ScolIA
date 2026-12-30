//! Invitations à un événement.
//!
//! **Routes publiques** (sans session) : lecture de l'invitation publiée, réponse avec un lien personnel (ou
//! libre si la liste n'est pas obligatoire) et renvoi du lien à l'adresse connue. Établissement imposé par l'adresse (D-012) ; débit borné dans `anti_abus.rs`. L'autorité est
//! `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_types::accueil_public::AccuseDto;
use ent_types::invitations::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::inscriptions::map;
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Public.
        .route("/invitation-evenement/{slug}", get(publique))
        .route("/invitation-evenement/{slug}/reponses", post(repondre))
        .route(
            "/invitation-evenement/{slug}/lien/consulter",
            post(consulter),
        )
        .route("/invitation-evenement/{slug}/lien/renvoyer", post(renvoyer))
        // Équipe.
        .route("/invitations-evenements", get(liste).post(creer))
        .route(
            "/invitations-evenements/{id}",
            get(detail).put(modifier).delete(supprimer),
        )
        .route("/invitations-evenements/{id}/statut", post(statut))
        .route("/invitations-evenements/{id}/invites", post(ajouter))
        .route("/invitations-evenements/{id}/reponses", post(saisir))
        .route("/invitations-evenements/{id}/export.csv", get(export))
        .route("/invitations-evenements/{id}/liens", post(envoyer_liens))
        .route("/invitations-evenements/invites/{id}", delete(retirer))
        .route(
            "/invitations-evenements/invites/{id}/lien",
            post(creer_lien).delete(annuler_lien),
        )
        .route(
            "/invitations-evenements/reponses/{id}",
            delete(effacer_reponse),
        )
}

#[derive(Deserialize)]
struct EtabQuery {
    #[serde(default)]
    etablissement_id: Option<Uuid>,
}

macro_rules! acteur {
    ($s:ident) => {
        ($s.etablissement_id, $s.user_id, $s.role.as_str())
    };
}

async fn publique(
    State(s): State<AppState>,
    t: TenantHote,
    Path(slug): Path<String>,
    Query(q): Query<EtabQuery>,
) -> Res<Json<InvPubliqueDto>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(s.ent.inv_publique(e, &slug).await.map_err(map)?))
}

async fn repondre(
    State(s): State<AppState>,
    t: TenantHote,
    Path(slug): Path<String>,
    Query(q): Query<EtabQuery>,
    Json(b): Json<InvRepondreBody>,
) -> Res<(StatusCode, Json<AccuseDto>)> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    s.ent.inv_repondre(e, &slug, &b).await.map_err(map)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(AccuseDto {
            message: "Merci. La confirmation vous est envoyée par courriel.".into(),
        }),
    ))
}

async fn consulter(
    State(s): State<AppState>,
    t: TenantHote,
    Path(slug): Path<String>,
    Query(q): Query<EtabQuery>,
    Json(b): Json<InvJetonBody>,
) -> Res<impl IntoResponse> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    let d = s
        .ent
        .inv_lien_consulter(e, &slug, &b.jeton)
        .await
        .map_err(map)?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(d)))
}

async fn renvoyer(
    State(s): State<AppState>,
    t: TenantHote,
    Path(slug): Path<String>,
    Query(q): Query<EtabQuery>,
    Json(b): Json<InvRenvoiBody>,
) -> Res<(StatusCode, Json<AccuseDto>)> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    s.ent
        .inv_lien_renvoyer(e, &slug, &b.email)
        .await
        .map_err(map)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(AccuseDto {
            message: "Si cette adresse est celle d'un invité, son lien vient de lui être envoyé."
                .into(),
        }),
    ))
}

async fn envoyer_liens(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    let (n, sans) = s.ent.inv_envoyer_liens(e, u, r, id).await.map_err(map)?;
    Ok(Json(AccuseDto {
        message: format!("{n} invité(s) sans réponse contacté(s), {sans} sans adresse connue."),
    }))
}

async fn creer_lien(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let (e, u, r) = acteur!(se);
    let lien = s.ent.inv_lien_creer(e, u, r, id).await.map_err(map)?;
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(InvLienCreeDto { lien }),
    ))
}

async fn annuler_lien(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.inv_lien_annuler(e, u, r, id).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<InvEvenementDto>>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(s.ent.inv_liste(e, u, r).await.map_err(map)?))
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<InvEvenementBody>,
) -> Res<(StatusCode, Json<InvCreeDto>)> {
    let (e, u, r) = acteur!(se);
    let id = s.ent.inv_creer(e, u, r, &b).await.map_err(map)?;
    Ok((StatusCode::CREATED, Json(InvCreeDto { id })))
}

async fn detail(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<InvDetailDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(s.ent.inv_detail(e, u, r, id).await.map_err(map)?))
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InvEvenementBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.inv_modifier(e, u, r, id, &b).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn supprimer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.inv_supprimer(e, u, r, id).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn statut(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InvStatutBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .inv_statut(e, u, r, id, &b.statut)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InvInvitesAjoutBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    let n = s
        .ent
        .inv_ajouter_invites(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(Json(AccuseDto {
        message: format!("{n} invité(s) ajouté(s)."),
    }))
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.inv_retirer_invite(e, u, r, id).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn saisir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InvSaisieBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.inv_saisir(e, u, r, id, &b).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn effacer_reponse(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .inv_supprimer_reponse(e, u, r, id)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let (e, u, r) = acteur!(se);
    let csv = s.ent.inv_export(e, u, r, id).await.map_err(map)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"invitation.csv\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        csv,
    ))
}
