//! Routes du porte-monnaie de cantine (socle 25, lot P9). Préfixe `/paiements`. L'autorité est `ent-db`
//! (`paiements_porte_monnaie.rs`) : droits `paiements.lire|encaisser|annuler|parametrer`, cloisonnement par établissement,
//! journal. `/paiements/mon-porte-monnaie` : un élève ne voit que son solde, la famille celui de ses enfants (R-P24, CF-72).
//! Types : `ent_types::paiements_porte_monnaie`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_porte_monnaie::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/porte-monnaies", get(lister).post(ouvrir))
        .route("/paiements/porte-monnaies/eleves", get(eleves_sans))
        .route(
            "/paiements/porte-monnaies/tarifs",
            get(tarifs).put(poser_tarif),
        )
        .route("/paiements/porte-monnaies/{id}/recharge", post(recharger))
        .route("/paiements/porte-monnaies/{id}/mouvements", get(mouvements))
        .route(
            "/paiements/porte-monnaies/{id}/mouvements/{mvt}/annulation",
            post(annuler),
        )
        .route("/paiements/mon-porte-monnaie", get(mon_porte_monnaie))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Option<Uuid>,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<PorteMonnaieDto>>> {
    s.ent
        .porte_monnaies_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<OuvrirPorteMonnaieBody>,
) -> Res<(StatusCode, Json<PorteMonnaieDto>)> {
    s.ent
        .porte_monnaie_ouvrir_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn recharger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RechargeBody>,
) -> Res<(StatusCode, Json<MouvementDto>)> {
    s.ent
        .porte_monnaie_recharger_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn mouvements(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MouvementDto>>> {
    s.ent
        .porte_monnaie_mouvements_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, mvt)): Path<(Uuid, Uuid)>,
    Json(b): Json<AnnulerMouvementBody>,
) -> Res<Json<MouvementDto>> {
    s.ent
        .porte_monnaie_annuler_mouvement_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            mvt,
            &b.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tarifs(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<TarifDto>>> {
    s.ent
        .porte_monnaie_tarifs_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_tarif(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<TarifBody>,
) -> Res<Json<TarifDto>> {
    s.ent
        .porte_monnaie_tarif_poser_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_porte_monnaie(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<MonPorteMonnaieDto>>> {
    s.ent
        .mon_porte_monnaie(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FoyerQuery {
    foyer_id: Uuid,
}

async fn eleves_sans(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FoyerQuery>,
) -> Res<Json<Vec<EleveSansPorteMonnaieDto>>> {
    s.ent
        .porte_monnaie_eleves_sans_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}
