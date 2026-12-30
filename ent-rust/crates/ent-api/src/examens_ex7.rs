//! Routes du lot EX7 du socle 38 (examens) : sujets confidentiels, journal d'accès, lot d'impression (EXA-170 à 179).
//!
//! L'autorité est `ent-db` (`examens_ex7.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Les routes rendent la référence du fichier, jamais son contenu (R-EX14).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex7::{
    AccesVue, Compromission, LigneLot, NouveauSujet, OuvertureSujet, SujetPublie, SujetVue,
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
        .route("/examens/epreuves/{id}/sujets", get(liste).post(deposer))
        .route("/examens/epreuves/{id}/sujets/gel", post(geler))
        .route("/examens/epreuves/{id}/sujets/journal", get(journal))
        .route("/examens/epreuves/{id}/sujets/lot-impression", get(lot))
        .route(
            "/examens/epreuves/{id}/sujets/auteurs/{user}",
            post(auteur_ajouter).delete(auteur_retirer),
        )
        .route("/examens/sujets/{id}/validation", post(valider))
        .route("/examens/sujets/{id}/compromis", post(compromettre))
        .route("/examens/sujets/{id}/ouverture", post(ouvrir))
        .route("/examens/sujets/{id}/impression", post(imprimer))
        .route(
            "/examens/sujets/{id}/publication",
            post(publier).delete(depublier),
        )
        .route("/examens/mes-sujets-publies", get(mes_sujets_publies))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Nombre {
    geles: i64,
}

#[derive(Debug, Deserialize)]
struct Ouverture {
    #[serde(default)]
    telechargement: bool,
}

#[derive(Debug, Deserialize)]
struct Impression {
    salle_epreuve_id: Option<Uuid>,
    exemplaires: i16,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SujetVue>>> {
    json(
        st.ent
            .examens_sujets_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauSujet>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_sujet_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn geler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    st.ent
        .examens_sujets_geler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|geles| Json(Nombre { geles }))
        .map_err(map_db)
}

async fn journal(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AccesVue>>> {
    json(
        st.ent
            .examens_sujets_journal_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneLot>>> {
    json(
        st.ent
            .examens_impression_lot_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn auteur_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .examens_sujet_auteur_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, user)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn auteur_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .examens_sujet_auteur_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, user)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_sujet_valider_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn compromettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Compromission>> {
    json(
        st.ent
            .examens_sujet_compromettre_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_sujet_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, true)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn depublier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_sujet_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, false)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_sujets_publies(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SujetPublie>>> {
    json(
        st.ent
            .examens_mes_sujets_publies_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Ouverture>,
) -> Res<Json<OuvertureSujet>> {
    json(
        st.ent
            .examens_sujet_ouvrir_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                q.telechargement,
            )
            .await,
    )
}

async fn imprimer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Impression>,
) -> Res<StatusCode> {
    st.ent
        .examens_impression_tracer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            i.salle_epreuve_id,
            i.exemplaires,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
