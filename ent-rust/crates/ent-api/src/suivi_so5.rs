//! Routes du lot SO5 du socle 36 : psychologue, coordination (niveau 1, derrière l'attestation du DPO).
//!
//! L'autorité est `ent-db` (`suivi_so5.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Aucune note clinique : entretiens sans contenu, communications dans l'ENT seulement (jamais de courriel).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::suivi_so5::{
    AccesMajeurLigne, CommunicationRecue, ConsentementLigne, EntretienLigne, OppositionLigne,
    SuiviLigne,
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
        .route("/suivi/psy/entretiens", post(entretien).get(entretiens))
        .route("/suivi/psy/suivis", post(suivi_ouvrir).get(suivis))
        .route("/suivi/psy/suivis/{id}/cloture", post(suivi_clore))
        .route("/suivi/psy/consentements", post(consentement))
        .route("/suivi/psy/consentements/eleve/{id}", get(consentements))
        .route(
            "/suivi/psy/consentements/{id}/retrait",
            post(so5_consentement_retirer),
        )
        .route("/suivi/psy/titulaires/{id}", get(titulaires))
        .route("/suivi/psy/oppositions", post(opposition))
        .route("/suivi/psy/oppositions/eleve/{id}", get(oppositions))
        .route(
            "/suivi/psy/oppositions/{id}/levee",
            post(so5_opposition_lever),
        )
        .route("/suivi/psy/communications", post(communication))
        .route("/suivi/communications/recues", get(recues))
        .route("/suivi/acces-majeur", post(acces_accorder).get(acces_mes))
        .route("/suivi/acces-majeur/{id}/revocation", post(acces_revoquer))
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

fn sans_contenu(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct NouvelEntretien {
    eleve_id: Uuid,
    le: NaiveDate,
    duree_minutes: i32,
    nature: String,
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct NouveauSuivi {
    eleve_id: Uuid,
    #[serde(default)]
    eleve_accepte_pastille: bool,
}

#[derive(Debug, Deserialize)]
struct NouveauConsentement {
    eleve_id: Uuid,
    objet: String,
    titulaire_user_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct NouvelleOpposition {
    eleve_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct NouvelleCommunication {
    eleve_id: Uuid,
    destinataire_user_id: Uuid,
    texte: String,
    #[serde(default)]
    malgre_opposition: bool,
}

#[derive(Debug, Deserialize)]
struct NouvelAcces {
    titulaire_user_id: Uuid,
}

async fn entretien(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelEntretien>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so5_entretien_enregistrer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                d.eleve_id,
                d.le,
                d.duree_minutes,
                &d.nature,
            )
            .await,
    )
}

async fn entretiens(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<EntretienLigne>>> {
    json(
        st.ent
            .so5_entretiens_mes(s.etablissement_id, s.user_id, &s.role, f.eleve_id)
            .await,
    )
}

async fn suivi_ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouveauSuivi>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so5_suivi_ouvrir(
                s.etablissement_id,
                s.user_id,
                &s.role,
                d.eleve_id,
                d.eleve_accepte_pastille,
            )
            .await,
    )
}

async fn suivis(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SuiviLigne>>> {
    json(
        st.ent
            .so5_suivis_mes(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn suivi_clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so5_suivi_clore(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn consentement(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouveauConsentement>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so5_consentement_enregistrer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                d.eleve_id,
                &d.objet,
                d.titulaire_user_id,
            )
            .await,
    )
}

async fn consentements(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<ConsentementLigne>>> {
    json(
        st.ent
            .so5_consentements_eleve(s.etablissement_id, s.user_id, &s.role, eleve)
            .await,
    )
}

async fn so5_consentement_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so5_consentement_retirer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn titulaires(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::suivi_so5::TitulaireLigne>>> {
    st.ent
        .so5_titulaires(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn opposition(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelleOpposition>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so5_opposition_enregistrer(s.etablissement_id, s.user_id, &s.role, d.eleve_id)
            .await,
    )
}

async fn oppositions(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<OppositionLigne>>> {
    json(
        st.ent
            .so5_oppositions_eleve(s.etablissement_id, s.user_id, &s.role, eleve)
            .await,
    )
}

async fn so5_opposition_lever(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so5_opposition_lever(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn communication(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelleCommunication>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so5_communication_envoyer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                d.eleve_id,
                d.destinataire_user_id,
                &d.texte,
                d.malgre_opposition,
            )
            .await,
    )
}

async fn recues(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CommunicationRecue>>> {
    json(
        st.ent
            .so5_communications_recues(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn acces_accorder(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelAcces>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so5_acces_majeur_accorder(s.etablissement_id, s.user_id, &s.role, d.titulaire_user_id)
            .await,
    )
}

async fn acces_mes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AccesMajeurLigne>>> {
    json(
        st.ent
            .so5_acces_majeur_mes(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn acces_revoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so5_acces_majeur_revoquer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
