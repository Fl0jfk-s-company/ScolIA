//! Routes du lot OR3 du socle 37 (orientation) : entretiens d'orientation et rencontres obligatoires (ORI-150 à 158).
//!
//! L'autorité est `ent-db` (`orientation_or3.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_or3::{
    CampagneRencontres, Cloture, CompteRendu, DemandeEntretien, EntretienVue, OuvertureRencontres,
    PlanEntretien, Proposition, RencontreVue, ReponseFamille,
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
        .route("/orientation/entretiens", post(entretien_demander))
        .route("/orientation/entretiens/a-traiter", get(a_traiter))
        .route(
            "/orientation/entretiens/{id}/planification",
            post(planifier),
        )
        .route("/orientation/entretiens/{id}/compte-rendu", post(tenir))
        .route(
            "/orientation/entretiens/{id}/suites/publication",
            post(publier_suites),
        )
        .route("/orientation/entretiens/{id}/annulation", post(annuler))
        .route("/orientation/eleves/{id}/entretiens", get(entretiens_eleve))
        .route("/orientation/eleves/{id}/rencontres", get(rencontres_eleve))
        .route(
            "/orientation/rencontres/campagnes",
            get(campagnes).post(ouvrir),
        )
        .route(
            "/orientation/rencontres/campagnes/{id}/completer",
            post(completer),
        )
        .route(
            "/orientation/rencontres/campagnes/{id}/tableau",
            get(tableau),
        )
        .route("/orientation/rencontres/{id}/proposition", post(proposer))
        .route("/orientation/rencontres/{id}/reponse", post(repondre))
        .route("/orientation/rencontres/{id}/cloture", post(clore))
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

#[derive(Debug, Deserialize)]
struct Annee {
    annee_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Nombre {
    nombre: i64,
}

async fn entretien_demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DemandeEntretien>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_entretien_demander_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn a_traiter(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EntretienVue>>> {
    json(
        st.ent
            .orientation_entretiens_a_traiter_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn planifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PlanEntretien>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_entretien_planifier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                p,
            )
            .await,
    )
}

async fn tenir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<CompteRendu>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_entretien_tenir_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn publier_suites(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_entretien_publier_suites_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_entretien_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn entretiens_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EntretienVue>>> {
    json(
        st.ent
            .orientation_entretiens_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn rencontres_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RencontreVue>>> {
    json(
        st.ent
            .orientation_rencontres_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn campagnes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<CampagneRencontres>>> {
    json(
        st.ent
            .orientation_rencontres_campagnes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.annee_id,
            )
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvertureRencontres>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_rencontres_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, o)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn completer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    json(
        st.ent
            .orientation_rencontres_completer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|nombre| Nombre { nombre }),
    )
}

async fn tableau(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RencontreVue>>> {
    json(
        st.ent
            .orientation_rencontres_tableau_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn proposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<Proposition>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_rencontre_proposer_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
            .await,
    )
}

async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseFamille>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_rencontre_repondre_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Cloture>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_rencontre_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}
