//! Routes du lot EX12 du socle 38 (examens) : inscriptions nationales, confirmations signées, corrections (EXA-320 à 327).
//!
//! L'autorité est `ent-db` (`examens_ex12.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex12::{
    Anomalie, CorrectionVue, InscriptionVue, MonInscription, NonSignee, NouvelleConfirmation,
    NouvelleInscription, OptionInscription, Signature,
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
        .route("/examens/inscriptions", get(liste).post(preparer))
        .route("/examens/inscriptions/controle", get(controle))
        .route("/examens/inscriptions/non-signees", get(non_signees))
        .route("/examens/inscriptions/corrections", get(corrections))
        .route(
            "/examens/inscriptions/corrections/{id}/traitement",
            post(traiter),
        )
        .route(
            "/examens/inscriptions/{id}/options",
            post(option_ajouter).delete(option_retirer),
        )
        .route("/examens/inscriptions/{id}/saisie", post(saisie))
        .route(
            "/examens/inscriptions/{id}/confirmation",
            post(confirmation),
        )
        .route("/examens/inscriptions/{id}/reprise", post(reprendre))
        .route("/examens/inscriptions/{id}/relance", post(relancer))
        .route("/examens/inscriptions/{id}/depot", post(depot))
        .route("/examens/inscriptions/{id}/retrait", post(retirer))
        .route("/examens/inscriptions/{id}/corrections", post(demander))
        .route("/examens/confirmations/{id}/signature", post(signer))
        .route("/examens/mes-inscriptions", get(mes_inscriptions))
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
struct Filtre {
    annee_id: Option<Uuid>,
    examen: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Motif {
    motif: String,
}

#[derive(Debug, Deserialize)]
struct Demande {
    nature: String,
    texte: String,
}

#[derive(Debug, Deserialize)]
struct Traitement {
    acceptee: bool,
    reponse: String,
}

#[derive(Debug, Deserialize)]
struct Ouvertes {
    #[serde(default)]
    ouvertes: bool,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<InscriptionVue>>> {
    json(
        st.ent
            .examens_inscriptions_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.annee_id,
                f.examen,
            )
            .await,
    )
}

async fn preparer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleInscription>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_inscription_preparer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn controle(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<Anomalie>>> {
    json(
        st.ent
            .examens_inscriptions_controle_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.annee_id,
            )
            .await,
    )
}

async fn non_signees(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<NonSignee>>> {
    json(
        st.ent
            .examens_inscriptions_non_signees_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.annee_id,
            )
            .await,
    )
}

async fn corrections(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Ouvertes>,
) -> Res<Json<Vec<CorrectionVue>>> {
    json(
        st.ent
            .examens_inscription_corrections_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.ouvertes,
            )
            .await,
    )
}

async fn traiter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<Traitement>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_correction_traiter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                t.acceptee,
                t.reponse,
            )
            .await,
    )
}

async fn option_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<OptionInscription>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_option_ajouter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                o,
            )
            .await,
    )
}

async fn option_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<OptionInscription>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_option_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                o,
            )
            .await,
    )
}

async fn saisie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_saisie_declarer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn confirmation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<NouvelleConfirmation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_inscription_confirmation_deposer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            c,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn reprendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_reprendre_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn relancer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_relancer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn depot(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_deposee_declarer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Motif>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_inscription_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                m.motif,
            )
            .await,
    )
}

async fn demander(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Demande>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_inscription_correction_demander_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            d.nature,
            d.texte,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Signature>> {
    json(
        st.ent
            .examens_inscription_signer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn mes_inscriptions(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonInscription>>> {
    json(
        st.ent
            .examens_mes_inscriptions_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
