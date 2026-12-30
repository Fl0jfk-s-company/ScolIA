//! Routes du lot IN8a du socle 35 (inclusion) : dispositifs collectifs ULIS, UPE2A, SEGPA (INC-230, 233 à 236, 238).
//!
//! L'autorité est `ent-db` (`inclusion_in8a.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::inclusion_in8a::{
    BilanVue, CollectifVue, EcheanceUpe2a, EntreeCollectif, InclusionEleveVue, InclusionPlanifiee,
    MembreVue, MonCollectif, NouveauBilan, NouveauCollectif, NouveauPositionnement,
    NouvelleInclusion, PositionnementVue, SortieCollectif,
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
        .route("/inclusion/collectifs", get(collectifs).post(creer))
        .route(
            "/inclusion/collectifs/{id}/coordonnateur",
            put(coordonnateur),
        )
        .route("/inclusion/collectifs/{id}/fermeture", post(fermer))
        .route(
            "/inclusion/collectifs/{id}/eleves",
            get(membres).post(entrer),
        )
        .route("/inclusion/collectif-eleves/{id}/sortie", post(sortir))
        .route(
            "/inclusion/collectif-eleves/{id}/inclusions",
            post(planifier),
        )
        .route(
            "/inclusion/collectif-eleves/{id}/bilans",
            get(bilans).post(ajouter_bilan),
        )
        .route(
            "/inclusion/collectif-eleves/{id}/positionnements",
            get(positionnements).post(positionner),
        )
        .route("/inclusion/inclusions/{id}/fin", post(retirer))
        .route("/inclusion/inclusions-eleve", get(inclusions_eleve))
        .route("/inclusion/mon-collectif", get(mon_collectif))
        .route("/inclusion/upe2a/echeances", get(echeances_upe2a))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Uuid,
}

#[derive(Debug, Deserialize)]
struct Coordonnateur {
    agent_id: Option<Uuid>,
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauCollectif>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_collectif_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn collectifs(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CollectifVue>>> {
    json(
        st.ent
            .inclusion_collectifs_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn coordonnateur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Coordonnateur>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .inclusion_collectif_coordonnateur_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c.agent_id,
            )
            .await,
    )
}

async fn fermer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .inclusion_collectif_fermer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn membres(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MembreVue>>> {
    json(
        st.ent
            .inclusion_collectif_membres_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn entrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EntreeCollectif>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_collectif_entrer_for_actor(s.etablissement_id, s.user_id, &s.role, id, e)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn sortir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<SortieCollectif>>,
) -> Res<StatusCode> {
    let sortie = body.map(|Json(b)| b).unwrap_or_default();
    vide(
        st.ent
            .inclusion_collectif_sortir_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                sortie,
            )
            .await,
    )
}

async fn planifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleInclusion>,
) -> Res<(StatusCode, Json<InclusionPlanifiee>)> {
    st.ent
        .inclusion_inclusion_planifier_prevenir_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            n,
        )
        .await
        .map(|p| (StatusCode::CREATED, Json(p)))
        .map_err(map_db)
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .inclusion_inclusion_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn inclusions_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<InclusionEleveVue>>> {
    json(
        st.ent
            .inclusion_inclusions_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}

async fn ajouter_bilan(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauBilan>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_bilan_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn bilans(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<BilanVue>>> {
    json(
        st.ent
            .inclusion_bilans_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn positionner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<NouveauPositionnement>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_positionnement_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
        .await
        .map(|()| StatusCode::CREATED)
        .map_err(map_db)
}

async fn positionnements(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PositionnementVue>>> {
    json(
        st.ent
            .inclusion_positionnements_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn mon_collectif(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<MonCollectif>>> {
    json(
        st.ent
            .inclusion_mon_collectif_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreEcheance {
    jours: Option<i64>,
}

/// Élèves d'UPE2A dont la durée d'accueil arrive à échéance (INC-236) ; 60 jours par défaut.
async fn echeances_upe2a(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEcheance>,
) -> Res<Json<Vec<EcheanceUpe2a>>> {
    json(
        st.ent
            .inclusion_upe2a_echeances_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.jours.unwrap_or(60),
            )
            .await,
    )
}
