//! Routes des caisses (socle 25, lot P1a). Préfixe `/paiements`. L'autorité est `ent-db` (`paiements_caisse.rs`) :
//! droits `facturation.gerer` (écriture) et `facturation.lire` (lecture), cloisonnement par établissement, journal.
//! Types : `ent_types::paiements_caisse`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_caisse::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/caisses", get(lister).post(creer))
        .route(
            "/paiements/caisses/recharges-a-entrer",
            get(recharges_a_entrer),
        )
        .route("/paiements/caisses/{id}/archivage", post(archiver))
        .route("/paiements/caisses/{id}/ouverture", post(ouvrir))
        .route("/paiements/caisses/{id}/mouvements", post(mouvement))
        .route("/paiements/sessions/{id}", get(session))
        .route("/paiements/sessions/{id}/journal", get(journal))
        .route("/paiements/sessions/{id}/cloture", post(cloturer))
        .route(
            "/paiements/mouvements/{id}/contre-passation",
            post(contre_passer),
        )
        .route("/paiements/remises", get(remises).post(creer_remise))
        .route("/paiements/remises/{id}", get(remise))
        .route(
            "/paiements/enveloppes",
            get(enveloppes).post(recevoir_enveloppe),
        )
        .route(
            "/paiements/enveloppes/{id}/reception",
            post(receptionner_enveloppe),
        )
        .route(
            "/paiements/enveloppes/{id}/reglement",
            post(rattacher_enveloppe),
        )
        .route(
            "/paiements/enveloppes/{id}/annulation",
            post(annuler_enveloppe),
        )
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<CaisseDto>>> {
    s.ent
        .caisses_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerCaisseBody>,
) -> Res<(StatusCode, Json<CaisseDto>)> {
    s.ent
        .creer_caisse_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn archiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .archiver_caisse_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<SessionDto>)> {
    s.ent
        .ouvrir_caisse_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn mouvement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MouvementBody>,
) -> Res<(StatusCode, Json<MouvementDto>)> {
    s.ent
        .mouvement_caisse_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn session(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SessionDto>> {
    s.ent
        .session_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MouvementDto>>> {
    s.ent
        .journal_caisse_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cloturer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CloturerBody>,
) -> Res<Json<SessionDto>> {
    s.ent
        .cloturer_session_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn contre_passer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContrePasserBody>,
) -> Res<(StatusCode, Json<MouvementDto>)> {
    s.ent
        .contre_passer_mouvement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn enveloppes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EnveloppeDto>>> {
    s.ent
        .enveloppes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn recevoir_enveloppe(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RecevoirEnveloppeBody>,
) -> Res<(StatusCode, Json<EnveloppeDto>)> {
    s.ent
        .recevoir_enveloppe_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn receptionner_enveloppe(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReceptionnerEnveloppeBody>,
) -> Res<Json<EnveloppeDto>> {
    s.ent
        .receptionner_enveloppe_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rattacher_enveloppe(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RattacherReglementBody>,
) -> Res<Json<EnveloppeDto>> {
    s.ent
        .rattacher_enveloppe_reglement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_enveloppe(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContrePasserBody>,
) -> Res<Json<EnveloppeDto>> {
    s.ent
        .annuler_enveloppe_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remises(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RemiseDto>>> {
    s.ent
        .remises_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remise(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RemiseDto>> {
    s.ent
        .remise_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_remise(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerRemiseBody>,
) -> Res<(StatusCode, Json<RemiseDto>)> {
    s.ent
        .creer_remise_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn recharges_a_entrer(
    State(s): State<AppState>,
    se: EntSession,
) -> Result<Json<Vec<RechargeAEntrerDto>>, (StatusCode, String)> {
    s.ent
        .recharges_a_entrer_en_caisse_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}
