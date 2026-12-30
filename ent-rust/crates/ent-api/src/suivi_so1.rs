//! Routes du lot SO1 du socle 36 (suivi social, psychologique, protection de l'enfance) : niveaux d'activation, cercles,
//! cellule protection, empêchements, paramètres, adultes de confiance, journal des accès.
//!
//! L'autorité est `ent-db` (`suivi_so1.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache
//! (le journal et les cercles ne se mettent jamais en cache navigateur ni proxy).

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::NaiveDate;
use ent_db::suivi_so1::{AdulteConfiance, EntreeAcces, MembreCercle, NiveauSuivi, ParametreSuivi};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let up = ent_db::upload::PolitiqueFichiers::depuis_env();
    let corps_fichier =
        DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    Router::new()
        .route("/suivi/niveaux", get(niveaux))
        .route("/suivi/niveaux/{niveau}/attestation", post(attester))
        .route(
            "/suivi/niveaux/{niveau}/avis",
            post(deposer_avis).layer(corps_fichier),
        )
        .route("/suivi/niveaux/{niveau}/etat", post(changer))
        .route(
            "/suivi/cercles/{cercle}/membres",
            get(membres).post(ajouter),
        )
        .route("/suivi/cercles/membres/{id}", delete(retirer))
        .route("/suivi/cellule-protection/decideurs", get(decideurs))
        .route("/suivi/cellule-protection/empechements", post(empecher))
        .route(
            "/suivi/cellule-protection/empechements/{id}/levee",
            post(lever),
        )
        .route("/suivi/parametres", get(parametres).put(ecrire_parametres))
        .route("/suivi/adultes-de-confiance", get(adultes).post(designer))
        .route("/suivi/adultes-de-confiance/{id}", delete(retirer_adulte))
        .route("/suivi/journal/{cercle}", get(journal))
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
struct Attestation {
    objet_id: Uuid,
    hebergement_hds_ref: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Avis {
    nom: String,
    contenu_base64: String,
    hebergement_hds_ref: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Etat {
    actif: bool,
    motif: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NouveauMembre {
    agent_id: Uuid,
    role_cercle: String,
}

#[derive(Debug, Deserialize)]
struct NouvelEmpechement {
    agent_id: Uuid,
    motif_code: String,
    au: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
struct NouvelAdulte {
    agent_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Limite {
    limite: Option<i64>,
}

async fn niveaux(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<NiveauSuivi>>> {
    json(
        st.ent
            .suivi_niveaux_lire(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn attester(
    State(st): State<AppState>,
    s: EntSession,
    Path(niveau): Path<String>,
    Json(a): Json<Attestation>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .suivi_niveau_attester(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &niveau,
                a.objet_id,
                a.hebergement_hds_ref.as_deref(),
            )
            .await,
    )
}

async fn deposer_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(niveau): Path<String>,
    Json(a): Json<Avis>,
) -> Res<StatusCode> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(a.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    vide(
        st.ent
            .suivi_niveau_deposer_avis(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &niveau,
                &a.nom,
                octets,
                a.hebergement_hds_ref.as_deref(),
            )
            .await,
    )
}

async fn changer(
    State(st): State<AppState>,
    s: EntSession,
    Path(niveau): Path<String>,
    Json(e): Json<Etat>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .suivi_niveau_gerer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &niveau,
                e.actif,
                e.motif.as_deref(),
            )
            .await,
    )
}

async fn membres(
    State(st): State<AppState>,
    s: EntSession,
    Path(cercle): Path<String>,
) -> Res<Json<Vec<MembreCercle>>> {
    json(
        st.ent
            .suivi_cercle_lister(s.etablissement_id, s.user_id, &s.role, &cercle)
            .await,
    )
}

async fn ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(cercle): Path<String>,
    Json(m): Json<NouveauMembre>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .suivi_cercle_ajouter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &cercle,
            m.agent_id,
            &m.role_cercle,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .suivi_cercle_retirer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn decideurs(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MembreCercle>>> {
    json(
        st.ent
            .suivi_cellule_decideurs(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn empecher(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<NouvelEmpechement>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .suivi_empechement_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            e.agent_id,
            &e.motif_code,
            e.au,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn lever(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    vide(
        st.ent
            .suivi_empechement_lever(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<ParametreSuivi>> {
    json(
        st.ent
            .suivi_parametre_lire(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ecrire_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<ParametreSuivi>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .suivi_parametre_ecrire(s.etablissement_id, s.user_id, &s.role, &p)
            .await,
    )
}

async fn adultes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AdulteConfiance>>> {
    json(
        st.ent
            .suivi_adulte_confiance_lister(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<NouvelAdulte>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .suivi_adulte_confiance_designer(s.etablissement_id, s.user_id, &s.role, a.agent_id)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn retirer_adulte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .suivi_adulte_confiance_retirer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn journal(
    State(st): State<AppState>,
    s: EntSession,
    Path(cercle): Path<String>,
    Query(l): Query<Limite>,
) -> Res<Json<Vec<EntreeAcces>>> {
    json(
        st.ent
            .suivi_journal_lire(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &cercle,
                l.limite.unwrap_or(100),
            )
            .await,
    )
}
