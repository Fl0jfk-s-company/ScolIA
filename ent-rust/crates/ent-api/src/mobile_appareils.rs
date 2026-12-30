//! Socle 11, lot MB4b : **appareils mobiles** d'une personne (`docs/socles/11_MB4B_LIVRAISON.md`).
//!
//! - `POST /mobile/appareils` : enrôle la clé publique de l'appareil pour la session courante. La requête doit porter
//!   `X-ScolIA-Signature` **signée par la clé qu'elle présente** (preuve de possession, `mobile_signature`) ; la présence
//!   du titulaire n'est pas exigée ici.
//! - `GET /mobile/appareils` : « Mes appareils » (actifs puis révoqués récents), l'appareil courant est marqué.
//! - `DELETE /mobile/appareils/{id}` : la personne révoque l'un de **ses** appareils (et la session qu'il a ouverte).
//!   Un appareil inconnu, d'une autre personne ou déjà révoqué donne le même `404`.
//!
//! Aucune route ne sert la clé publique d'un tiers.
//!
//! ## Lot MB4c : la session liée
//! Enrôler l'appareil depuis une session **mobile** la **lie** à l'appareil (`ent_session.appareil_id`). La couche
//! [`signature_appareil`] (posée dans [`crate::app`], à l'intérieur de la résolution de session et à l'extérieur du registre
//! d'idempotence) ne s'applique qu'à une session liée ; une session web ou une session mobile pas encore liée passe sans
//! rien changer. Pour une session liée :
//! - **écriture** (`POST`, `PUT`, `PATCH`, `DELETE`) : `X-ScolIA-Signature` valide **et** `Idempotency-Key` exigés, sinon
//!   `403 appareil.non_lie` (ou `400 idempotence.requise`) : un jeton copié sans la clé n'écrit jamais ;
//! - **lecture** : signature valide, ou à défaut une requête signée de la même session il y a moins de 15 minutes (R-MO5) ;
//! - un appareil révoqué ou d'une autre personne n'écrit ni ne lit.
//!
//! Le geste ★ se déclare par l'extracteur [`PresenceTitulaire`] : `403 presence.requise` quand la session est liée et que la
//! requête signée n'atteste pas la présence (`p=1`, signé donc non modifiable en route). Une session sans appareil (web)
//! n'est pas concernée : le web a ses propres confirmations. La durée mobile (90 jours glissants) n'est accordée qu'à
//! l'enrôlement, pour une session passkey récente et un téléphone verrouillé (`verrou_configure`).

use axum::body::{Body, Bytes};
use axum::extract::{FromRequestParts, Path, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use base64::Engine;
use chrono::{DateTime, Utc};
use ent_db::mobile_appareil::{
    AppareilMobile, ErreurAppareil, PolitiqueMobile, LECTURE_SANS_SIGNATURE_S,
};
use ent_types::erreurs::CodeErreur;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::{EntSession, SessionPreResolue};
use crate::enveloppe::avec_code;
use crate::mobile_signature::{analyser_en_tete, controler, ErreurSignature};
use crate::AppState;

const CHEMIN: &str = "/mobile/appareils";
const NOM_MAX: usize = 80;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(CHEMIN, get(lister).post(enroler))
        .route("/mobile/appareils/{id}", delete(revoquer))
        .route("/mobile/politique", get(politique))
}

#[derive(Deserialize)]
struct SaisieEnrolement {
    nom: String,
    plateforme: String,
    cle_publique: String,
    /// Clé sans présence qui signe les requêtes courantes (absente des applis antérieures).
    #[serde(default)]
    cle_courante: Option<String>,
    /// Le téléphone déclare un verrou d'écran : condition de la durée mobile (R-MO9). Une déclaration de l'appli, pas
    /// une preuve (sans attestation, Q-MO4) : la parade est la fraîcheur de la passkey exigée en plus.
    #[serde(default)]
    verrou_configure: bool,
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
    if !cle_bien_formee(&saisie.cle_publique)
        || saisie
            .cle_courante
            .as_deref()
            .is_some_and(|c| !cle_bien_formee(c))
    {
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
            saisie.verrou_configure,
            maintenant,
            crate::mobile_gestes::garde_active(
                std::env::var("ENT_ENV").ok().as_deref(),
                std::env::var("ENT_MOBILE_SIGNATURE").ok().as_deref(),
            ),
        )
        .await
    {
        Ok(a) => {
            if let Some(cle) = saisie.cle_courante.as_deref() {
                if let Err(e) = s
                    .ent
                    .mob_definir_cle_courante(session.etablissement_id, a.id, cle)
                    .await
                {
                    return panne(e);
                }
            }
            (StatusCode::CREATED, Json(AppareilDto::from(a))).into_response()
        }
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
    _presence: PresenceTitulaire,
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

// ---------------------------------------------------------------------------------------------------------------------
// MB4c : couche de signature, présence du titulaire, politique
// ---------------------------------------------------------------------------------------------------------------------

/// En-tête de signature de la clé d'appareil.
pub const EN_TETE_SIGNATURE: &str = "x-scolia-signature";

/// Routes qu'une session liée atteint même sans signature (fermer sa propre session ne peut rien voler).
const EXEMPTES: &[&str] = &["/auth/logout"];

/// Signature vérifiée de la requête en cours (extension posée par [`signature_appareil`]).
#[derive(Debug, Clone, Copy)]
pub struct SignatureVerifiee {
    pub appareil_id: Uuid,
    /// La requête signée atteste la présence du titulaire (`p=1`).
    pub presence: bool,
    /// `false` pour une lecture admise sans signature (fenêtre de 15 minutes).
    pub signee: bool,
}

fn est_ecriture(m: &Method) -> bool {
    matches!(
        *m,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn non_lie(msg: &'static str) -> Response {
    avec_code(CodeErreur::AppareilNonLie, msg)
}

/// Couche de signature (voir l'en-tête du module).
pub async fn signature_appareil(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let Some(info) = req
        .extensions()
        .get::<SessionPreResolue>()
        .map(|s| s.0.clone())
    else {
        return next.run(req).await;
    };
    let Some(appareil_id) = info.appareil_id else {
        return next.run(req).await;
    };
    if EXEMPTES.contains(&req.uri().path()) {
        return next.run(req).await;
    }
    let ecriture = est_ecriture(req.method());
    let maintenant = (state.horloge)();

    let appareil = match state
        .ent
        .mob_appareil_actif(info.etablissement_id, appareil_id)
        .await
    {
        Ok(Some(a)) if a.user_id == info.user_id => a,
        Ok(_) => return non_lie("Cet appareil n'est plus associé à votre compte."),
        Err(_) => {
            return avec_code(
                CodeErreur::ServiceMaintenance,
                "Service momentanément indisponible.",
            )
        }
    };

    let en_tete = req
        .headers()
        .get(EN_TETE_SIGNATURE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let cle_idem = req
        .headers()
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let Some(en_tete) = en_tete else {
        // Sans signature : écriture jamais ; lecture seulement dans la fenêtre qui suit une requête signée.
        let fenetre_ouverte = !ecriture
            && info
                .derniere_signature_le
                .is_some_and(|t| (maintenant - t).num_seconds().abs() <= LECTURE_SANS_SIGNATURE_S);
        if !fenetre_ouverte {
            return non_lie("La requête n'est pas signée par l'appareil.");
        }
        let mut req = req;
        req.extensions_mut().insert(SignatureVerifiee {
            appareil_id,
            presence: false,
            signee: false,
        });
        return next.run(req).await;
    };

    // `/auth/*` est hors registre d'idempotence : la signature y porte `-`.
    if ecriture && cle_idem.is_none() && !req.uri().path().starts_with("/auth/") {
        return avec_code(
            CodeErreur::IdempotenceRequise,
            "L'en-tête Idempotency-Key est obligatoire sur une écriture signée.",
        );
    }
    let Ok(lu) = analyser_en_tete(&en_tete) else {
        return non_lie("Signature d'appareil illisible.");
    };

    let (parts, corps) = req.into_parts();
    let octets = if ecriture {
        match axum::body::to_bytes(corps, crate::max_body_bytes()).await {
            Ok(o) => o,
            Err(_) => {
                return avec_code(
                    CodeErreur::CorpsTropGros,
                    "Le contenu envoyé est trop volumineux.",
                )
            }
        }
    } else {
        Bytes::new()
    };
    let chemin = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| parts.uri.path().to_string());
    let verifier = |cle: &str| {
        controler(
            cle,
            parts.method.as_str(),
            &chemin,
            &octets,
            cle_idem.as_deref(),
            &en_tete,
            maintenant.timestamp(),
            false,
        )
    };
    // La clé courante n'atteste jamais la présence : une signature `p=1` ne vaut que de la clé de présence.
    let controle =
        match verifier(&appareil.cle_publique).or_else(|e| match appareil.cle_courante.as_deref() {
            Some(c) if !lu.presence => verifier(c),
            _ => Err(e),
        }) {
            Ok(c) => c,
            Err(_) => return non_lie("Signature d'appareil refusée."),
        };
    if state
        .ent
        .mob_noter_signature(
            info.etablissement_id,
            info.session_id,
            appareil_id,
            lu.instant,
            maintenant,
        )
        .await
        .is_err()
    {
        return avec_code(
            CodeErreur::ServiceMaintenance,
            "Service momentanément indisponible.",
        );
    }
    let corps = if ecriture {
        Body::from(octets)
    } else {
        Body::empty()
    };
    let mut req = Request::from_parts(parts, corps);
    req.extensions_mut().insert(SignatureVerifiee {
        appareil_id,
        presence: controle.presence,
        signee: true,
    });
    next.run(req).await
}

/// Extracteur d'un geste ★ : exige la présence du titulaire quand la session est liée à un appareil.
#[derive(Debug, Clone, Copy)]
pub struct PresenceTitulaire;

impl FromRequestParts<AppState> for PresenceTitulaire {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, Self::Rejection> {
        let liee = parts
            .extensions
            .get::<SessionPreResolue>()
            .is_some_and(|s| s.0.appareil_id.is_some());
        if !liee {
            return Ok(Self);
        }
        match parts.extensions.get::<SignatureVerifiee>() {
            Some(s) if s.signee && s.presence => Ok(Self),
            _ => Err(avec_code(
                CodeErreur::PresenceRequise,
                "Une confirmation de votre présence est nécessaire.",
            )),
        }
    }
}

#[derive(Serialize)]
struct PolitiqueDto {
    verrouillage_min: i16,
    apercus_defaut: String,
    postes_partages: bool,
    refuser_appareil_modifie_c2: bool,
    pause_eleves: String,
    presence_grace_familles_s: i16,
    presence_grace_personnels_s: i16,
}

impl From<PolitiqueMobile> for PolitiqueDto {
    fn from(p: PolitiqueMobile) -> Self {
        Self {
            verrouillage_min: p.verrouillage_min,
            apercus_defaut: p.apercus_defaut,
            postes_partages: p.postes_partages,
            refuser_appareil_modifie_c2: p.refuser_appareil_modifie_c2,
            pause_eleves: p.pause_eleves,
            presence_grace_familles_s: p.presence_grace_familles_s,
            presence_grace_personnels_s: p.presence_grace_personnels_s,
        }
    }
}

async fn politique(State(s): State<AppState>, session: EntSession) -> Response {
    match s.ent.mob_politique(session.etablissement_id).await {
        Ok(p) => Json(PolitiqueDto::from(p)).into_response(),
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
