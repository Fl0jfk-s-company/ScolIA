//! Routes du lot SO4 du socle 36 : demandes « parler à quelqu'un » et rendez-vous.
//!
//! L'autorité est `ent-db` (`suivi_so4.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache. L'élève ne
//! voit que ses demandes, les réponses et ses rendez-vous ; la file et le message vont au seul destinataire.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use ent_db::suivi_so4::{AdulteProposable, DetailDemande, LigneDemande, MaDemande, RdvAgenda};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/suivi/demandes", post(emettre))
        .route("/suivi/demandes/mes-demandes", get(mes_demandes))
        .route("/suivi/demandes/file", get(file))
        .route("/suivi/demandes/reglage", get(reglage).put(regler))
        .route("/suivi/demandes/adultes", get(adultes))
        .route("/suivi/demandes/destinataires", get(destinataires))
        .route("/suivi/demandes/{id}", get(lire))
        .route("/suivi/demandes/{id}/prise", post(prendre))
        .route("/suivi/demandes/{id}/reponse", post(repondre))
        .route("/suivi/demandes/{id}/redirection", post(rediriger))
        .route("/suivi/demandes/{id}/cloture", post(cloturer))
        .route("/suivi/rdv", post(rdv_proposer))
        .route("/suivi/rdv/agenda", get(rdv_agenda))
        .route("/suivi/rdv/{id}/reponse", post(rdv_repondre))
        .route("/suivi/rdv/{id}/etat", post(rdv_etat))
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

#[derive(Debug, Serialize, Deserialize)]
struct ReglageAvis {
    avis_destinataire: bool,
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageAvis>> {
    json(
        st.ent
            .demande_reglage_lire(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|avis_destinataire| ReglageAvis { avis_destinataire }),
    )
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<ReglageAvis>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .demande_reglage_ecrire(s.etablissement_id, s.user_id, &s.role, r.avis_destinataire)
            .await,
    )
}

fn sans_contenu(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Demande {
    destinataire_type: String,
    destinataire_agent_id: Option<Uuid>,
    #[serde(default)]
    pour_camarade: bool,
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FiltreFile {
    #[serde(default)]
    ouvertes: bool,
}

#[derive(Debug, Deserialize)]
struct Reponse {
    texte: String,
}

#[derive(Debug, Deserialize)]
struct Redirection {
    vers_type: String,
}

#[derive(Debug, Deserialize)]
struct Creneau {
    eleve_id: Uuid,
    demande_id: Option<Uuid>,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct ReponseRdv {
    accepter: bool,
}

#[derive(Debug, Deserialize)]
struct EtatRdv {
    etat: String,
}

async fn emettre(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Demande>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .demande_emettre(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &d.destinataire_type,
            d.destinataire_agent_id,
            d.pour_camarade,
            d.message.as_deref(),
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn mes_demandes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MaDemande>>> {
    json(
        st.ent
            .demandes_mes(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn adultes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AdulteProposable>>> {
    json(
        st.ent
            .demande_adultes_proposables(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn destinataires(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<String>>> {
    json(
        st.ent
            .demande_destinataires_proposes(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn file(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreFile>,
) -> Res<Json<Vec<LigneDemande>>> {
    json(
        st.ent
            .demandes_file(s.etablissement_id, s.user_id, &s.role, f.ouvertes)
            .await,
    )
}

async fn lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailDemande>> {
    json(
        st.ent
            .demande_lire(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn prendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .demande_prendre(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Reponse>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .demande_repondre(s.etablissement_id, s.user_id, &s.role, id, &r.texte)
            .await,
    )
}

async fn rediriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Redirection>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .demande_rediriger(s.etablissement_id, s.user_id, &s.role, id, &r.vers_type)
            .await,
    )
}

async fn cloturer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .demande_cloturer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn rdv_proposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Creneau>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .rdv_proposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            c.eleve_id,
            c.demande_id,
            c.debut,
            c.fin,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn rdv_agenda(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RdvAgenda>>> {
    json(
        st.ent
            .rdv_agenda(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn rdv_repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseRdv>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .rdv_repondre_eleve(s.etablissement_id, s.user_id, &s.role, id, r.accepter)
            .await,
    )
}

async fn rdv_etat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EtatRdv>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .rdv_etat(s.etablissement_id, s.user_id, &s.role, id, &e.etat)
            .await,
    )
}
