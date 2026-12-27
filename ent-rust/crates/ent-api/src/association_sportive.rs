//! Routes de l'association sportive (socle 43, lot PS4). L'autorité est `ent-db` (`association_sportive.rs`) :
//! droits `periscolaire.*`, encadrant désigné, lien familial ou compte de l'élève.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::association_sportive::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/association-sportive/acces", get(acces))
        .route(
            "/association-sportive/saison",
            get(saison).post(fixer_cotisation),
        )
        .route("/association-sportive/reglage", post(fixer_reglage))
        .route(
            "/association-sportive/adhesions",
            get(adhesions).post(adherer),
        )
        .route(
            "/association-sportive/adhesions/{id}/autorisation",
            post(autoriser),
        )
        .route(
            "/association-sportive/adhesions/{id}/retrait",
            post(retirer_adhesion),
        )
        .route(
            "/association-sportive/equipes",
            get(equipes).post(creer_equipe),
        )
        .route(
            "/association-sportive/equipes/{id}/creneaux",
            post(ajouter_creneau),
        )
        .route(
            "/association-sportive/creneaux/{id}/retrait",
            post(retirer_creneau),
        )
        .route(
            "/association-sportive/equipes/{id}/membres",
            get(membres).post(ajouter_membre),
        )
        .route(
            "/association-sportive/membres/{id}/retrait",
            post(retirer_membre),
        )
        .route(
            "/association-sportive/equipes/{id}/rencontres",
            post(creer_rencontre),
        )
        .route("/association-sportive/rencontres", get(rencontres))
        .route(
            "/association-sportive/rencontres/{id}/annulation",
            post(annuler_rencontre),
        )
        .route(
            "/association-sportive/rencontres/{id}/convocations",
            get(convocations).post(convoquer),
        )
        .route(
            "/association-sportive/rencontres/{id}/presences",
            post(presences),
        )
        .route(
            "/association-sportive/rencontres/{id}/resultat",
            post(resultat),
        )
        .route(
            "/association-sportive/convocations/{id}/annulation",
            post(annuler_convocation),
        )
        .route("/association-sportive/mes", get(mes))
        .route("/association-sportive/mes/adhesions", post(mon_adhesion))
        .route(
            "/association-sportive/mes/adhesions/retrait",
            post(mon_retrait),
        )
        .route(
            "/association-sportive/mes/convocations/{id}/reponse",
            post(repondre),
        )
}

async fn acces(State(s): State<AppState>, se: EntSession) -> Res<Json<AccesAsDto>> {
    s.ent
        .as_acces_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn saison(State(s): State<AppState>, se: EntSession) -> Res<Json<SaisonAsDto>> {
    s.ent
        .as_saison_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fixer_reglage(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageAsBody>,
) -> Res<Json<()>> {
    s.ent
        .as_fixer_reglage_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fixer_cotisation(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CotisationAsBody>,
) -> Res<Json<SaisonAsDto>> {
    s.ent
        .as_fixer_cotisation_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn adhesions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AdhesionAsDto>>> {
    s.ent
        .as_adhesions_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn adherer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AdhererAsBody>,
) -> Res<(StatusCode, Json<AdhesionAsDto>)> {
    s.ent
        .as_adherer_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn autoriser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AutoriserAsBody>,
) -> Res<Json<AdhesionAsDto>> {
    s.ent
        .as_autoriser_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_adhesion(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AdhesionAsDto>> {
    s.ent
        .as_retirer_adhesion_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn equipes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EquipeAsDto>>> {
    s.ent
        .as_equipes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_equipe(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerEquipeAsBody>,
) -> Res<(StatusCode, Json<EquipeAsDto>)> {
    s.ent
        .as_creer_equipe_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn ajouter_creneau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CreerCreneauAsBody>,
) -> Res<Json<EquipeAsDto>> {
    s.ent
        .as_ajouter_creneau_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_creneau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EquipeAsDto>> {
    s.ent
        .as_retirer_creneau_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn membres(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MembreAsDto>>> {
    s.ent
        .as_membres_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter_membre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterMembreAsBody>,
) -> Res<(StatusCode, Json<MembreAsDto>)> {
    s.ent
        .as_ajouter_membre_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn retirer_membre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .as_retirer_membre_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn creer_rencontre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CreerRencontreAsBody>,
) -> Res<(StatusCode, Json<RencontreAsDto>)> {
    s.ent
        .as_creer_rencontre_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn rencontres(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RencontreAsDto>>> {
    s.ent
        .as_rencontres_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_rencontre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RencontreAsDto>> {
    s.ent
        .as_annuler_rencontre_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn convocations(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ConvocationAsDto>>> {
    s.ent
        .as_convocations_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn convoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConvoquerAsBody>,
) -> Res<Json<ResultatConvocationAsDto>> {
    s.ent
        .as_convoquer_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn presences(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PresencesAsBody>,
) -> Res<Json<Vec<ConvocationAsDto>>> {
    s.ent
        .as_presences_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn resultat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ResultatRencontreAsBody>,
) -> Res<Json<RencontreAsDto>> {
    s.ent
        .as_resultat_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_convocation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .as_annuler_convocation_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes(State(s): State<AppState>, se: EntSession) -> Res<Json<MesAsDto>> {
    s.ent
        .as_mes_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_adhesion(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<MonAdhesionAsBody>,
) -> Res<Json<AdhesionAsDto>> {
    s.ent
        .as_mon_adhesion_for_actor(se.etablissement_id, se.user_id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_retrait(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<MonAdhesionAsBody>,
) -> Res<Json<AdhesionAsDto>> {
    s.ent
        .as_mon_retrait_for_actor(se.etablissement_id, se.user_id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseConvocationAsBody>,
) -> Res<StatusCode> {
    s.ent
        .as_repondre_for_actor(se.etablissement_id, se.user_id, id, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
