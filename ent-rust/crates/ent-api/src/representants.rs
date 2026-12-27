//! Routes des lots DEM7 et DEM11 du socle 46 : boîte des représentants des parents (`/representants*`) et vote de
//! séance sur tablette (`/vote-seance*`, éteint par défaut). L'autorité est `ent-db` (`rep_boite.rs`,
//! `vote_seance.rs`). Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::rep_boite::{DesignationRep, EspaceRepresentants, NouveauFil, NouvellePublication};
use ent_db::seances_instances::DeliberationVue;
use ent_db::vote_seance::VoteSeanceEtat;
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/representants", get(espace))
        .route("/representants/fils", post(ecrire))
        .route("/representants/fils/{id}/reponses", post(repondre))
        .route("/representants/publications", post(publier))
        .route(
            "/representants/publications/{id}/retrait",
            post(retirer_publication),
        )
        .route(
            "/representants/designations",
            get(designations).post(designer),
        )
        .route(
            "/representants/designations/{id}/retrait",
            post(retirer_designation),
        )
        .route("/vote-seance/mes-votes", get(mes_votes))
        .route("/vote-seance/seances/{id}", get(suivi))
        .route("/vote-seance/points/{id}/ouverture", post(ouvrir))
        .route("/vote-seance/scrutins/{id}/voix", post(voter))
        .route("/vote-seance/scrutins/{id}/cloture", post(clore))
        .route("/vote-seance/scrutins/{id}/annulation", post(annuler))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn espace(State(st): State<AppState>, s: EntSession) -> Res<Json<EspaceRepresentants>> {
    json(
        st.ent
            .representants_espace(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<NouveauFil>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .representants_ecrire(s.etablissement_id, s.user_id, c)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Reponse {
    texte: String,
}

async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Reponse>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .representants_repondre(s.etablissement_id, s.user_id, id, &c.texte)
            .await,
    )
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<NouvellePublication>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .representants_publier(s.etablissement_id, s.user_id, c)
            .await,
    )
}

async fn retirer_publication(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .representants_retirer_publication(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn designations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DesignationRep>>> {
    json(
        st.ent
            .representants_classe_liste(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Designation {
    classe_id: Uuid,
    personne_id: Uuid,
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Designation>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .representant_classe_designer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                c.classe_id,
                c.personne_id,
            )
            .await,
    )
}

async fn retirer_designation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .representant_classe_retirer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn mes_votes(State(st): State<AppState>, s: EntSession) -> Res<Json<VoteSeanceEtat>> {
    json(
        st.ent
            .mes_votes_seance(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn suivi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VoteSeanceEtat>> {
    json(
        st.ent
            .vote_seance_suivi(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Ouverture {
    secret: bool,
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Ouverture>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .vote_seance_ouvrir(s.etablissement_id, s.user_id, &s.role, id, c.secret)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Voix {
    choix: String,
}

async fn voter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Voix>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .vote_seance_voter(s.etablissement_id, s.user_id, id, &c.choix)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Cloture {
    #[serde(default)]
    preponderante_pour: bool,
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Cloture>,
) -> Res<Json<Option<DeliberationVue>>> {
    json(
        st.ent
            .vote_seance_clore(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c.preponderante_pour,
            )
            .await,
    )
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    fait(
        st.ent
            .vote_seance_annuler(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
