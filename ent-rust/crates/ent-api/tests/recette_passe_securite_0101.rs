//! Passe de sécurité du 1er janvier 2027 : un élève à confidentialité renforcée reste absent, pour qui ne voit pas sa
//! fiche, des contacts relais et des demandes de changement de classe.

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use harness::*;
use serde_json::json;

#[test]
fn eleve_protege_absent_des_relais_et_des_demandes_de_classe() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let secretariat = m.jeton(Acteur::Administratif);
        let parent = m.jeton(Acteur::Parent);
        let eleve = m.a.objets.eleve;

        // Avant la mesure, le secrétariat gère les deux.
        let relais = format!("/dossier/eleves/{eleve}/relais");
        let corps = json!({ "nom": "Voisine de confiance", "telephone": "0600000000" });
        let r = m.appel("POST", &relais, Some(secretariat), Some(&corps)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("GET", &relais, Some(secretariat), None).await;
        let relais_id = r.json[0]["id"].as_str().expect("relais listé").to_string();
        let demande = json!({ "eleve_id": eleve, "nature": "classe", "motif": "Motif familial" });
        let r = m.appel("POST", "/structure/demandes", Some(parent), Some(&demande)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("GET", "/structure/demandes", Some(secretariat), None).await;
        assert!(r.texte.contains(&eleve.to_string()), "{} {}", r.statut, r.texte);
        let demande_id = r.json.as_array().unwrap().iter().find(|d| d["eleve_id"] == json!(eleve)).unwrap()["id"]
            .as_str().unwrap().to_string();

        let mesure = format!("/eleves/{eleve}/confidentialite");
        let r = m.appel("POST", &mesure, Some(dir), Some(&json!({ "motif": "Protection" }))).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);

        assert_eq!(m.appel("GET", &relais, Some(secretariat), None).await.statut, StatusCode::NOT_FOUND);
        assert_eq!(m.appel("POST", &relais, Some(secretariat), Some(&corps)).await.statut, StatusCode::NOT_FOUND);
        let retrait = format!("{relais}/{relais_id}");
        assert_eq!(m.appel("DELETE", &retrait, Some(secretariat), None).await.statut, StatusCode::NOT_FOUND);
        let r = m.appel("GET", "/structure/demandes", Some(secretariat), None).await;
        assert!(r.statut.is_success() && !r.texte.contains(&eleve.to_string()), "{} {}", r.statut, r.texte);
        let contexte = format!("/structure/demandes/contexte?eleve_id={eleve}");
        assert_eq!(m.appel("GET", &contexte, Some(secretariat), None).await.statut, StatusCode::NOT_FOUND);
        let decision = format!("/structure/demandes/{demande_id}/decision");
        let refus = json!({ "decision": "refuser", "motif": "Classe complète" });
        assert_eq!(m.appel("POST", &decision, Some(secretariat), Some(&refus)).await.statut, StatusCode::NOT_FOUND);

        // La direction, elle, voit toujours la demande et le relais.
        let r = m.appel("GET", "/structure/demandes", Some(dir), None).await;
        assert!(r.texte.contains(&eleve.to_string()), "{}", r.texte);
        assert_eq!(m.appel("GET", &relais, Some(dir), None).await.statut, StatusCode::OK);
    });
}
