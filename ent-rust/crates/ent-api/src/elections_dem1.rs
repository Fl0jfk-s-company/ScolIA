//! Routes du lot DEM1 du socle 46 : élection des délégués de classe (scrutin, candidatures, double saisie, calcul, tirage,
//! second tour, proclamation).
//!
//! L'autorité est `ent-db` (`elections_dem1.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::elections_dem1::{
    CandidatVue, DelegueVue, OuvrirScrutin, SaisieResultats, ScrutinDetail, ScrutinLigne,
    ScrutinVue,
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
        .route("/scrutins", get(liste).post(ouvrir))
        .route("/scrutins/campagne", post(ouvrir_campagne))
        .route("/scrutins/{id}", get(detail))
        .route("/scrutins/{id}/candidats", post(deposer))
        .route("/scrutins/{id}/candidats/{candidat}/retrait", post(retirer))
        .route("/scrutins/{id}/cloture", post(clore))
        .route("/scrutins/{id}/saisies/{no}", post(saisir))
        .route("/scrutins/{id}/calcul", post(calculer))
        .route("/scrutins/{id}/tirage", post(tirer))
        .route("/scrutins/{id}/second-tour", post(second_tour))
        .route("/scrutins/{id}/proclamation", post(proclamer))
        .route("/scrutins/{id}/pv", get(pv_scrutin))
        .route("/classes/{id}/delegues", get(delegues))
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

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreInstance {
    instance: Uuid,
}

#[derive(Debug, Deserialize)]
struct Eleve {
    eleve_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Graine {
    graine: String,
}

#[derive(Debug, Deserialize)]
struct Date {
    date_scrutin: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct FiltreDate {
    date: Option<NaiveDate>,
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<OuvrirScrutin>,
) -> Res<(StatusCode, Json<ScrutinVue>)> {
    cree(
        st.ent
            .scrutin_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreInstance>,
) -> Res<Json<Vec<ScrutinLigne>>> {
    json(
        st.ent
            .scrutins_liste_for_actor(s.etablissement_id, s.user_id, &s.role, f.instance)
            .await,
    )
}

async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ScrutinDetail>> {
    json(
        st.ent
            .scrutin_detail_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<Eleve>,
) -> Res<(StatusCode, Json<CandidatVue>)> {
    cree(
        st.ent
            .scrutin_candidat_deposer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
            )
            .await,
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, candidat)): Path<(Uuid, Uuid)>,
) -> Res<Json<CandidatVue>> {
    json(
        st.ent
            .scrutin_candidat_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                candidat,
            )
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ScrutinVue>> {
    json(
        st.ent
            .scrutin_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, no)): Path<(Uuid, i16)>,
    Json(c): Json<SaisieResultats>,
) -> Res<Json<ScrutinVue>> {
    json(
        st.ent
            .scrutin_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, id, no, c)
            .await,
    )
}

async fn calculer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ScrutinVue>> {
    json(
        st.ent
            .scrutin_calculer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn tirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<Graine>,
) -> Res<Json<ScrutinVue>> {
    json(
        st.ent
            .scrutin_tirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, &g.graine)
            .await,
    )
}

async fn second_tour(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Date>,
) -> Res<(StatusCode, Json<ScrutinVue>)> {
    cree(
        st.ent
            .scrutin_second_tour_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d.date_scrutin,
            )
            .await,
    )
}

async fn proclamer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ScrutinVue>> {
    json(
        st.ent
            .scrutin_proclamer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Debug, Serialize)]
struct PvScrutin {
    texte: String,
}

async fn pv_scrutin(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PvScrutin>> {
    json(
        st.ent
            .scrutin_pv_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|texte| PvScrutin { texte }),
    )
}

async fn delegues(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Vec<DelegueVue>>> {
    // Lecture des délégués : même droit que la composition des instances (contrôlé par `ent-db` via le détail).
    json(
        st.ent
            .delegues_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                f.date.unwrap_or_else(domain_eleve::horloge::jour_paris),
            )
            .await,
    )
}

#[derive(Debug, Serialize)]
struct Ouverts {
    ouverts: u64,
}

async fn ouvrir_campagne(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<ent_db::elections_dem1::OuvrirCampagne>,
) -> Res<Json<Ouverts>> {
    json(
        st.ent
            .scrutins_campagne_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await
            .map(|ouverts| Ouverts { ouverts }),
    )
}
