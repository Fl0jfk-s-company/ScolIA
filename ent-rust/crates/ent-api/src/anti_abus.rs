//! Limitation de débit des routes d'authentification **publiques**.
//!
//! Une couche unique, appliquée à l'application entière, ne s'intéresse qu'aux
//! gabarits listés dans [`regle`] (via `MatchedPath`). Pour chacune :
//! - un seau par **IP cliente fiable** (voir `client_ip`), ignoré si l'IP est
//!   inconnue (hors serveur réel) ;
//! - éventuellement un seau par **identifiant normalisé** lu dans le corps JSON
//!   (e-mail en minuscules, ou jeton) — jamais sur la connexion ni le démarrage
//!   passkey : un tiers pourrait sinon épuiser le seau de sa victime et lui
//!   interdire de se connecter (le verrou de connexion par (compte, IP) et le
//!   ralentissement par compte couvrent ces cas).
//!
//! Dépassement : `429 Too Many Requests` + `Retry-After`, message neutre
//! identique pour toutes les routes (aucune information sur l'existence du
//! compte). Les quotas sont des seaux à jetons en base (partagés entre
//! instances), configurables par variables d'environnement :
//! `ENT_RATE_<ROUTE>_IP` et `ENT_RATE_<ROUTE>_ID`, au format `max/secondes`
//! (`off` pour désactiver ce seau) ; `ENT_RATE_LIMIT=off` coupe tout.

use crate::client_ip::ClientIp;
use crate::AppState;
use axum::body::{to_bytes, Body};
use axum::extract::{MatchedPath, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use ent_db::{Decision, Quota};

/// Corps JSON lu au plus pour extraire l'identifiant (les corps d'authentification
/// sont minuscules ; au-delà, la requête est refusée avant le handler).
const CORPS_MAX: usize = 64 * 1024;

pub const MESSAGE_LIMITE: &str = "Trop de requêtes — réessayez plus tard.";

/// Règle d'une route : nom (variables d'environnement), quotas par défaut,
/// champ JSON servant d'identifiant.
pub struct Regle {
    pub nom: &'static str,
    pub ip: Option<Quota>,
    pub id: Option<Quota>,
    pub champ_id: Option<&'static str>,
}

/// Règle applicable à un gabarit de route, `None` si non limitée.
pub fn regle(gabarit: &str) -> Option<Regle> {
    let r = |nom, ip, id, champ_id| Regle {
        nom,
        ip,
        id,
        champ_id,
    };
    Some(match gabarit {
        // Connexion : le plafond par IP protège le CPU (Argon2) ; pas de seau par
        // compte (déni de service d'une victime), voir verrou (compte, IP).
        "/auth/login" => r("LOGIN", Some(Quota::new(120, 60)), None, None),
        "/auth/forgot-password" => r(
            "FORGOT_PASSWORD",
            Some(Quota::new(10, 900)),
            Some(Quota::new(3, 3600)),
            Some("email"),
        ),
        // Lien d'embauche (socle 49) : jeton de 256 bits dans le corps, seau par IP et par jeton.
        "/public/rh/embauche/consulter" => r(
            "EMBAUCHE_CONSULTER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("jeton"),
        ),
        "/public/rh/embauche/repondre" => r(
            "EMBAUCHE_REPONDRE",
            Some(Quota::new(10, 900)),
            Some(Quota::new(5, 900)),
            Some("jeton"),
        ),
        // Lien public d'une séance à places (socle 19) : lecture sans donnée personnelle ; jeton de 256 bits dans le corps.
        // Pas de seau par jeton : une adresse affichée sur le site de l'école se bloquerait pour tout le monde.
        "/public/seances/consulter" => r("SEANCE_PUBLIQUE", Some(Quota::new(300, 900)), None, None),
        // Désabonnement en un clic : les messageries appellent depuis quelques adresses partagées, d'où un seau par IP large.
        "/notifications/desabonnement/{etablissement_id}/{jeton}" => {
            r("DESABONNEMENT", Some(Quota::new(300, 900)), None, None)
        }
        // Page publique des mentions légales : lecture sans donnée personnelle de tiers, plafonnée par IP.
        "/public/mentions" => r("MENTIONS", Some(Quota::new(120, 60)), None, None),
        "/auth/reset-password" => r(
            "RESET_PASSWORD",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        // Lettre d'activation (MSE-286) : une classe entière partage la même adresse IP pendant une séance ; les essais sont en plus
        // comptés en base, par lettre.
        "/activation/lettre" => r(
            "ACTIVATION_LETTRE",
            Some(Quota::new(200, 900)),
            Some(Quota::new(10, 900)),
            Some("code"),
        ),
        "/activation/lettre/confirmer" => r(
            "ACTIVATION_LETTRE_CONFIRMER",
            Some(Quota::new(200, 900)),
            Some(Quota::new(10, 900)),
            Some("code"),
        ),
        // Récupération de passkey (D-018) : demande = envoi d'e-mail (seau par IP
        // et par e-mail, strict) ; les jetons portent 256 bits, seau par IP/jeton.
        "/auth/passkey/recuperation" => r(
            "PASSKEY_RECUP",
            Some(Quota::new(5, 900)),
            Some(Quota::new(2, 3600)),
            Some("email"),
        ),
        "/auth/passkey/recuperation/confirmer" => r(
            "PASSKEY_RECUP_CONFIRMER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        "/auth/passkey/recuperation/annuler" => r(
            "PASSKEY_RECUP_ANNULER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        "/auth/passkey/recuperation/finaliser" => r(
            "PASSKEY_RECUP_FINALISER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        // Changement d'e-mail (RF-01) : jetons de 256 bits, seau par IP et par jeton.
        "/auth/email/confirmer" => r(
            "EMAIL_CONFIRMER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        "/auth/email/annuler" => r(
            "EMAIL_ANNULER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        // Lien personnel de signature d'une convention de stage : jeton de 256 bits, seau par IP ; le code est en
        // plus plafonné en base (envois par heure, essais par code).
        "/signature-stage/{jeton}" | "/signature-stage/{jeton}/pdf" => {
            r("STAGE_LIEN_LIRE", Some(Quota::new(60, 300)), None, None)
        }
        "/signature-stage/{jeton}/code" => r("STAGE_LIEN_CODE", Some(Quota::new(10, 900)), None, None),
        "/signature-stage/{jeton}/signature" => {
            r("STAGE_LIEN_SIGNER", Some(Quota::new(30, 900)), None, None)
        }
        "/signature-stage/{jeton}/papier" => r("STAGE_LIEN_PAPIER", Some(Quota::new(10, 900)), None, None),
        "/suivi-stage/{jeton}" => r("STAGE_SUIVI_LIRE", Some(Quota::new(60, 300)), None, None),
        "/suivi-stage/{jeton}/attestation" | "/suivi-stage/{jeton}/attestation/pdf" => {
            r("STAGE_ATTESTATION_LIRE", Some(Quota::new(60, 300)), None, None)
        }
        "/suivi-stage/{jeton}/attestation/code" => r("STAGE_ATTESTATION_CODE", Some(Quota::new(10, 900)), None, None),
        "/suivi-stage/{jeton}/attestation/signature" => {
            r("STAGE_ATTESTATION_SIGNER", Some(Quota::new(30, 900)), None, None)
        }
        "/suivi-stage/{jeton}/signalements" | "/suivi-stage/{jeton}/evaluation" => {
            r("STAGE_SUIVI_ECRIRE", Some(Quota::new(30, 900)), None, None)
        }
        "/auth/passkey/login/start" => {
            r("PASSKEY_LOGIN_START", Some(Quota::new(30, 300)), None, None)
        }
        "/auth/passkey/login/finish" => r(
            "PASSKEY_LOGIN_FINISH",
            Some(Quota::new(60, 300)),
            None,
            None,
        ),
        // Préinscription (S2-3, D-014) : la demande envoie un code par e-mail
        // (seau par IP et par e-mail, strict) ; la vérification est bornée par
        // demande (5 essais en base) et par IP ; invitation : jeton de 256 bits.
        "/preinscription/demarrer" => r(
            "PREINSCRIPTION_DEMARRER",
            Some(Quota::new(10, 900)),
            Some(Quota::new(3, 3600)),
            Some("email"),
        ),
        // Page publique d'inscription : lecture large ; la demande d'information écrit un contact (seau par IP et adresse).
        "/public/inscriptions" => r("INSCRIPTIONS_PUBLIQUES", Some(Quota::new(240, 900)), None, None),
        "/public/inscriptions/information" => r(
            "INSCRIPTIONS_INFORMATION",
            Some(Quota::new(20, 900)),
            Some(Quota::new(3, 3600)),
            Some("email"),
        ),
        // Dossier transmis : lien à 256 bits ; seau par IP (l'archive est coûteuse).
        "/public/transmission/consulter" | "/public/transmission/archive" => r(
            "DOSSIER_TRANSMIS",
            Some(Quota::new(30, 900)),
            None,
            None,
        ),
        // Avis externe : le lien porte 256 bits ; seau par IP et par lien.
        "/public/avis-externe/consulter" | "/public/avis-externe/repondre" => r(
            "AVIS_EXTERNE",
            Some(Quota::new(60, 900)),
            Some(Quota::new(20, 900)),
            Some("id"),
        ),
        // Dépôt d'une demande de droit **sans compte** (socle 27, RGP-142) : route publique. Le seau par
        // IP est strict (une personne dépose une demande, pas cinquante) ; le seau par `contact` empêche
        // d'inonder le guichet sous un même courriel. La réponse étant invariable (R-RG42), rien ne
        // s'énumère ici — la limite protège le guichet, pas un secret.
        "/rgpd/demandes/sans-compte" => r(
            "RGPD_DEMANDE_SANS_COMPTE",
            Some(Quota::new(5, 900)),
            Some(Quota::new(3, 3600)),
            Some("contact"),
        ),
        "/preinscription/verifier" => r(
            "PREINSCRIPTION_VERIFIER",
            Some(Quota::new(30, 900)),
            Some(Quota::new(10, 900)),
            Some("demande_id"),
        ),
        // Espace famille à jeton (I0, §2.2 pt 12) : mêmes plafonds par IP pour toutes
        // les routes à jeton (un seul seau) ; la délivrance d'un jeton par session est
        // plus stricte. Le jeton porte 256 bits : pas de seau par identifiant.
        "/preinscription/session" => r(
            "PREINSCRIPTION_SESSION",
            Some(Quota::new(20, 900)),
            None,
            None,
        ),
        "/preinscription/moi"
        | "/preinscription/adresses"
        | "/preinscription/dossiers"
        | "/preinscription/dossiers/{id}"
        | "/preinscription/dossiers/{id}/pieces/{code}"
        | "/preinscription/dossiers/{id}/pieces-attendues"
        | "/preinscription/dossiers/{id}/pieces/{code}/fichiers"
        | "/preinscription/dossiers/{id}/banque"
        | "/preinscription/dossiers/{id}/pieces/{code}/reutiliser"
        | "/preinscription/dossiers/{id}/accord"
        | "/preinscription/dossiers/{id}/mandat"
        | "/preinscription/dossiers/{id}/mandat/signer"
        | "/preinscription/demarches"
        | "/preinscription/demarches/{id}"
        | "/preinscription/dossiers/{id}/retirer"
        | "/preinscription/dossiers/{id}/desister" => r(
            "PREINSCRIPTION_FAMILLE",
            Some(Quota::new(120, 900)),
            None,
            None,
        ),
        // Rendez-vous d'inscription et portes ouvertes : lectures publiques larges ; la prise d'un créneau envoie
        // un courriel (seau par IP, et par adresse quand elle est saisie) ; les liens portent 256 bits.
        "/rdv-inscription/directions" | "/rdv-inscription/directions/{code}/creneaux" | "/portes-ouvertes" => r(
            "ACCUEIL_PUBLIC_LECTURE",
            Some(Quota::new(240, 900)),
            None,
            None,
        ),
        // Invitations à un événement : page sans compte. La réponse identifie un invité (prénom et nom) et
        // envoie un courriel : seau strict par IP et par adresse.
        "/invitation-evenement/{slug}" => r(
            "ACCUEIL_PUBLIC_LECTURE",
            Some(Quota::new(240, 900)),
            None,
            None,
        ),
        "/invitation-evenement/{slug}/lien/consulter" => r(
            "INVITATION_EVENEMENT_LIEN",
            Some(Quota::new(30, 900)),
            None,
            None,
        ),
        "/invitation-evenement/{slug}/lien/renvoyer" => r(
            "INVITATION_EVENEMENT_RENVOI",
            Some(Quota::new(10, 900)),
            Some(Quota::new(3, 3600)),
            Some("email"),
        ),
        "/invitation-evenement/{slug}/reponses" => r(
            "INVITATION_EVENEMENT",
            Some(Quota::new(20, 900)),
            Some(Quota::new(5, 3600)),
            Some("email"),
        ),
        "/offres-partenaires" | "/offres-partenaires/{slug}" => r(
            "ACCUEIL_PUBLIC_LECTURE",
            Some(Quota::new(240, 900)),
            None,
            None,
        ),
        "/preinscription/rendez-vous" => r("RDV_INSCRIPTION", Some(Quota::new(60, 900)), None, None),
        "/portes-ouvertes/inscriptions" => r(
            "PORTES_OUVERTES",
            Some(Quota::new(20, 900)),
            Some(Quota::new(3, 3600)),
            Some("email"),
        ),
        "/rdv-inscription/lien/consulter"
        | "/rdv-inscription/lien/annuler"
        | "/rdv-inscription/lien/deplacer"
        | "/rdv-inscription/lien/reconfirmer"
        | "/portes-ouvertes/lien/consulter"
        | "/portes-ouvertes/lien/annuler"
        | "/portes-ouvertes/lien/changer"
        | "/portes-ouvertes/lien/avis"
        | "/offres-partenaires-suivi" => r(
            "ACCUEIL_PUBLIC_LIEN",
            Some(Quota::new(60, 900)),
            Some(Quota::new(20, 900)),
            Some("jeton"),
        ),
        "/inscriptions/invitations/refuser" => r(
            "INVITATION_REFUSER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("jeton"),
        ),
        "/inscriptions/invitations/accepter" => r(
            "INVITATION_ACCEPTER",
            Some(Quota::new(20, 900)),
            Some(Quota::new(10, 900)),
            Some("jeton"),
        ),
        // Accords des responsables sans compte (socle 3, I4) : lien à usage unique + code à six chiffres ; le jeton
        // du lien est l'identifiant du seau, le code est de plus limité par demande (cinq essais, en base).
        "/accords/{id}/consulter" => r("ACCORD_CONSULTER", Some(Quota::new(30, 900)), Some(Quota::new(20, 900)), Some("jeton")),
        "/accords/{id}/code" => r("ACCORD_CODE", Some(Quota::new(10, 900)), Some(Quota::new(5, 900)), Some("jeton")),
        "/accords/{id}/repondre" => r("ACCORD_REPONDRE", Some(Quota::new(20, 900)), Some(Quota::new(10, 900)), Some("jeton")),
        "/orientation/lien/{id}/consulter" => r("ORIENTATION_LIEN_CONSULTER", Some(Quota::new(30, 900)), Some(Quota::new(20, 900)), Some("jeton")),
        "/orientation/lien/{id}/code" => r("ORIENTATION_LIEN_CODE", Some(Quota::new(10, 900)), Some(Quota::new(5, 900)), Some("jeton")),
        "/orientation/lien/{id}/fiche" => r("ORIENTATION_LIEN_FICHE", Some(Quota::new(40, 900)), Some(Quota::new(20, 900)), Some("jeton")),
        "/orientation/lien-externe/{id}/consulter" => r("ORI_LIEN_EXT_CONSULTER", Some(Quota::new(30, 900)), Some(Quota::new(20, 900)), Some("jeton")),
        "/orientation/lien-externe/{id}/intervenant" => r("ORI_LIEN_EXT_INTERVENANT", Some(Quota::new(20, 900)), Some(Quota::new(10, 900)), Some("jeton")),
        "/orientation/lien-externe/{id}/devenir" => r("ORI_LIEN_EXT_DEVENIR", Some(Quota::new(20, 900)), Some(Quota::new(10, 900)), Some("jeton")),
        "/examens/lien-ceremonie/{id}/consulter" => r("EXA_LIEN_CER_CONSULTER", Some(Quota::new(30, 900)), Some(Quota::new(20, 900)), Some("jeton")),
        "/examens/lien-ceremonie/{id}/code" => r("EXA_LIEN_CER_CODE", Some(Quota::new(10, 900)), Some(Quota::new(5, 900)), Some("jeton")),
        "/examens/lien-ceremonie/{id}/invitation" => r("EXA_LIEN_CER_INVITATION", Some(Quota::new(30, 900)), Some(Quota::new(20, 900)), Some("jeton")),
        "/examens/lien-ceremonie/{id}/reponse" => r("EXA_LIEN_CER_REPONSE", Some(Quota::new(20, 900)), Some(Quota::new(10, 900)), Some("jeton")),
        "/auth/oidc/{slug}/start" => r("OIDC_START", Some(Quota::new(30, 300)), None, None),
        "/auth/oidc/{slug}/lier" => r("OIDC_LIER", Some(Quota::new(30, 300)), None, None),
        "/auth/oidc/lier/terminer" => r("OIDC_LIER_FIN", Some(Quota::new(60, 60)), None, None),
        "/sso/publics" => r("OIDC_PUBLIC", Some(Quota::new(300, 60)), None, None),
        // Page de connexion et retour SSO : tout un établissement sort par une même IP (plafonds comme la connexion).
        "/auth/oidc/public" => r("OIDC_PUBLIC", Some(Quota::new(300, 60)), None, None),
        "/auth/oidc/complete" => r("OIDC_COMPLETE", Some(Quota::new(120, 60)), None, None),
        // Flux d'agenda à jeton : relus périodiquement, souvent par les mêmes serveurs de calendrier.
        "/cahier/c3/calendrier/{jeton}" => r("CDT_CALENDRIER", Some(Quota::new(600, 60)), None, None),
        "/edt/abonnements/flux/{jeton}" => r("EDT_FLUX", Some(Quota::new(600, 60)), None, None),
        "/edt/hall/{jeton}" => r("EDT_HALL", Some(Quota::new(600, 60)), None, None),
        "/agenda/abonnements/flux/{jeton}" => {
            r("AGENDA_FLUX", Some(Quota::new(600, 60)), None, None)
        }
        // Invitations du personnel : à la rentrée, toute une équipe accepte depuis la même IP.
        "/invitations/personnel/consulter" => r(
            "PERSONNEL_INVITATION_CONSULTER",
            Some(Quota::new(100, 900)),
            Some(Quota::new(20, 900)),
            Some("token"),
        ),
        "/invitations/personnel/accepter" => r(
            "PERSONNEL_INVITATION_ACCEPTER",
            Some(Quota::new(100, 900)),
            Some(Quota::new(10, 900)),
            Some("token"),
        ),
        // Vérification publique des documents (socle 7, D3) : un code de 60 bits ne se devine pas, mais la page est
        // publique ; seau par IP (le dépôt de fichier, plus lourd, est plus strict).
        // Invité de visio sans compte (socle 33) : lien et code, cinq essais en base ; plafond par IP en plus.
        "/visio/invitation/entrer" => r("VISIO_INVITE", Some(Quota::new(30, 300)), None, None),
        "/verifier/{code}" => r("VERIFIER_CODE", Some(Quota::new(30, 300)), None, None),
        "/verifier" => r("VERIFIER_DEPOT", Some(Quota::new(10, 300)), None, None),
        // Maître d'apprentissage (socle 51, PBA9) : jeton de 256 bits dans l'adresse ; seau par IP.
        "/apprentissage/maitre/{jeton}" => r("MAITRE_ACCUEIL", Some(Quota::new(60, 300)), None, None),
        "/apprentissage/maitre/{jeton}/assiduite" => r("MAITRE_ASSIDUITE", Some(Quota::new(60, 300)), None, None),
        "/apprentissage/maitre/{jeton}/informations" => r("MAITRE_INFORMATIONS", Some(Quota::new(60, 300)), None, None),
        "/apprentissage/maitre/{jeton}/attestations" => r("MAITRE_ATTESTATION", Some(Quota::new(10, 300)), None, None),
        "/apprentissage/maitre/{jeton}/livret" => r("MAITRE_LIVRET", Some(Quota::new(60, 300)), None, None),
        "/apprentissage/maitre/{jeton}/visites" => r("MAITRE_VISITES", Some(Quota::new(60, 300)), None, None),
        "/apprentissage/maitre/{jeton}/visites/{id}/confirmer" => r("MAITRE_VISITE_CONFIRMER", Some(Quota::new(30, 300)), None, None),
        "/apprentissage/maitre/{jeton}/entretiens" => r("MAITRE_ENTRETIENS", Some(Quota::new(60, 300)), None, None),
        "/apprentissage/maitre/{jeton}/entretiens/{id}/signer" => r("MAITRE_ENTRETIEN_SIGNER", Some(Quota::new(30, 300)), None, None),
        // Écran du hall (socle 17, AN12) : relu chaque minute par quelques appareils, souvent derrière une même IP.
        "/affichage/flux" => r("ECRAN_HALL", Some(Quota::new(300, 900)), None, None),
        _ => return None,
    })
}

fn desactive() -> bool {
    matches!(
        std::env::var("ENT_RATE_LIMIT")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "off" | "0" | "false" | "non"
    )
}

fn reponse_limite(retry_after_secs: u64) -> Response {
    let mut res = Response::new(Body::from(MESSAGE_LIMITE));
    *res.status_mut() = StatusCode::TOO_MANY_REQUESTS;
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    if let Ok(v) = HeaderValue::from_str(&retry_after_secs.to_string()) {
        h.insert(header::RETRY_AFTER, v);
    }
    res
}

/// Identifiant tel qu'il compte dans le seau : un `contact` est **normalisé** comme le fait le service du guichet.
pub fn identifiant_limite(champ: &str, id: &str) -> String {
    if champ == "contact" {
        ent_db::droits_demandes::normaliser_contact(id)
    } else if champ == "code" {
        // Le code d'une lettre s'écrit avec ou sans tirets : un seul seau.
        ent_types::activation_lettre::code_lettre_propre(id).unwrap_or_else(|| id.trim().to_uppercase())
    } else {
        id.to_string()
    }
}

/// Couche axum : contrôle les quotas avant le handler.
pub async fn limiter_debit(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let gabarit = match req.extensions().get::<MatchedPath>() {
        Some(m) => m.as_str().to_string(),
        None => return next.run(req).await,
    };
    let Some(regle) = regle(&gabarit) else {
        return next.run(req).await;
    };
    if desactive() {
        return next.run(req).await;
    }
    let quota_ip = Quota::depuis_env(&format!("ENT_RATE_{}_IP", regle.nom), regle.ip);
    let quota_id = Quota::depuis_env(&format!("ENT_RATE_{}_ID", regle.nom), regle.id);
    let route = regle.nom.to_ascii_lowercase();
    let limiteur = state.ent.limiteur_debit();

    let (parts, body) = req.into_parts();
    let ip = ClientIp::depuis_parts(&parts);

    if let (Some(q), Some(ip)) = (quota_ip, ip.as_deref()) {
        if let Decision::Limite { retry_after_secs } = limiteur.verifier(&route, "ip", ip, q).await
        {
            return reponse_limite(retry_after_secs);
        }
    }

    // Seau par identifiant : lecture bornée du corps JSON, puis corps rétabli.
    let mut body = body;
    if let (Some(q), Some(champ)) = (quota_id, regle.champ_id) {
        let octets = match to_bytes(body, CORPS_MAX).await {
            Ok(b) => b,
            Err(_) => {
                let mut res = Response::new(Body::from("Requête trop volumineuse."));
                *res.status_mut() = StatusCode::PAYLOAD_TOO_LARGE;
                return res;
            }
        };
        let identifiant = serde_json::from_slice::<serde_json::Value>(&octets)
            .ok()
            .and_then(|v| v.get(champ).and_then(|c| c.as_str().map(str::to_string)));
        body = Body::from(octets);
        if let Some(id) = identifiant.filter(|s| !s.trim().is_empty()) {
            // Pf2 (socle 27) : le seau d'un contact porte sur le contact **normalisé**, comme le service
            // (casse, espaces, étiquette « +xxx » d'un courriel, « +33 » d'un numéro) : changer l'écriture
            // d'un même contact ne contourne plus le plafond.
            let id = identifiant_limite(champ, &id);
            if let Decision::Limite { retry_after_secs } =
                limiteur.verifier(&route, "id", &id, q).await
            {
                return reponse_limite(retry_after_secs);
            }
        }
    }

    next.run(Request::from_parts(parts, body)).await
}

#[cfg(test)]
mod tests_pf2 {
    use super::{identifiant_limite, regle};

    /// Les routes publiques sans session ont un plafond par IP ; une route ordinaire n'en reçoit pas.
    #[test]
    fn routes_publiques_limitees() {
        for g in [
            "/cahier/c3/calendrier/{jeton}",
            "/edt/abonnements/flux/{jeton}",
            "/edt/hall/{jeton}",
            "/agenda/abonnements/flux/{jeton}",
            "/invitations/personnel/consulter",
            "/invitations/personnel/accepter",
            "/visio/invitation/entrer",
            "/auth/oidc/complete",
            "/auth/oidc/public",
        ] {
            assert!(regle(g).is_some_and(|r| r.ip.is_some()), "{g}");
        }
        assert!(regle("/auth/oidc/providers").is_none());
    }

    /// Pf2 : changer la casse, les espaces, l'étiquette « +xxx » ou l'écriture d'un numéro ne change pas le seau.
    #[test]
    fn le_seau_d_un_contact_porte_sur_le_contact_normalise() {
        let a = identifiant_limite("contact", "Marie.Durand@Exemple.fr");
        for v in [" marie.durand@exemple.fr ", "marie.durand+rgpd@exemple.fr", "MARIE.DURAND+x@EXEMPLE.FR"] {
            assert_eq!(identifiant_limite("contact", v), a, "{v}");
        }
        assert_eq!(identifiant_limite("contact", "+33 6 12 34 56 78"), identifiant_limite("contact", "06.12.34.56.78"));
        // Les autres champs ne sont pas touchés.
        assert_eq!(identifiant_limite("email", " A@B.fr "), " A@B.fr ");
    }
}
