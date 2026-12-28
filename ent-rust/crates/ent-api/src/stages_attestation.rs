//! Routes de l'**attestation de stage**, du **décompte des semaines** et de l'**évaluation de l'accueil** (socle 39, lot
//! ST5). L'autorité est `ent-db` (`stages_attestation.rs`). Trois familles :
//!
//! * établissement et référent : `/stages/dossiers/{id}/attestation*`, `/stages/semaines*`, `/stages/accueil-organismes` ;
//! * élève et responsables : `/stages/mes-attestations*` ;
//! * **publiques sans session** : `/suivi-stage/{jeton}/attestation*` (lien de suivi du tuteur). Le jeton tient lieu
//!   d'identité, l'établissement vient de l'adresse, le débit est limité par adresse IP (`anti_abus::regle`). Toute
//!   nouvelle route publique de ce fichier doit rester dans la liste `PUBLIQUES`.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::documents_signature::HorodatageAucun;
use ent_db::documents_signature_signer::ContexteSignature;
use ent_db::Acteur;
use ent_types::stages::{CodeEnvoyeDto, SignerLienBody};
use ent_types::stages_attestation::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::moteur_documents::MoteurDocuments;
use crate::routes::{base_url_publique, map_db};
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Un scan de 15 Mio encodé en base64, plus l'enveloppe JSON.
const CORPS_MAX: usize = 22 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/stages/dossiers/{id}/attestation",
            get(dossier).post(preparer),
        )
        .route(
            "/stages/dossiers/{id}/attestation/papier",
            post(papier).layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
        .route("/stages/dossiers/{id}/attestation/pdf", get(pdf))
        .route(
            "/stages/dossiers/{id}/attestation/contestations",
            post(contester),
        )
        .route(
            "/stages/dossiers/{id}/attestation/contestations/{contestation}/traitement",
            post(traiter),
        )
        .route("/stages/accueil-organismes", get(accueil_organismes))
        .route("/stages/semaines/classes", get(classes))
        .route("/stages/semaines", get(semaines).post(fixer_semaines))
        .route(
            "/stages/semaines/eleves/{eleve}/certification",
            post(certifier),
        )
        .route("/stages/mes-attestations", get(mes_attestations))
        .route(
            "/stages/mes-attestations/{id}/accueil",
            post(evaluer_accueil),
        )
        .route("/suivi-stage/{jeton}/attestation", get(lien))
        .route("/suivi-stage/{jeton}/attestation/pdf", get(lien_pdf))
        .route("/suivi-stage/{jeton}/attestation/code", post(lien_code))
        .route(
            "/suivi-stage/{jeton}/attestation/signature",
            post(lien_signer),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn reponse_pdf(octets: Vec<u8>) -> Response {
    let mut r = (StatusCode::OK, octets).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline; filename=\"attestation-de-stage.pdf\""),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    r
}

async fn dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierAttestationDto>> {
    s.ent
        .attestation_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreparerAttestationBody>,
) -> Res<Json<AttestationStageDto>> {
    let m = MoteurDocuments::depuis_env();
    s.ent
        .preparer_attestation_stage_for_actor(
            &acteur(&se),
            id,
            b,
            &m.moteur(),
            &base_url_publique(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn papier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PapierAttestationBody>,
) -> Res<StatusCode> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .papier_attestation_stage_for_actor(&acteur(&se), id, b, &ctx)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn pdf(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    s.ent
        .pdf_attestation_stage_for_actor(&acteur(&se), id)
        .await
        .map(reponse_pdf)
        .map_err(map_db)
}

async fn contester(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContesterAttestationBody>,
) -> Res<StatusCode> {
    s.ent
        .contester_attestation_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, contestation)): Path<(Uuid, Uuid)>,
    Json(b): Json<TraiterContestationBody>,
) -> Res<StatusCode> {
    s.ent
        .traiter_contestation_stage_for_actor(&acteur(&se), id, contestation, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn accueil_organismes(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<AccueilOrganismeDto>>> {
    s.ent
        .accueil_organismes_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn classes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ClasseStageDto>>> {
    s.ent
        .classes_semaines_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Classe {
    #[serde(default)]
    classe: String,
}

async fn semaines(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Classe>,
) -> Res<Json<SemainesClasseDto>> {
    s.ent
        .semaines_classe_stage_for_actor(&acteur(&se), &q.classe)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fixer_semaines(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Classe>,
    Json(b): Json<SemainesDuesBody>,
) -> Res<StatusCode> {
    s.ent
        .fixer_semaines_dues_stage_for_actor(&acteur(&se), &q.classe, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn certifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .certifier_decompte_stage_for_actor(&acteur(&se), eleve)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_attestations(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<MonAttestationDto>>> {
    s.ent
        .mes_attestations_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn evaluer_accueil(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvisAccueilBody>,
) -> Res<StatusCode> {
    s.ent
        .evaluer_accueil_eleve_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Lien du tuteur (public) ─────────────────────────

/// `?e=` : établissement, lu seulement quand l'adresse n'en désigne aucun (labo, démonstration).
#[derive(Deserialize)]
struct Etab {
    e: Option<Uuid>,
}

async fn lien(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
) -> Res<Json<Option<LienAttestationDto>>> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_attestation_stage(etab, &jeton)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lien_pdf(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
) -> Res<Response> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_attestation_pdf_stage(etab, &jeton)
        .await
        .map(reponse_pdf)
        .map_err(map_db)
}

async fn lien_code(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
) -> Res<Json<CodeEnvoyeDto>> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_attestation_code_stage(etab, &jeton)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lien_signer(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
    Json(b): Json<SignerLienBody>,
) -> Res<StatusCode> {
    let etab = tenant.etablissement_effectif(q.e)?;
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .lien_attestation_signer_stage(etab, &jeton, b, &ctx)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
