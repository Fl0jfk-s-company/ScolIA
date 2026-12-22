//! Socle 11, lot MB4b : **appareils mobiles** d'une personne (`docs/socles/11_MB4B_LIVRAISON.md`).
//!
//! - `POST /mobile/appareils` : enrôle la clé publique de l'appareil pour la session courante. La requête doit porter
//!   `X-ScolIA-Signature` **signée par la clé qu'elle présente** (preuve de possession, `mobile_signature`) ; la présence
//!   du titulaire n'est pas exigée ici.
//! - `GET /mobile/appareils` : « Mes appareils » (actifs puis révoqués récents), l'appareil courant est marqué.
//! - `DELETE /mobile/appareils/{id}` : la personne révoque l'un de **ses** appareils (et la session qu'il a ouverte).
//!   Un appareil inconnu, d'une autre personne ou déjà révoqué donne le même `404`.
//!
//! Aucune route ne sert la clé publique d'un tiers ; l'application de la signature sur les écritures est le lot MB4c.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use base64::Engine;
use chrono::{DateTime, Utc};
use ent_db::mobile_appareil::{AppareilMobile, ErreurAppareil};
use ent_types::erreurs::CodeErreur;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::enveloppe::avec_code;
use crate::mobile_signature::{controler, ErreurSignature};
use crate::AppState;

const CHEMIN: &str = "/mobile/appareils";
const NOM_MAX: usize = 80;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(CHEMIN, get(lister).post(enroler))
        .route("/mobile/appareils/{id}", delete(revoquer))
}

#[derive(Deserialize)]
struct SaisieEnrolement {
    nom: String,
    plateforme: String,
    cle_publique: String,
}

#[derive(Serialize)]
struct AppareilDto {
    id: Uuid,
    nom: String,
    plateforme: String,
    cree_le: DateTime<Utc>,
    derniere_vue_le: DateTime<Utc>,
    revoque_le: Option<DateTime<Utc>>,
    revoque_motif: Option<String>,
    /// Appareil enrôlé par la session qui interroge.
    courant: bool,
}

impl From<AppareilMobile> for AppareilDto {
    fn from(a: AppareilMobile) -> Self {
        AppareilDto {
            id: a.id,
            nom: a.nom,
            plateforme: a.plateforme,
            cree_le: a.cree_le,
            derniere_vue_le: a.derniere_vue_le,
            revoque_le: a.revoque_le,
            revoque_motif: a.revoque_motif,
            courant: a.courant,
        }
    }
}

fn panne(e: impl std::fmt::Display) -> Response {
    tracing::error!("appareils mobiles : {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Service momentanément indisponible.",
    )
        .into_response()
}

/// Clé publique P-256 non compressée en base64url sans remplissage : 65 octets, soit 87 caractères.
fn cle_bien_formee(cle: &str) -> bool {
    cle.len() == 87
        && base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(cle)
            .is_ok_and(|o| o.len() == 65 && o[0] == 0x04)
}

async fn enroler(
    State(s): State<AppState>,
    session: EntSession,
    en_tetes: HeaderMap,
    corps: Bytes,
) -> Response {
    let Ok(saisie) = serde_json::from_slice::<SaisieEnrolement>(&corps) else {
        return avec_code(CodeErreur::RequeteInvalide, "Requête illisible.");
    };
    let nom = saisie.nom.trim();
    if nom.is_empty() || nom.chars().count() > NOM_MAX || nom.chars().any(char::is_control) {
        return avec_code(CodeErreur::ChampInvalide, "Nom d'appareil invalide.");
    }
    if !matches!(saisie.plateforme.as_str(), "android" | "ios") {
        return avec_code(CodeErreur::ChampInvalide, "Plateforme invalide.");
    }
    if !cle_bien_formee(&saisie.cle_publique) {
        return avec_code(CodeErreur::ChampInvalide, "Clé d'appareil invalide.");
    }
    // Preuve de possession : la requête est signée par la clé qu'elle présente.
    let Some(signature) = en_tetes
        .get("x-scolia-signature")
        .and_then(|v| v.to_str().ok())
    else {
        return avec_code(
            CodeErreur::AppareilNonLie,
            "Signature d'appareil manquante.",
        );
    };
    let cle_idem = en_tetes
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok());
    let maintenant = (s.horloge)();
    if let Err(e) = controler(
        &saisie.cle_publique,
        "POST",
        CHEMIN,
        &corps,
        cle_idem,
        signature,
        maintenant.timestamp(),
        false,
    ) {
        let code = match e {
            ErreurSignature::PresenceRequise => CodeErreur::PresenceRequise,
            _ => CodeErreur::AppareilNonLie,
        };
        return avec_code(code, "Signature d'appareil refusée.");
    }
    match s
        .ent
        .mob_appareil_enroler(
            session.etablissement_id,
            session.user_id,
            session.session_id,
            nom,
            &saisie.plateforme,
            &saisie.cle_publique,
            maintenant,
            crate::mobile_gestes::garde_active(
                std::env::var("ENT_ENV").ok().as_deref(),
                std::env::var("ENT_MOBILE_SIGNATURE").ok().as_deref(),
            ),
        )
        .await
    {
        Ok(a) => (StatusCode::CREATED, Json(AppareilDto::from(a))).into_response(),
        Err(ErreurAppareil::CleDejaUtilisee) => avec_code(
            CodeErreur::ObjetConflit,
            "Cet appareil est déjà associé à un compte.",
        ),
        Err(ErreurAppareil::TropDAppareils) => avec_code(
            CodeErreur::RegleNonRespectee,
            "Trop d'appareils associés : retirez-en un dans « Mes appareils ».",
        ),
        Err(ErreurAppareil::PreuveInsuffisante) => avec_code(
            CodeErreur::AppareilNonLie,
            "Reconnectez-vous avec votre passkey pour associer cet appareil.",
        ),
        Err(ErreurAppareil::Db(e)) => panne(e),
    }
}

async fn lister(State(s): State<AppState>, session: EntSession) -> Response {
    match s
        .ent
        .mob_appareils_de(
            session.etablissement_id,
            session.user_id,
            session.session_id,
        )
        .await
    {
        Ok(l) => Json(l.into_iter().map(AppareilDto::from).collect::<Vec<_>>()).into_response(),
        Err(e) => panne(e),
    }
}

async fn revoquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Response {
    match s
        .ent
        .mob_appareil_revoquer(
            session.etablissement_id,
            session.user_id,
            id,
            "personne",
            (s.horloge)(),
        )
        .await
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => avec_code(CodeErreur::ObjetIntrouvable, "Appareil introuvable."),
        Err(e) => panne(e),
    }
}

#[cfg(test)]
mod tests {
    use super::cle_bien_formee;

    #[test]
    fn cle_de_65_octets_commencant_par_04() {
        let ok = format!("BA{}", "A".repeat(85));
        assert!(cle_bien_formee(&ok));
        assert!(!cle_bien_formee(&format!("AA{}", "A".repeat(85))));
        assert!(!cle_bien_formee("BA"));
        assert!(!cle_bien_formee(&format!("BA{}!", "A".repeat(84))));
    }
}
