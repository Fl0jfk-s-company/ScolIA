//! Routes du lot EX16 du socle 38 (examens) : centre d'examen, tableau de bord, traçabilité (EXA-400 à 406, 430, 431, 482 à 485).
//!
//! L'autorité est `ent-db` (`examens_ex16.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Aucun lien public : toutes les routes exigent une session.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex16::{
    CandidatExterneVue, LectureAmenagement, LigneRegistre, NouveauCandidatExterne,
    NouveauSurveillantCentre, OuvertureEnveloppes, PurgeVue, ReceptionSujets, RemiseCopies,
    RubriqueDonnees, SuiviCentre, SurveillantCentreVue, TableauBord,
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
        .route(
            "/examens/centre/sessions/{id}/candidats",
            get(candidats).post(candidats_recevoir),
        )
        .route(
            "/examens/centre/sessions/{id}/surveillants",
            get(surveillants).post(surveillants_recevoir),
        )
        .route("/examens/centre/sessions/{id}/suivi", get(suivi))
        .route("/examens/centre/sessions/{id}/purge", post(purger))
        .route("/examens/centre/epreuves/{id}/reception", post(reception))
        .route("/examens/centre/epreuves/{id}/ouverture", post(ouverture))
        .route("/examens/centre/epreuves/{id}/bordereau", post(bordereau))
        .route("/examens/purges", get(purges))
        .route("/examens/tableau-de-bord", get(tableau_bord))
        .route("/examens/registre-traitements", get(registre))
        .route("/examens/eleves/{id}/donnees", get(donnees_eleve))
        .route("/examens/eleves/{id}/amenagements/lectures", get(lectures))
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
struct Ajoutes {
    ajoutes: usize,
}

async fn candidats(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CandidatExterneVue>>> {
    json(
        st.ent
            .examens_centre_candidats_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn candidats_recevoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(l): Json<Vec<NouveauCandidatExterne>>,
) -> Res<Json<Ajoutes>> {
    st.ent
        .examens_centre_candidats_recevoir_for_actor(s.etablissement_id, s.user_id, &s.role, id, l)
        .await
        .map(|ajoutes| Json(Ajoutes { ajoutes }))
        .map_err(map_db)
}

async fn surveillants(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SurveillantCentreVue>>> {
    json(
        st.ent
            .examens_centre_surveillants_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn surveillants_recevoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(l): Json<Vec<NouveauSurveillantCentre>>,
) -> Res<Json<Ajoutes>> {
    st.ent
        .examens_centre_surveillants_recevoir_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            l,
        )
        .await
        .map(|ajoutes| Json(Ajoutes { ajoutes }))
        .map_err(map_db)
}

async fn suivi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SuiviCentre>> {
    json(
        st.ent
            .examens_centre_suivi_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn purger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PurgeVue>> {
    json(
        st.ent
            .examens_centre_purger_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn reception(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReceptionSujets>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_centre_reception_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn ouverture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<OuvertureEnveloppes>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_centre_ouverture_for_actor(s.etablissement_id, s.user_id, &s.role, id, o)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn bordereau(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemiseCopies>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_centre_bordereau_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn purges(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PurgeVue>>> {
    json(
        st.ent
            .examens_purges_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn tableau_bord(State(st): State<AppState>, s: EntSession) -> Res<Json<TableauBord>> {
    json(
        st.ent
            .examens_tableau_bord_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn registre(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LigneRegistre>>> {
    json(
        st.ent
            .examens_registre_traitements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn donnees_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<RubriqueDonnees>>> {
    json(
        st.ent
            .examens_donnees_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await,
    )
}

async fn lectures(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<LectureAmenagement>>> {
    json(
        st.ent
            .examens_lectures_amenagement_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await,
    )
}
