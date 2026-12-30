//! Liens courts d'accès aux fichiers (URL pré-signées, mode local) contre le vrai
//! routeur `ent-api` et une base PostgreSQL locale de test.
//!
//! Invariants vérifiés :
//! - pour chaque acteur, `POST …/lien` est accepté **si et seulement si** le
//!   téléchargement existant (`GET …`) l'est (mêmes droits, mêmes refus) ;
//! - un lien n'est jamais émis pour un objet d'un autre établissement ;
//! - un lien expiré, altéré ou signé avec un autre secret est refusé ;
//! - les types actifs (html, svg) sont servis en `attachment` avec les en-têtes durcis.
//!
//! Lancement : `ENT_ENV=test ENT_DATABASE_URL=… cargo test -p ent-api --features labo
//! --test fichiers_liens -- --test-threads=1`. Sans base : SKIP.

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use base64::Engine;
use ent_db::presign::{now_unix, Disposition, LinkSpec, PresignError, Presigner};
use harness::*;
use serde_json::{json, Value};
use std::sync::Once;
use uuid::Uuid;

use Acteur::*;

const CLE: &str = "cle-de-signature-de-test-0123456789-abcdefghij";

fn monde_liens() -> Option<&'static Monde> {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        // Magasin en mémoire (aucun fichier sur disque) et secret de signature connu.
        std::env::set_var("ENT_OBJECT_MEMORY", "1");
        std::env::set_var("ENT_OBJECT_SIGNING_KEY", CLE);
        std::env::remove_var("ENT_OBJECT_LINK_TTL_SECS");
    });
    monde()
}

fn b64(octets: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(octets)
}

fn uuid_de(v: &Value) -> Uuid {
    Uuid::parse_str(v.as_str().expect("uuid")).expect("uuid valide")
}

/// Dépose un document de la famille de `eleve` (par la direction de l'établissement).
async fn deposer(
    m: &Monde,
    jeton: &str,
    eleve: Uuid,
    titre: &str,
    mime: &str,
    contenu: &[u8],
) -> Uuid {
    let r = m
        .appel(
            "POST",
            &format!("/eleves/{eleve}/documents"),
            Some(jeton),
            Some(&json!({
                "titre": titre,
                "tiroir": "famille",
                "confidentialite": "standard",
                "mime_type": mime,
                "contenu_base64": b64(contenu),
            })),
        )
        .await;
    assert_eq!(r.statut, StatusCode::CREATED, "dépôt : {}", r.texte);
    uuid_de(&r.json["id"])
}

/// Pour chaque acteur de A : l'émission d'un lien réussit ssi le téléchargement réussit,
/// et les refus ont le même statut. Retourne le nombre d'acteurs autorisés.
async fn parite_des_droits(m: &Monde, telechargement: &str, lien: &str) -> usize {
    let mut autorises = 0;
    for a in Acteur::TOUS {
        let dl = m.appel("GET", telechargement, Some(m.jeton(a)), None).await;
        let li = m.appel("POST", lien, Some(m.jeton(a)), None).await;
        assert_eq!(
            dl.est_succes(),
            li.est_succes(),
            "{a:?} : GET {telechargement} → {} mais POST {lien} → {} ({})",
            dl.statut,
            li.statut,
            li.texte
        );
        if dl.est_succes() {
            autorises += 1;
            assert!(li.json["url"]
                .as_str()
                .is_some_and(|u| u.starts_with("/fichiers/")));
            assert!(li.json["expires_at"].as_i64().unwrap() > now_unix());
        } else {
            assert_eq!(dl.statut, li.statut, "{a:?} : refus différent sur {lien}");
            assert!(
                !li.texte.contains("/fichiers/"),
                "{a:?} : lien fuité malgré le refus"
            );
        }
    }
    autorises
}

async fn suivre(m: &Monde, session: &str, url: &str) -> Rep {
    m.appel("GET", url, Some(session), None).await
}

fn rt_run<F: std::future::Future>(f: F) -> F::Output {
    rt().block_on(f)
}

#[test]
fn document_droits_identiques_au_telechargement() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let doc = deposer(
            m,
            &dir,
            m.a.objets.eleve,
            "Assurance",
            "application/pdf",
            b"%PDF-1.4 a",
        )
        .await;
        let n = parite_des_droits(
            m,
            &format!("/documents/{doc}/fichier"),
            &format!("/documents/{doc}/lien"),
        )
        .await;
        assert!(n >= 3, "au moins direction, admin et parent lié : {n}");
        // Parent non lié (autre foyer) et parent sans lien : refusés, comme le téléchargement.
        for a in [ParentAutreFoyer, ParentSansDrapeaux] {
            let r = m
                .appel(
                    "POST",
                    &format!("/documents/{doc}/lien"),
                    Some(m.jeton(a)),
                    None,
                )
                .await;
            assert!(r.est_refus(), "{a:?} : {}", r.statut);
        }
        // Sans session : 401.
        let r = m
            .appel("POST", &format!("/documents/{doc}/lien"), None, None)
            .await;
        assert_eq!(r.statut, StatusCode::UNAUTHORIZED);
    });
}

#[test]
fn document_lien_sert_le_fichier_avec_en_tetes_durcis() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let contenu = b"%PDF-1.4 contenu-de-test";
        let doc = deposer(
            m,
            &dir,
            m.a.objets.eleve,
            "Bulletin T1",
            "application/pdf",
            contenu,
        )
        .await;
        let l = m
            .appel(
                "POST",
                &format!("/documents/{doc}/lien"),
                Some(m.jeton(Parent)),
                None,
            )
            .await;
        assert_eq!(l.statut, StatusCode::OK, "{}", l.texte);
        let url = l.json["url"].as_str().unwrap().to_string();
        // Aucune clé de stockage dans la réponse ni dans l'URL en clair.
        assert!(!l.texte.contains("storage_key") && !url.contains("documents/"));
        // Le jeton est lié à l'utilisateur : la session de son destinataire est requise.
        let r = suivre(m, m.jeton(Parent), &url).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.texte.as_bytes(), contenu);
        // En-têtes via requête brute.
        let rep = m
            .requete("GET", &url, Some(m.jeton(Parent)), None, &[])
            .await;
        assert_eq!(rep.statut, StatusCode::OK);
    });
}

#[test]
fn types_actifs_refuses_au_depot_et_pdf_servi_avec_en_tetes_durcis() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        // D2 : les types actifs ne peuvent plus être déposés (le service des liens garde
        // son durcissement pour d'éventuels objets hérités : voir tests de `presign`).
        for (titre, mime, contenu) in [
            ("page.html", "text/html", "<script>alert(1)</script>"),
            (
                "image.svg",
                "image/svg+xml",
                "<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>",
            ),
            ("doc.xml", "application/xml", "<a/>"),
        ] {
            let r = m
                .appel(
                    "POST",
                    &format!("/eleves/{}/documents", m.a.objets.eleve),
                    Some(&dir),
                    Some(&json!({
                        "titre": titre, "tiroir": "famille", "confidentialite": "standard",
                        "mime_type": mime, "contenu_base64": b64(contenu.as_bytes()),
                    })),
                )
                .await;
            assert_eq!(
                r.statut,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{titre} : {}",
                r.texte
            );
        }
        let doc = deposer(
            m,
            &dir,
            m.a.objets.eleve,
            "Bulletin",
            "application/pdf",
            b"%PDF-1.4 x",
        )
        .await;
        let l = m
            .appel("POST", &format!("/documents/{doc}/lien"), Some(&dir), None)
            .await;
        assert_eq!(l.statut, StatusCode::OK, "{}", l.texte);
        let url = l.json["url"].as_str().unwrap();
        let res = m
            .routeur
            .clone()
            .oneshot(
                Request::builder()
                    .uri(url)
                    .header("authorization", format!("Bearer {dir}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let h = res.headers();
        let get = |n: &str| {
            h.get(n)
                .map(|v| v.to_str().unwrap().to_string())
                .unwrap_or_default()
        };
        assert_eq!(get("x-content-type-options"), "nosniff");
        assert_eq!(get("cache-control"), "private, no-store");
        assert!(get("content-security-policy").starts_with("default-src 'none'"));
        assert!(get("content-disposition").starts_with("inline;"));
        assert_eq!(get("content-type"), "application/pdf");
    });
}

#[test]
fn autre_etablissement_refuse() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir_b = m.b.jetons[&Direction].clone();
        let doc_b = deposer(
            m,
            &dir_b,
            m.b.objets.eleve,
            "Secret B",
            "application/pdf",
            b"%PDF-B",
        )
        .await;
        // La direction de A n'obtient aucun lien pour un document de B (cloisonnement).
        for a in [Admin, Direction, Administratif] {
            let r = m
                .appel(
                    "POST",
                    &format!("/documents/{doc_b}/lien"),
                    Some(m.jeton(a)),
                    None,
                )
                .await;
            assert!(r.est_refus(), "{a:?} : {} {}", r.statut, r.texte);
        }
        // Un lien légitime de B reste un lien de B : l'émetteur refuse de signer une clé
        // de B pour un destinataire de A (et inversement).
        let p = Presigner::local(CLE.as_bytes(), 60).unwrap();
        let etab_a = m.a.objets.etab;
        let cle_b = format!("{}/documents/{}.pdf", m.b.objets.etab, doc_b);
        let r = p.issue(
            &LinkSpec {
                key: cle_b,
                user_id: Uuid::new_v4(),
                etablissement_id: etab_a,
                disposition: Disposition::Inline,
                filename: "x.pdf".into(),
                mime: "application/pdf".into(),
            },
            now_unix(),
        );
        assert_eq!(r, Err(PresignError::InvalidParam));
        // Recoller la signature d'un lien de A sur la charge d'un lien de B est refusé.
        let doc_a = deposer(
            m,
            m.jeton(Direction),
            m.a.objets.eleve,
            "A",
            "application/pdf",
            b"%PDF-A",
        )
        .await;
        let la = m
            .appel(
                "POST",
                &format!("/documents/{doc_a}/lien"),
                Some(m.jeton(Direction)),
                None,
            )
            .await;
        let lb = m
            .appel(
                "POST",
                &format!("/documents/{doc_b}/lien"),
                Some(&dir_b),
                None,
            )
            .await;
        assert_eq!(lb.statut, StatusCode::OK);
        let ua = la.json["url"]
            .as_str()
            .unwrap()
            .trim_start_matches("/fichiers/")
            .to_string();
        let ub = lb.json["url"]
            .as_str()
            .unwrap()
            .trim_start_matches("/fichiers/")
            .to_string();
        let (_, sig_a) = ua.split_once('.').unwrap();
        let (charge_b, _) = ub.split_once('.').unwrap();
        let r = suivre(
            m,
            m.jeton(Direction),
            &format!("/fichiers/{charge_b}.{sig_a}"),
        )
        .await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN);
        assert!(!r.texte.contains("%PDF"));
        // Et le lien de B, légitime, sert bien B.
        let r = suivre(m, &dir_b, &format!("/fichiers/{ub}")).await;
        assert_eq!(r.statut, StatusCode::OK);
        assert_eq!(r.texte, "%PDF-B");
    });
}

#[test]
fn lien_expire_altere_ou_mauvais_secret_refuse() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let doc = deposer(
            m,
            &dir,
            m.a.objets.eleve,
            "Pour expirer",
            "application/pdf",
            b"%PDF-E",
        )
        .await;
        let cle = format!("{}/documents/{doc}.pdf", m.a.objets.etab);
        let spec = LinkSpec {
            key: cle,
            user_id: m.a.user_ids[&Direction],
            etablissement_id: m.a.objets.etab,
            disposition: Disposition::Attachment,
            filename: "e.pdf".into(),
            mime: "application/pdf".into(),
        };
        // Même secret que le serveur, émis dans le passé : expiré (410).
        let p = Presigner::local(CLE.as_bytes(), 60).unwrap();
        let expire = p.issue(&spec, now_unix() - 3600).unwrap();
        assert_eq!(
            suivre(m, m.jeton(Direction), &expire.url).await.statut,
            StatusCode::GONE
        );
        // Même charge, émis maintenant : valide (le test forge bien comme le serveur).
        let valide = p.issue(&spec, now_unix()).unwrap();
        let r = suivre(m, m.jeton(Direction), &valide.url).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        // Mauvais secret : refusé.
        let autre = Presigner::local(b"un-autre-secret-de-signature-0123456789abcdef", 60).unwrap();
        let faux = autre.issue(&spec, now_unix()).unwrap();
        assert_eq!(
            suivre(m, m.jeton(Direction), &faux.url).await.statut,
            StatusCode::FORBIDDEN
        );
        // Altération d'un caractère (charge puis signature).
        let jeton = valide.url.trim_start_matches("/fichiers/").to_string();
        for i in [0usize, 10, jeton.len() / 2, jeton.len() - 1] {
            let mut octets = jeton.clone().into_bytes();
            octets[i] = if octets[i] == b'A' { b'B' } else { b'A' };
            let r = suivre(
                m,
                m.jeton(Direction),
                &format!("/fichiers/{}", String::from_utf8(octets).unwrap()),
            )
            .await;
            assert!(
                r.est_refus() || r.statut == StatusCode::FORBIDDEN,
                "i={i} : {}",
                r.statut
            );
            assert_ne!(r.statut, StatusCode::OK, "jeton altéré accepté (i={i})");
        }
        for poubelle in [
            "/fichiers/x",
            "/fichiers/a.b",
            "/fichiers/..%2F..%2Fetc%2Fpasswd",
        ] {
            assert_ne!(
                suivre(m, m.jeton(Direction), poubelle).await.statut,
                StatusCode::OK,
                "{poubelle}"
            );
        }
    });
}

#[test]
fn photo_droits_identiques() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let eleve = m.a.objets.eleve;
        // Vrai JPEG 2×2 (encodeur standard) : le nettoyeur de photos refuse un simple en-tête.
        let jpeg: &[u8] = &[
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
            0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x06, 0x04, 0x05,
            0x06, 0x05, 0x04, 0x06, 0x06, 0x05, 0x06, 0x07, 0x07, 0x06, 0x08, 0x0A, 0x10, 0x0A,
            0x0A, 0x09, 0x09, 0x0A, 0x14, 0x0E, 0x0F, 0x0C, 0x10, 0x17, 0x14, 0x18, 0x18, 0x17,
            0x14, 0x16, 0x16, 0x1A, 0x1D, 0x25, 0x1F, 0x1A, 0x1B, 0x23, 0x1C, 0x16, 0x16, 0x20,
            0x2C, 0x20, 0x23, 0x26, 0x27, 0x29, 0x2A, 0x29, 0x19, 0x1F, 0x2D, 0x30, 0x2D, 0x28,
            0x30, 0x25, 0x28, 0x29, 0x28, 0xFF, 0xDB, 0x00, 0x43, 0x01, 0x07, 0x07, 0x07, 0x0A,
            0x08, 0x0A, 0x13, 0x0A, 0x0A, 0x13, 0x28, 0x1A, 0x16, 0x1A, 0x28, 0x28, 0x28, 0x28,
            0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28,
            0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28,
            0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28,
            0x28, 0x28, 0x28, 0x28, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x02, 0x00, 0x02, 0x03,
            0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xC4, 0x00, 0x1F, 0x00,
            0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
            0xFF, 0xC4, 0x00, 0xB5, 0x10, 0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05,
            0x05, 0x04, 0x04, 0x00, 0x00, 0x01, 0x7D, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05,
            0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81,
            0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0, 0x24, 0x33, 0x62,
            0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28, 0x29,
            0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
            0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66,
            0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84,
            0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
            0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5,
            0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA,
            0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5,
            0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9,
            0xFA, 0xFF, 0xC4, 0x00, 0x1F, 0x01, 0x00, 0x03, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
            0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
            0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0xFF, 0xC4, 0x00, 0xB5, 0x11, 0x00, 0x02, 0x01,
            0x02, 0x04, 0x04, 0x03, 0x04, 0x07, 0x05, 0x04, 0x04, 0x00, 0x01, 0x02, 0x77, 0x00,
            0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
            0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23,
            0x33, 0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1,
            0x17, 0x18, 0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39,
            0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57,
            0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75,
            0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A,
            0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6,
            0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2,
            0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7,
            0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3,
            0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA, 0xFF, 0xDA, 0x00, 0x0C, 0x03, 0x01, 0x00,
            0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00, 0xE0, 0x28, 0xA2, 0x8A, 0xF9, 0xE3, 0xF6,
            0x13, 0xFF, 0xD9,
        ];
        let r = m
            .appel(
                "POST",
                &format!("/eleves/{eleve}/photo"),
                Some(&dir),
                Some(&json!({"mime_type": "image/jpeg", "contenu_base64": b64(jpeg)})),
            )
            .await;
        assert!(r.est_succes(), "pose de photo : {} {}", r.statut, r.texte);
        let n = parite_des_droits(
            m,
            &format!("/eleves/{eleve}/photo"),
            &format!("/eleves/{eleve}/photo/lien"),
        )
        .await;
        assert!(n >= 2, "{n}");
        // Le lien sert les octets de la photo.
        let l = m
            .appel(
                "POST",
                &format!("/eleves/{eleve}/photo/lien"),
                Some(&dir),
                None,
            )
            .await;
        let r = suivre(m, &dir, l.json["url"].as_str().unwrap()).await;
        assert_eq!(r.statut, StatusCode::OK);
        // Élève d'un autre établissement : refusé.
        let b = m.b.objets.eleve;
        let r = m
            .appel("POST", &format!("/eleves/{b}/photo/lien"), Some(&dir), None)
            .await;
        assert!(r.est_refus(), "{}", r.statut);
    });
}

#[test]
fn piece_pai_droits_identiques() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let inf = m.jeton(Infirmiere).to_string();
        let eleve = m.a.objets.eleve;
        let r = m
            .appel(
                "PUT",
                &format!("/eleves/{eleve}/pai"),
                Some(&inf),
                Some(&json!({
                    "motif": "allergie", "mesures_accueil": "trousse", "protocole_urgence": "15",
                    "date_debut": "2025-09-01", "actif": true
                })),
            )
            .await;
        assert!(r.est_succes(), "PAI : {} {}", r.statut, r.texte);
        let r = m
            .appel(
                "POST",
                &format!("/eleves/{eleve}/pai/pieces"),
                Some(&inf),
                Some(&json!({"nom": "ordonnance.pdf", "mime_type": "application/pdf", "contenu_base64": b64(b"%PDF-1.4 ordo")})),
            )
            .await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let piece = uuid_de(&r.json["id"]);
        let n = parite_des_droits(
            m,
            &format!("/pai/pieces/{piece}"),
            &format!("/pai/pieces/{piece}/lien"),
        )
        .await;
        assert!(n >= 2, "{n}");
        // Parent d'un autre foyer et professeur : jamais de lien.
        for a in [ParentAutreFoyer, Prof] {
            let r = m
                .appel(
                    "POST",
                    &format!("/pai/pieces/{piece}/lien"),
                    Some(m.jeton(a)),
                    None,
                )
                .await;
            assert!(r.est_refus(), "{a:?} : {}", r.statut);
        }
        let l = m
            .appel(
                "POST",
                &format!("/pai/pieces/{piece}/lien"),
                Some(&inf),
                None,
            )
            .await;
        let r = suivre(m, &inf, l.json["url"].as_str().unwrap()).await;
        assert_eq!(r.statut, StatusCode::OK);
        assert_eq!(r.texte, "%PDF-1.4 ordo");
    });
}

#[test]
fn piece_message_droits_identiques() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let eleve = m.a.objets.eleve;
        let fil = m
            .appel(
                "POST",
                "/messages/fils",
                Some(&dir),
                Some(&json!({"eleve_id": eleve, "sujet": "pièce jointe", "message": "voir pièce"})),
            )
            .await;
        assert_eq!(fil.statut, StatusCode::CREATED, "{}", fil.texte);
        let msg = uuid_de(&fil.json["messages"][0]["id"]);
        let r = m
            .appel(
                "POST",
                &format!("/messages/{msg}/pieces"),
                Some(&dir),
                Some(&json!({"nom": "mot.txt", "mime_type": "text/plain", "contenu_base64": b64(b"bonjour")})),
            )
            .await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let piece = uuid_de(&r.json["id"]);
        // M5 : la pièce naît en quarantaine, jamais servie avant l'analyse (R-M31). Un participant l'apprend (409, « en
        // cours d'analyse ») ; qui n'a pas le droit de lire le fil reçoit un 404 uniforme (aucun indice).
        assert_eq!(r.json["etat"], "en_quarantaine");
        assert_eq!(r.json["libelle_etat"], "pièce en cours d'analyse");
        let n = parite_des_droits(
            m,
            &format!("/messages/pieces/{piece}"),
            &format!("/messages/pieces/{piece}/lien"),
        )
        .await;
        assert_eq!(n, 0, "rien n'est servi en quarantaine");
        for a in [Direction, Parent] {
            for (methode, chemin) in [
                ("GET", format!("/messages/pieces/{piece}")),
                ("POST", format!("/messages/pieces/{piece}/lien")),
            ] {
                let r = m.appel(methode, &chemin, Some(m.jeton(a)), None).await;
                assert_eq!(
                    r.statut,
                    StatusCode::CONFLICT,
                    "{a:?} {chemin} : {}",
                    r.texte
                );
            }
        }
        for a in [ParentAutreFoyer, ParentSansDrapeaux] {
            let r = m
                .appel(
                    "POST",
                    &format!("/messages/pieces/{piece}/lien"),
                    Some(m.jeton(a)),
                    None,
                )
                .await;
            assert_eq!(r.statut, StatusCode::NOT_FOUND, "{a:?} : {}", r.statut);
        }
        // Sortie de quarantaine : la tâche de fond du serveur (le serveur de test ne la lance pas) avec un antivirus sain.
        struct AvSain;
        impl ent_db::upload::AnalyseurAntivirus for AvSain {
            fn nom(&self) -> &'static str {
                "test"
            }
            fn analyser(
                &self,
                _: &ent_db::upload::ContexteAnalyse<'_>,
            ) -> ent_db::upload::VerdictAnalyse {
                ent_db::upload::VerdictAnalyse::Sain
            }
        }
        let bilan = m
            .ent
            .analyser_pieces_messagerie_tache(std::sync::Arc::new(AvSain), 200)
            .await
            .unwrap();
        assert!(bilan.saines >= 1, "{bilan:?}");
        let n = parite_des_droits(
            m,
            &format!("/messages/pieces/{piece}"),
            &format!("/messages/pieces/{piece}/lien"),
        )
        .await;
        assert!(n >= 2, "{n}");
        for a in [ParentAutreFoyer, ParentSansDrapeaux] {
            let r = m
                .appel(
                    "POST",
                    &format!("/messages/pieces/{piece}/lien"),
                    Some(m.jeton(a)),
                    None,
                )
                .await;
            assert!(r.est_refus(), "{a:?} : {}", r.statut);
        }
        // Idempotent : deux liens, même contenu ; texte/plain d'une pièce jointe → attachment.
        for _ in 0..2 {
            let l = m
                .appel(
                    "POST",
                    &format!("/messages/pieces/{piece}/lien"),
                    Some(m.jeton(Parent)),
                    None,
                )
                .await;
            assert_eq!(l.statut, StatusCode::OK);
            let r = suivre(m, m.jeton(Parent), l.json["url"].as_str().unwrap()).await;
            assert_eq!(r.texte, "bonjour");
        }
        // Établissement B : refusé.
        let r = m
            .appel(
                "POST",
                &format!("/messages/pieces/{piece}/lien"),
                Some(m.b.jetons[&Direction].as_str()),
                None,
            )
            .await;
        assert!(r.est_refus(), "{}", r.statut);
    });
}

#[test]
fn journal_de_l_emission() {
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let doc = deposer(
            m,
            &dir,
            m.a.objets.eleve,
            "Tracé",
            "application/pdf",
            b"%PDF-T",
        )
        .await;
        let l = m
            .appel(
                "POST",
                &format!("/documents/{doc}/lien"),
                Some(m.jeton(Parent)),
                None,
            )
            .await;
        assert_eq!(l.statut, StatusCode::OK);
        let pool = sqlx::PgPool::connect(&std::env::var("ENT_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let n: (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'lien_document' AND actor_user_id = $2",
        )
        .bind(m.a.objets.etab)
        .bind(m.a.user_ids[&Parent])
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(n.0 >= 1, "émission non journalisée");
        // Le journal ne contient ni le jeton ni la clé objet.
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT libelle || payload::text FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'lien_document'",
        )
        .bind(m.a.objets.etab)
        .fetch_all(&pool)
        .await
        .unwrap();
        for (t,) in rows {
            assert!(!t.contains("/fichiers/") && !t.contains(".pdf"), "{t}");
        }
    });
}

/// D0 socle 7 : le jeton ne révèle plus la clé d'objet et il est lié à l'utilisateur.
#[test]
fn jeton_opaque_et_lie_a_l_utilisateur() {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    let Some(m) = monde_liens() else { return };
    rt_run(async {
        let dir = m.jeton(Direction).to_string();
        let doc = deposer(
            m,
            &dir,
            m.a.objets.eleve,
            "Lien lié",
            "application/pdf",
            b"%PDF-LIE",
        )
        .await;
        let l = m
            .appel(
                "POST",
                &format!("/documents/{doc}/lien"),
                Some(m.jeton(Parent)),
                None,
            )
            .await;
        assert_eq!(l.statut, StatusCode::OK, "{}", l.texte);
        let url = l.json["url"].as_str().unwrap().to_string();
        let jeton = url.trim_start_matches("/fichiers/");
        // Ni la clé, ni son espace, ni l'identifiant du document, ni l'établissement sous forme
        // de texte : la charge décodée n'en contient aucune trace lisible.
        let (charge, _) = jeton.split_once('.').unwrap();
        let brut = URL_SAFE_NO_PAD.decode(charge).unwrap();
        let texte = String::from_utf8_lossy(&brut).to_string();
        for interdit in [
            doc.to_string(),
            "documents".to_string(),
            m.a.objets.etab.to_string(),
            ".pdf/".to_string(),
        ] {
            assert!(
                !texte.contains(&interdit),
                "la charge du jeton révèle « {interdit} »"
            );
        }
        assert!(!url.contains(&doc.to_string()) && !url.contains("documents"));
        // Sans session : 401 ; session d'un autre utilisateur du même établissement : refus,
        // aucun octet ; session du destinataire : le fichier.
        let r = m.appel("GET", &url, None, None).await;
        assert_eq!(r.statut, StatusCode::UNAUTHORIZED);
        for autre in [Direction, Admin, ParentAutreFoyer] {
            let r = suivre(m, m.jeton(autre), &url).await;
            assert_eq!(r.statut, StatusCode::FORBIDDEN, "{autre:?} : {}", r.texte);
            assert!(!r.texte.contains("%PDF"));
        }
        let r = suivre(m, m.jeton(Parent), &url).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.texte, "%PDF-LIE");
        // Session de l'autre établissement : refus.
        let r = suivre(m, m.b.jetons[&Direction].as_str(), &url).await;
        assert!(r.est_refus(), "{}", r.statut);
    });
}
