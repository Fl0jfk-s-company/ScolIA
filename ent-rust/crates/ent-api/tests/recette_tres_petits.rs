//! Lots « très petits » (14 AS0, 17 AN12, 20 C1, 13 D13, 45 CDI-280) contre le routeur réel (sans base : SKIP).

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use chrono::{Duration, Utc};
use harness::*;
use serde_json::json;
use Acteur::*;

macro_rules! monde_ou_skip {
    () => {
        match monde() {
            Some(m) => m,
            None => return eprintln!("SKIP : pas de base de test"),
        }
    };
}

#[test]
fn un_passage_se_saisit_apres_coup_avec_motif() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let dir = Some(m.jeton(Direction));
        let hier = domain_eleve::horloge::jour_paris() - Duration::days(1);
        let mut b = json!({"eleve_id": m.a.objets.eleve, "creneau": "midi", "jour": hier, "heure": "12:05", "motif": ""});
        let sans = m.appel("POST", "/vs/sorties/controle-apres-coup", dir, Some(&b)).await;
        assert_eq!(sans.statut, StatusCode::UNPROCESSABLE_ENTITY, "{}", sans.texte);
        b["motif"] = json!("Portail sans réseau");
        let famille = m.appel("POST", "/vs/sorties/controle-apres-coup", Some(m.jeton(Parent)), Some(&b)).await;
        assert_eq!(famille.statut, StatusCode::FORBIDDEN, "{}", famille.texte);
        let ok = m.appel("POST", "/vs/sorties/controle-apres-coup", dir, Some(&b)).await;
        assert_eq!(ok.statut, StatusCode::OK, "{}", ok.texte);
        assert!(ok.texte.contains("saisi après coup, passage à 12:05"), "{}", ok.texte);
        b["jour"] = json!(hier - Duration::days(30));
        let vieux = m.appel("POST", "/vs/sorties/controle-apres-coup", dir, Some(&b)).await;
        assert_eq!(vieux.statut, StatusCode::UNPROCESSABLE_ENTITY, "{}", vieux.texte);
    });
}

#[test]
fn les_horaires_paraissent_sur_l_ecran_du_hall() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let dir = Some(m.jeton(Direction));
        let ecran = json!({"libelle": "Hall", "emplacement": "Entrée", "heure_debut": "00:00", "heure_fin": "23:59"});
        let cree = m.appel("POST", "/publications/ecrans", dir, Some(&ecran)).await;
        assert!(cree.est_succes(), "{}", cree.texte);
        let id = cree.json["ecran"]["id"].as_str().expect("id").to_string();
        let jeton = cree.json["jeton"].as_str().expect("jeton").to_string();
        let h = json!({"horaires": "Lundi au vendredi, 7h30 à 18h"});
        let chemin = format!("/publications/ecrans/{id}/horaires");
        let prof = m.appel("POST", &chemin, Some(m.jeton(Prof)), Some(&h)).await;
        assert_eq!(prof.statut, StatusCode::FORBIDDEN, "{}", prof.texte);
        let ok = m.appel("POST", &chemin, dir, Some(&h)).await;
        assert!(ok.est_succes(), "{}", ok.texte);
        let flux = m.appel("POST", "/affichage/flux", None, Some(&json!({"jeton": jeton}))).await;
        assert!(flux.texte.contains("7h30 à 18h"), "{} {}", flux.statut, flux.texte);
    });
}

#[test]
fn la_reprise_du_cahier_et_le_report_sont_reserves() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let dir = Some(m.jeton(Direction));
        let etat = m.appel("GET", "/cahier/reprise", dir, None).await;
        assert!(etat.est_succes(), "{}", etat.texte);
        let inconnu = format!("/cahier/reprise/{}/classer", m.a.objets.eleve);
        let classe = m.appel("POST", &inconnu, dir, None).await;
        assert_eq!(classe.statut, StatusCode::NOT_FOUND, "{}", classe.texte);
        let prof = m.appel("POST", &inconnu, Some(m.jeton(Prof)), None).await;
        assert_eq!(prof.statut, StatusCode::FORBIDDEN, "{}", prof.texte);
        let jour = domain_eleve::horloge::jour_paris();
        let report = format!("/discipline/report-saisie/csv?du={}&au={}", jour - Duration::days(7), jour);
        let csv = m.appel("GET", &report, dir, None).await;
        assert!(csv.est_succes() && csv.texte.starts_with("Date;"), "{} {}", csv.statut, csv.texte);
        let parent = m.appel("GET", &report, Some(m.jeton(Parent)), None).await;
        assert_eq!(parent.statut, StatusCode::FORBIDDEN, "{}", parent.texte);
    });
}

#[test]
fn les_veilles_du_cdi_passent_sur_une_base_sans_serie() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let n = m.ent.cdi_series_hors_cours_signaler_a(m.a.objets.etab, Utc::now()).await;
        assert_eq!(n.expect("passe"), 0);
    });
}
