//! Socle 11, lot MB4c (partie sécurité, audit 2026-12-19, M1) : les **gestes sensibles** (★) faits depuis une appli
//! mobile exigent la **signature d'appareil** (`X-ScolIA-Signature`, `mobile_signature`) **avec présence du titulaire**
//! (`p=1`), vérifiée contre la clé de l'appareil lié à la session, et jamais rejouée.
//!
//! - Ne concerne que les sessions `mobile` ; le web (cookie, passkey) n'est pas touché.
//! - **Actif en production** ; en labo / dev / test / démo (`ENT_ENV` explicitement non productif) la garde est
//!   inactive, sauf `ENT_MOBILE_SIGNATURE=exiger` (pour la tester).
//! - Une session mobile sans appareil lié, une signature absente, invalide ou périmée, ou sans présence : `403`
//!   (`appareil.non_lie` / `presence.requise`), sans indice de la cause.
//! - Anti-rejeu : une signature déjà vue (même session) est refusée pendant toute la fenêtre de tolérance. Mémoire
//!   du processus : un redémarrage ou une autre instance ne la partage pas ; l'`Idempotency-Key` reste la défense
//!   de fond (limite connue, à reprendre avec un stockage partagé).

use crate::auth::SessionPreResolue;
use crate::enveloppe::avec_code;
use crate::mobile_signature::{
    analyser_en_tete, controler, message_signe, ErreurSignature, TOLERANCE_S,
};
use crate::AppState;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{Method, Response};
use axum::middleware::Next;
use ent_types::erreurs::CodeErreur;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Gabarits des gestes ★ (`*` = un segment). Écritures seulement : virements, validations comptables, mandats SEPA,
/// IBAN fournisseur, notes de frais, régie d'avances, arrêtés de période, validation d'inscription, clôture de campagne de bourses.
pub const GESTES_SENSIBLES: &[&str] = &[
    "/comptabilite/achats/lots/*/valider",
    "/comptabilite/achats/paiements/**",
    "/comptabilite/achats/demandes/*/valider",
    "/comptabilite/ecritures/valider",
    "/comptabilite/fournisseurs/iban/**",
    "/comptabilite/fournisseurs/*/iban",
    // Une fusion confirmée peut reprendre le compte bancaire du doublon ; elle se fait en une fois si le réglage est décoché.
    "/comptabilite/fournisseurs/fusions/**",
    "/comptabilite/fournisseurs/*/fusionner",
    "/comptabilite/achats/factures/*/bon-a-payer",
    "/comptabilite/notes-frais/*/valider",
    "/comptabilite/notes-frais/*/comptabiliser",
    "/comptabilite/notes-frais/*/regler",
    "/comptabilite/regies/depenses/*/valider",
    "/comptabilite/regies/depenses/*/regulariser",
    "/comptabilite/regies/*/avance",
    "/comptabilite/regies/*/reconstitution",
    "/comptabilite/regies/*/restitution",
    "/comptabilite/pieces/*/valider",
    "/comptabilite/exercices/*/cloturer",
    "/comptabilite/exercices/*/sceller",
    "/finances/factures/*/avoir",
    "/rh/salaries/*/iban",
    "/rh/iban-demandes",
    "/rh/iban-demandes/*/decision",
    "/paiements/mandats/**",
    // P7b : IBAN de remboursement déclaré, virement demandé sur un IBAN saisi, lots de virements sortants (préparer, soumettre,
    // valider, remettre, annuler).
    "/paiements/mes-ibans",
    "/paiements/mes-credits/*/remboursement-iban",
    "/paiements/lots-remboursement",
    "/paiements/lots-remboursement/**",
    "/finances/foyers/*/mode-paiement",
    "/finances/paiement-en-ligne",
    "/rgpd/demandes/*/effacement/validation",
    "/rgpd/conservation/lots/*/execution",
    "/rgpd/conservation/lots/*/validation",
    "/rgpd/fin-contrat/approbation",
    "/assiduite/mois/*/arreter",
    "/eva/v8/periodes/*/arreter",
    "/inscriptions/dossiers/*/valider",
    "/bourses/campagnes/*/cloture",
    "/paie/**",
];

fn gabarit_ok(gabarit: &str, chemin: &str) -> bool {
    let g: Vec<&str> = gabarit.trim_matches('/').split('/').collect();
    let c: Vec<&str> = chemin.trim_matches('/').split('/').collect();
    for (i, seg) in g.iter().enumerate() {
        if *seg == "**" {
            return c.len() > i;
        }
        match c.get(i) {
            Some(x) if *seg == "*" || seg == x => {}
            _ => return false,
        }
    }
    g.len() == c.len()
}

/// Pure : cette requête est-elle un geste ★ ?
pub fn est_geste_sensible(methode: &Method, chemin: &str) -> bool {
    matches!(
        *methode,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    ) && GESTES_SENSIBLES.iter().any(|g| gabarit_ok(g, chemin))
}

/// Pure : la garde est-elle active pour cet environnement ?
pub fn garde_active(env: Option<&str>, forcage: Option<&str>) -> bool {
    forcage.is_some_and(|f| f.trim().eq_ignore_ascii_case("exiger"))
        || !ent_auth::env_non_prod_from(env)
}

type Empreinte = (uuid::Uuid, i64, [u8; 32]);

fn vus() -> &'static Mutex<HashMap<Empreinte, i64>> {
    static V: OnceLock<Mutex<HashMap<Empreinte, i64>>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Clé d'anti-rejeu (audit PA-03) : la requête **signée** (instant et empreinte du message), jamais le texte de l'en-tête,
/// qui admet des variantes (espaces, ordre des champs) portant la même signature.
fn empreinte_rejeu(session: uuid::Uuid, instant: i64, message: &[u8]) -> Empreinte {
    let mut h = [0u8; 32];
    h.copy_from_slice(ring::digest::digest(&ring::digest::SHA256, message).as_ref());
    (session, instant, h)
}

/// Mémorise la requête signée ; `false` si elle a déjà été vue dans la fenêtre (rejeu).
fn premiere_fois(empreinte: Empreinte, maintenant: i64) -> bool {
    let mut v = vus().lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|_, t| maintenant - *t <= 2 * TOLERANCE_S);
    match v.entry(empreinte) {
        std::collections::hash_map::Entry::Occupied(_) => false,
        std::collections::hash_map::Entry::Vacant(e) => {
            e.insert(maintenant);
            true
        }
    }
}

pub async fn exiger_signature_gestes(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response<Body> {
    if !est_geste_sensible(req.method(), req.uri().path())
        || !garde_active(
            std::env::var("ENT_ENV").ok().as_deref(),
            std::env::var("ENT_MOBILE_SIGNATURE").ok().as_deref(),
        )
    {
        return next.run(req).await;
    }
    // Sans session résolue ou session web : la route répond seule (401 ou comportement web inchangé).
    let Some(info) = req
        .extensions()
        .get::<SessionPreResolue>()
        .map(|s| s.0.clone())
    else {
        return next.run(req).await;
    };
    if info.client != ent_db::ClientSession::Mobile {
        return next.run(req).await;
    }
    let refus = |c| avec_code(c, "Signature d'appareil refusée.");
    let Ok(Some(cle)) = state
        .ent
        .mob_cle_de_session(info.etablissement_id, info.session_id)
        .await
    else {
        return refus(CodeErreur::AppareilNonLie);
    };
    let (parts, body) = req.into_parts();
    let Some(signature) = parts
        .headers
        .get("x-scolia-signature")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
    else {
        return refus(CodeErreur::AppareilNonLie);
    };
    let Ok(octets): Result<Bytes, _> = axum::body::to_bytes(body, crate::max_body_bytes()).await
    else {
        return avec_code(
            CodeErreur::CorpsTropGros,
            "Le contenu envoyé est trop volumineux.",
        );
    };
    let chemin = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| parts.uri.path().to_string());
    let cle_idem = parts
        .headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok());
    let maintenant = (state.horloge)().timestamp();
    if let Err(e) = controler(
        &cle,
        parts.method.as_str(),
        &chemin,
        &octets,
        cle_idem,
        &signature,
        maintenant,
        true,
    ) {
        return refus(match e {
            ErreurSignature::PresenceRequise => CodeErreur::PresenceRequise,
            _ => CodeErreur::AppareilNonLie,
        });
    }
    let Ok(lue) = analyser_en_tete(&signature) else {
        return refus(CodeErreur::AppareilNonLie);
    };
    let message = message_signe(
        parts.method.as_str(),
        &chemin,
        &octets,
        cle_idem,
        lue.instant,
        lue.presence,
    );
    if !premiere_fois(
        empreinte_rejeu(info.session_id, lue.instant, &message),
        maintenant,
    ) {
        return refus(CodeErreur::AppareilNonLie);
    }
    next.run(Request::from_parts(parts, Body::from(octets)))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gestes_reconnus() {
        let p = Method::POST;
        assert!(est_geste_sensible(
            &p,
            "/comptabilite/achats/lots/abc/valider"
        ));
        assert!(est_geste_sensible(&p, "/paiements/mandats/abc/revocation"));
        assert!(est_geste_sensible(&p, "/paie/periodes/x/arreter"));
        assert!(!est_geste_sensible(&Method::GET, "/paiements/mandats/abc"));
        assert!(!est_geste_sensible(&p, "/messages"));
        assert!(!est_geste_sensible(
            &p,
            "/comptabilite/achats/lots/abc/autre"
        ));
    }

    #[test]
    fn garde_active_en_prod_seulement() {
        assert!(garde_active(None, None));
        assert!(garde_active(Some("prod"), None));
        assert!(!garde_active(Some("lab"), None));
        assert!(garde_active(Some("lab"), Some("exiger")));
    }

    #[test]
    fn rejeu_refuse() {
        let s = uuid::Uuid::new_v4();
        let e = empreinte_rejeu(s, 1000, b"message");
        assert!(premiere_fois(e, 1000));
        assert!(!premiere_fois(e, 1010));
        assert!(premiere_fois(e, 1000 + 2 * TOLERANCE_S + 1));
    }

    #[test]
    fn rejeu_refuse_meme_avec_en_tete_reecrit() {
        let a = analyser_en_tete("v1; t=1000; p=1; s=AQID").unwrap();
        let b = analyser_en_tete("v1;s=AQID;  p=1;t=1000").unwrap();
        let s = uuid::Uuid::new_v4();
        let empreinte = |e: &crate::mobile_signature::EnTeteSignature| {
            let m = message_signe("POST", "/paie/x", b"{}", None, e.instant, e.presence);
            empreinte_rejeu(s, e.instant, &m)
        };
        assert!(premiere_fois(empreinte(&a), 1000));
        assert!(!premiere_fois(empreinte(&b), 1001));
    }

    #[test]
    fn iban_et_bons_a_payer_sont_des_gestes() {
        for c in [
            "/comptabilite/fournisseurs/f1/iban",
            "/comptabilite/achats/factures/f1/bon-a-payer",
            "/comptabilite/notes-frais/x1/valider",
            "/comptabilite/notes-frais/x1/comptabiliser",
            "/comptabilite/notes-frais/x1/regler",
            "/comptabilite/regies/depenses/x1/valider",
            "/comptabilite/regies/depenses/x1/regulariser",
            "/comptabilite/regies/x1/avance",
            "/comptabilite/regies/x1/reconstitution",
            "/comptabilite/regies/x1/restitution",
            "/comptabilite/pieces/x1/valider",
            "/comptabilite/exercices/x1/cloturer",
            "/finances/factures/f1/avoir",
            "/rh/salaries/s1/iban",
            "/rh/iban-demandes",
            "/rh/iban-demandes/d1/decision",
            "/paiements/mes-ibans",
            "/paiements/mes-credits/c1/remboursement-iban",
            "/paiements/lots-remboursement",
            "/paiements/lots-remboursement/l1/validation",
            "/paiements/lots-remboursement/l1/annulation",
        ] {
            assert!(est_geste_sensible(&Method::POST, c), "{c}");
        }
    }

    /// Chaque gabarit désigne au moins une route déclarée (une faute de chemin laisserait le geste sans garde).
    #[test]
    fn chaque_gabarit_correspond_a_une_route() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut routes = Vec::new();
        for f in std::fs::read_dir(src).unwrap() {
            let p = f.unwrap().path();
            if p.extension().is_some_and(|e| e == "rs") && !p.ends_with("mobile_gestes.rs") {
                let texte = std::fs::read_to_string(p).unwrap();
                routes.extend(
                    texte
                        .split('"')
                        .filter(|s| s.starts_with('/') && !s.contains(char::is_whitespace))
                        .map(str::to_owned),
                );
            }
        }
        for g in GESTES_SENSIBLES {
            assert!(
                routes.iter().any(|r| gabarit_ok(g, r)),
                "aucune route pour {g}"
            );
        }
    }
}
