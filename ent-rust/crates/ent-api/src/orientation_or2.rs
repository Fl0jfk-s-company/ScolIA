//! Routes du lot OR2 du socle 37 (orientation) : plan par niveau, activités, public, encadrants, inscriptions, pointage
//! (ORI-101, 104, 120 à 129).
//!
//! L'autorité est `ent-db` (`orientation_or2.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_or2::{
    ActiviteVue, CibleActivite, EleveSansActivite, MajPlanNiveau, ModifActivite, NouvelleActivite,
    ParticipantVue, PlanNiveauVue, Pointage,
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
        .route("/orientation/plan", get(plan).post(plan_maj))
        .route("/orientation/plan/copie", post(plan_copier))
        .route(
            "/orientation/niveaux/{id}/sans-activite",
            get(sans_activite),
        )
        .route("/orientation/mes-encadrements", get(mes_encadrements))
        .route(
            "/orientation/activites",
            get(activites).post(activite_creer),
        )
        .route(
            "/orientation/activites/{id}/modification",
            post(activite_modifier),
        )
        .route("/orientation/activites/{id}/equipe", get(equipe))
        .route("/orientation/activites/{id}/publication", post(publier))
        .route("/orientation/activites/{id}/annulation", post(annuler))
        .route("/orientation/activites/{id}/cloture", post(clore))
        .route("/orientation/activites/{id}/public", post(public_ajouter))
        .route(
            "/orientation/activites/{id}/public/{public}/retrait",
            post(public_retirer),
        )
        .route(
            "/orientation/activites/{id}/encadrants",
            post(encadrant_ajouter),
        )
        .route(
            "/orientation/activites/{id}/encadrants/{user}/retrait",
            post(encadrant_retirer),
        )
        .route(
            "/orientation/activites/{id}/participants",
            get(participants),
        )
        .route("/orientation/activites/{id}/inscriptions", post(inscrire))
        .route(
            "/orientation/activites/{id}/inscriptions/{eleve}/retrait",
            post(desinscrire),
        )
        .route(
            "/orientation/activites/{id}/presences/{eleve}",
            post(pointer),
        )
        .route("/orientation/eleves/{id}/activites", get(activites_eleve))
        .route(
            "/orientation/eleves/{id}/activites/{activite}/inscription",
            post(m_inscrire),
        )
        .route(
            "/orientation/eleves/{id}/activites/{activite}/retrait",
            post(me_desinscrire),
        )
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

#[derive(Debug, Deserialize)]
struct Copie {
    de: Uuid,
    vers: Uuid,
}

#[derive(Debug, Deserialize)]
struct Utilisateur {
    user_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Eleve {
    eleve_id: Uuid,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Nombre {
    nombre: i64,
}

#[derive(Debug, Serialize)]
struct Inscription {
    inscription: String,
}

async fn plan(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<PlanNiveauVue>>> {
    json(
        st.ent
            .orientation_plan_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn plan_maj(
    State(st): State<AppState>,
    s: EntSession,
    Json(m): Json<MajPlanNiveau>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_plan_maj_for_actor(s.etablissement_id, s.user_id, &s.role, m)
            .await,
    )
}

async fn plan_copier(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Copie>,
) -> Res<Json<Nombre>> {
    json(
        st.ent
            .orientation_plan_copier_for_actor(s.etablissement_id, s.user_id, &s.role, c.de, c.vers)
            .await
            .map(|nombre| Nombre { nombre }),
    )
}

async fn sans_activite(
    State(st): State<AppState>,
    s: EntSession,
    Path(niveau): Path<Uuid>,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<EleveSansActivite>>> {
    json(
        st.ent
            .orientation_sans_activite_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                niveau,
                q.annee_id,
            )
            .await,
    )
}

async fn activites(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<ActiviteVue>>> {
    json(
        st.ent
            .orientation_activites_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn mes_encadrements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ActiviteVue>>> {
    json(
        st.ent
            .orientation_mes_encadrements_for_actor(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn activite_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleActivite>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_activite_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn equipe(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::orientation_or2::EquipeActivite>> {
    json(
        st.ent
            .orientation_equipe_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn activite_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifActivite>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_activite_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m)
            .await,
    )
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    json(
        st.ent
            .orientation_activite_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|nombre| Nombre { nombre }),
    )
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_activite_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    json(
        st.ent
            .orientation_activite_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|nombre| Nombre { nombre }),
    )
}

async fn public_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<CibleActivite>,
) -> Res<Json<Nombre>> {
    json(
        st.ent
            .orientation_public_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await
            .map(|nombre| Nombre { nombre }),
    )
}

async fn public_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, public)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_public_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                public,
            )
            .await,
    )
}

async fn encadrant_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(u): Json<Utilisateur>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_encadrant_ajouter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                u.user_id,
            )
            .await,
    )
}

async fn encadrant_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_encadrant_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                user,
            )
            .await,
    )
}

async fn participants(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ParticipantVue>>> {
    json(
        st.ent
            .orientation_participants_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn activites_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::orientation_or2::MonActivite>>> {
    json(
        st.ent
            .orientation_activites_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn m_inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, activite)): Path<(Uuid, Uuid)>,
) -> Res<Json<Inscription>> {
    json(
        st.ent
            .orientation_m_inscrire_for_actor(s.etablissement_id, s.user_id, &s.role, activite, id)
            .await
            .map(|inscription| Inscription { inscription }),
    )
}

async fn me_desinscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, activite)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_me_desinscrire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                activite,
                id,
            )
            .await,
    )
}

async fn inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<Eleve>,
) -> Res<Json<Inscription>> {
    json(
        st.ent
            .orientation_inscrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, e.eleve_id)
            .await
            .map(|inscription| Inscription { inscription }),
    )
}

async fn desinscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_desinscrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve)
            .await,
    )
}

async fn pointer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
    Json(p): Json<Pointage>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_pointer_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve, p)
            .await,
    )
}
