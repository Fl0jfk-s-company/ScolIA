//! Routes de la **convention de stage** (socle 39, lot ST1 (c)). L'autorité est `ent-db` (`stages_convention.rs`) :
//! droits, états, circuit de signature. Deux familles de routes :
//!
//! * avec session : `/stages/dossiers/{id}/validation`, `/stages/dossiers/{id}/convention/*` (secrétariat, direction) et
//!   `/stages/mes-conventions/*` (élève, responsables) ;
//! * **publiques sans session** : `/signature-stage/{jeton}/*` (lien personnel). Le jeton (256 bits, haché en base)
//!   tient lieu d'identité, l'établissement vient de l'adresse (D-012), le débit est limité par adresse IP
//!   (`anti_abus::regle`). Toute nouvelle route publique de ce fichier doit rester dans la liste `PUBLIQUES`.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::documents_signature::HorodatageAucun;
use ent_db::documents_signature_signer::ContexteSignature;
use ent_db::Acteur;
use ent_types::stages::*;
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
        .route("/stages/signataires-etablissement", get(signataires))
        .route("/stages/dossiers/{id}/validation", post(valider))
        .route("/stages/dossiers/{id}/convention", get(suivi))
        .route("/stages/dossiers/{id}/convention/relances", post(relancer))
        .route(
            "/stages/dossiers/{id}/convention/papier",
            post(papier).layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
        .route(
            "/stages/dossiers/{id}/convention/signataires/{signataire}/papier",
            get(papier_a_lire),
        )
        .route(
            "/stages/dossiers/{id}/convention/signataires/{signataire}/controle",
            post(controle_papier),
        )
        .route("/stages/dossiers/{id}/convention/pdf", get(pdf))
        .route(
            "/stages/dossiers/{id}/convention/signature/defi",
            post(signature_defi),
        )
        .route(
            "/stages/dossiers/{id}/convention/signature",
            post(signature_etablissement),
        )
        .route("/stages/mes-conventions", get(mes_conventions))
        .route("/stages/mes-conventions/{id}/lien", post(mon_lien))
        .route("/stages/mes-conventions/{id}/pdf", get(mon_pdf))
        .route("/signature-stage/{jeton}", get(lien))
        .route("/signature-stage/{jeton}/pdf", get(lien_pdf))
        .route("/signature-stage/{jeton}/code", post(lien_code))
        .route("/signature-stage/{jeton}/signature", post(lien_signer))
        .route(
            "/signature-stage/{jeton}/papier",
            post(lien_papier).layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

/// Réponse PDF : jamais mise en cache ni indexée.
fn fichier_pdf(octets: Vec<u8>) -> Response {
    let mut r = octets.into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline; filename=\"convention-de-stage.pdf\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    r
}

/// Scan déposé par un tiers : servi en pièce jointe, type lu sur les premiers octets, jamais deviné par le
/// navigateur.
fn fichier_scan(octets: Vec<u8>) -> Response {
    let (mime, nom) = if octets.starts_with(b"%PDF-") {
        (
            "application/pdf",
            "attachment; filename=\"signature-papier.pdf\"",
        )
    } else if octets.starts_with(&[0xFF, 0xD8, 0xFF]) {
        (
            "image/jpeg",
            "attachment; filename=\"signature-papier.jpg\"",
        )
    } else if octets.starts_with(&[0x89, b'P', b'N', b'G']) {
        ("image/png", "attachment; filename=\"signature-papier.png\"")
    } else {
        (
            "application/octet-stream",
            "attachment; filename=\"signature-papier\"",
        )
    };
    let mut r = fichier_pdf(octets);
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static(nom));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    r
}

async fn signataires(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<SignataireEtablissementDto>>> {
    s.ent
        .signataires_etablissement_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderStageBody>,
) -> Res<Json<EnvoisConventionDto>> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .valider_stage_for_actor(&acteur(&se), id, b, &ctx, &base_url_publique())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signature_defi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DefiSignatureStageDto>> {
    let d = s
        .ent
        .demarrer_signature_etablissement_stage_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(Json(DefiSignatureStageDto {
        defi_id: d.defi_id,
        intention: d.intention,
        options: d.options,
    }))
}

async fn signature_etablissement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerEtablissementBody>,
) -> Res<StatusCode> {
    let credential: ent_auth::PublicKeyCredential =
        serde_json::from_value(b.credential).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "réponse de passkey illisible".to_string(),
            )
        })?;
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .signer_etablissement_stage_for_actor(
            &acteur(&se),
            id,
            b.defi_id,
            &credential,
            &ctx,
            &base_url_publique(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ConventionStageSuiviDto>> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    // Un échec de clôture ne prive pas de la lecture ; un refus de droit se retrouve à la ligne suivante.
    if let Err(e) = s
        .ent
        .clore_convention_eleve_majeur_for_actor(&acteur(&se), &ctx, id, &base_url_publique())
        .await
    {
        tracing::debug!("stages : clôture à la majorité non faite : {e}");
    }
    s.ent
        .convention_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RelanceConventionBody>,
) -> Res<Json<EnvoisConventionDto>> {
    s.ent
        .relancer_convention_stage_for_actor(&acteur(&se), id, b, &base_url_publique())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn papier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PapierConventionBody>,
) -> Res<StatusCode> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .papier_convention_stage_for_actor(&acteur(&se), id, b, &ctx, &base_url_publique())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn papier_a_lire(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, signataire)): Path<(Uuid, Uuid)>,
) -> Res<Response> {
    let octets = s
        .ent
        .lire_papier_stage_for_actor(&acteur(&se), id, signataire)
        .await
        .map_err(map_db)?;
    Ok(fichier_scan(octets))
}

async fn controle_papier(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, signataire)): Path<(Uuid, Uuid)>,
    Json(b): Json<ControlePapierBody>,
) -> Res<StatusCode> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    let motif = (!b.accepte).then(|| b.motif.unwrap_or_default());
    s.ent
        .controler_papier_stage_for_actor(
            &acteur(&se),
            id,
            signataire,
            motif,
            &ctx,
            &base_url_publique(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn pdf(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    s.ent
        .pdf_convention_stage_for_actor(&acteur(&se), id)
        .await
        .map(fichier_pdf)
        .map_err(map_db)
}

async fn mes_conventions(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<MaConventionDto>>> {
    s.ent
        .mes_conventions_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_lien(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EnvoisConventionDto>> {
    s.ent
        .mon_lien_convention_stage_for_actor(&acteur(&se), id, &base_url_publique())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_pdf(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    s.ent
        .mon_pdf_convention_stage_for_actor(&acteur(&se), id)
        .await
        .map(fichier_pdf)
        .map_err(map_db)
}

// ───────────────────────── Lien public ─────────────────────────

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
) -> Res<Json<LienSignatureDto>> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_signature_stage(etab, &jeton)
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
        .lien_pdf_stage(etab, &jeton)
        .await
        .map(fichier_pdf)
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
        .lien_demander_code_stage(etab, &jeton)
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
        .lien_signer_stage(etab, &jeton, b, &ctx, &base_url_publique())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn lien_papier(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
    Json(b): Json<PapierLienBody>,
) -> Res<StatusCode> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_deposer_papier_stage(etab, &jeton, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
