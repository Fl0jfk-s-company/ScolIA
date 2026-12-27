//! Routes des lots DEM7 et DEM13 du socle 46 : annuaire des élus, accords aux associations de parents, associations,
//! conservation et purge des données d'élection (`/elus*`). L'autorité est `ent-db` (`espace_elu.rs`). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::espace_elu::{
    AjouterRepresentant, AnnuaireElus, AssociationGeree, ConservationElections, CreerAssociation,
    ExportAssociation, MesAccords, PurgeElection,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/elus/annuaire", get(annuaire))
        .route("/elus/mes-accords", get(mes_accords))
        .route("/elus/mes-accords/{id}", post(poser_accord))
        .route(
            "/elus/associations",
            get(associations).post(creer_association),
        )
        .route("/elus/associations/{id}/retrait", post(retirer_association))
        .route(
            "/elus/associations/{id}/representants",
            post(ajouter_representant),
        )
        .route("/elus/associations/{id}/export", post(exporter))
        .route(
            "/elus/representants/{id}/retrait",
            post(retirer_representant),
        )
        .route("/elus/conservation", get(conservation))
        .route("/elus/conservation/durees", post(regler_duree))
        .route("/elus/conservation/purge/{id}", post(purger))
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

fn fait(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn annuaire(State(st): State<AppState>, s: EntSession) -> Res<Json<AnnuaireElus>> {
    json(
        st.ent
            .annuaire_elus_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn mes_accords(State(st): State<AppState>, s: EntSession) -> Res<Json<MesAccords>> {
    json(
        st.ent
            .mes_accords_associations(s.etablissement_id, s.user_id)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Accord {
    accorde: bool,
}

async fn poser_accord(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Accord>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .accord_association_poser(s.etablissement_id, s.user_id, id, c.accorde)
            .await,
    )
}

async fn associations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AssociationGeree>>> {
    json(
        st.ent
            .associations_gestion_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn creer_association(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerAssociation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .association_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn retirer_association(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .association_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ajouter_representant(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AjouterRepresentant>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .representant_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn retirer_representant(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .representant_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn exporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ExportAssociation>> {
    json(
        st.ent
            .association_exporter_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn conservation(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ConservationElections>> {
    json(
        st.ent
            .conservation_elections_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Duree {
    categorie: String,
    duree_mois: i16,
}

async fn regler_duree(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Duree>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .conservation_duree_regler_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &c.categorie,
                c.duree_mois,
            )
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Purge {
    #[serde(default)]
    confirmation: bool,
    visa_ref: Option<String>,
}

async fn purger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Purge>,
) -> Res<Json<PurgeElection>> {
    json(
        st.ent
            .election_purger_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c.confirmation,
                c.visa_ref,
            )
            .await,
    )
}
