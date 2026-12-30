//! Routes des obligations légales : contrôle d'honorabilité (`/obligations/honorabilite…`, migration 7930) et listes
//! des élèves aux mairies (`/obligations/mairie…`, 7931), compte de résultat (7932), registre d'accessibilité (7933),
//! profession des responsables (7934) et constat d'effectifs (7935). L'autorité est `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::{NaiveDate, Utc};
use ent_db::EntDbError;
use ent_types::obligations::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/obligations/honorabilite", get(lister).post(verifier))
        .route(
            "/obligations/honorabilite/reglages",
            get(reglage).post(regler),
        )
        .route("/obligations/honorabilite/adultes", post(ajouter))
        .route(
            "/obligations/honorabilite/adultes/{id}/retrait",
            post(retirer),
        )
        .route(
            "/obligations/comptes-ddfip/{exercice}",
            get(ddfip).post(ddfip_noter),
        )
        .route(
            "/obligations/accessibilite",
            get(acc_lister).post(acc_creer),
        )
        .route("/obligations/accessibilite/{id}", post(acc_saisir))
        .route("/obligations/accessibilite/{id}/retrait", post(acc_retirer))
        .route("/obligations/accessibilite/{id}/registre.pdf", get(acc_pdf))
        .route("/obligations/professions", get(pcs_lister).post(pcs_saisir))
        .route("/obligations/professions/export.csv", get(pcs_csv))
        .route("/obligations/effectifs", get(constats).post(constat_figer))
        .route("/obligations/effectifs/{id}", get(constat))
        .route("/obligations/mairie", get(liste))
        .route("/obligations/mairie/envois", post(envoi))
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn lister(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AdulteHonorabiliteDto>>> {
    json(
        st.ent
            .hono_lister_for_actor(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await,
    )
}

async fn verifier(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<VerificationHonorabiliteBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .hono_verifier_for_actor(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await,
    )
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageHonorabiliteDto>> {
    json(
        st.ent
            .hono_reglage_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<ReglageHonorabiliteDto>,
) -> Res<Json<ReglageHonorabiliteDto>> {
    json(
        st.ent
            .hono_regler_for_actor(s.etablissement_id, s.user_id, &s.role, &r)
            .await,
    )
}

async fn ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelAdulteBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .hono_ajouter_adulte_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map(|_| ()),
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .hono_retirer_adulte_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ddfip(
    State(st): State<AppState>,
    s: EntSession,
    Path(exercice): Path<Uuid>,
) -> Res<Json<EnvoiDdfipDto>> {
    json(
        st.ent
            .ddfip_envoi_for_actor(s.etablissement_id, s.user_id, &s.role, exercice)
            .await,
    )
}

async fn ddfip_noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(exercice): Path<Uuid>,
    Json(b): Json<NoterEnvoiDdfipBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ddfip_noter_envoi_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                exercice,
                &b,
                Utc::now(),
            )
            .await,
    )
}

#[derive(Deserialize)]
struct DemandeListe {
    nature: String,
    periode: NaiveDate,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<DemandeListe>,
) -> Res<Json<ListeMairieDto>> {
    json(
        st.ent
            .mairie_liste_for_actor(s.etablissement_id, s.user_id, &s.role, &q.nature, q.periode)
            .await,
    )
}

async fn envoi(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EnvoiMairieBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .mairie_noter_envoi_for_actor(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await,
    )
}

async fn acc_lister(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RegistreAccessibiliteDto>>> {
    json(
        st.ent
            .acc_registres_for_actor(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await,
    )
}

async fn acc_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauRegistreBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .acc_creer_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map(|_| ()),
    )
}

async fn acc_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RubriqueAccessibiliteBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .acc_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await,
    )
}

async fn acc_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .acc_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

fn fichier(nom: &str, mime: &str, contenu: Vec<u8>) -> Json<FichierObligationDto> {
    Json(FichierObligationDto {
        nom: nom.into(),
        mime: mime.into(),
        contenu_base64: base64::engine::general_purpose::STANDARD.encode(contenu),
    })
}

async fn acc_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichierObligationDto>> {
    let pdf = st
        .ent
        .acc_pdf_for_actor(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(fichier(
        "registre-accessibilite.pdf",
        "application/pdf",
        pdf,
    ))
}

#[derive(Deserialize)]
struct Recherche {
    #[serde(default)]
    q: String,
}

async fn pcs_lister(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Recherche>,
) -> Res<Json<ListePcsDto>> {
    json(
        st.ent
            .pcs_liste_for_actor(s.etablissement_id, s.user_id, &s.role, &q.q)
            .await,
    )
}

async fn pcs_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SaisiePcsBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .pcs_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await,
    )
}

async fn pcs_csv(State(st): State<AppState>, s: EntSession) -> Res<Json<FichierObligationDto>> {
    let csv = st
        .ent
        .pcs_csv_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(fichier("professions-responsables.csv", "text/csv", csv))
}

async fn constats(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ConstatResumeDto>>> {
    json(
        st.ent
            .constats_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn constat_figer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauConstatBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .constat_figer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.arrete_au,
                Utc::now(),
            )
            .await
            .map(|_| ()),
    )
}

async fn constat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ConstatDto>> {
    json(
        st.ent
            .constat_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
