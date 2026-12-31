//! Socle 14, AS2, AS3 et AS5 : choix de la famille, suivi d'une sortie, restrictions, départ et carte, contre le
//! routeur réel (sans base : SKIP).

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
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
fn choix_suivi_restriction_et_depart() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let parent = Some(m.jeton(Parent));
        let vs = Some(m.jeton(Cpe));
        let dir = Some(m.jeton(Direction));
        let e = m.a.objets.eleve;
        let autre = m.a.objets.eleve_autre;

        // La famille lit les choix de son enfant, pas ceux d'un autre.
        let c = m.appel("GET", &format!("/eleves/{e}/sorties/choix"), parent, None).await;
        assert_eq!(c.statut, StatusCode::OK, "{}", c.texte);
        let c = m.appel("GET", &format!("/eleves/{autre}/sorties/choix"), parent, None).await;
        assert_eq!(c.statut, StatusCode::FORBIDDEN, "{}", c.texte);

        // Demande puis annulation par la famille ; une demande annulée ne se décide plus.
        let jour = domain_eleve::horloge::jour_paris() + chrono::Duration::days(3);
        let d = m
            .appel("POST", &format!("/eleves/{e}/sorties/demandes"), parent, Some(&json!({"jour": jour, "creneau": "midi", "motif": "Dentiste"})))
            .await;
        assert!(d.statut.is_success(), "{}", d.texte);
        let id = d.json["id"].as_str().expect("id").to_string();
        let a = m.appel("POST", &format!("/eleves/{autre}/sorties/demandes/{id}/annuler"), parent, None).await;
        assert_eq!(a.statut, StatusCode::NOT_FOUND, "{}", a.texte);
        let a = m.appel("POST", &format!("/eleves/{e}/sorties/demandes/{id}/annuler"), parent, None).await;
        assert_eq!(a.statut, StatusCode::NO_CONTENT, "{}", a.texte);
        let dec = m
            .appel("POST", &format!("/vs/sorties/demandes/{id}/decider"), vs, Some(&json!({"accepter": true})))
            .await;
        assert!(!dec.statut.is_success(), "{}", dec.texte);

        // Nécessité impérieuse : direction seulement ; départ puis retour.
        let corps = json!({"eleve_id": e, "creneau": "midi", "motif": "Urgence familiale", "appel_note": "Mère appelée"});
        let r = m.appel("POST", "/vs/sorties/imperieuse", vs, Some(&corps)).await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
        let r = m.appel("POST", "/vs/sorties/imperieuse", dir, Some(&corps)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let j = m.appel("GET", "/vs/sorties/jour", vs, None).await;
        let id = j.json[0]["id"].as_str().expect("sortie du jour").to_string();
        for (geste, attendu) in [("retour", StatusCode::UNPROCESSABLE_ENTITY), ("depart", StatusCode::NO_CONTENT), ("retour", StatusCode::NO_CONTENT)] {
            let r = m.appel("POST", &format!("/vs/sorties/demandes/{id}/{geste}"), vs, None).await;
            assert_eq!(r.statut, attendu, "{geste} : {}", r.texte);
        }

        // Une restriction l'emporte au portail, puis se lève.
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let restriction = json!({"eleve_id": e, "motif": "Décision du CPE", "du": aujourdhui - chrono::Duration::days(1), "au": aujourdhui + chrono::Duration::days(10)});
        let r = m.appel("POST", "/vs/sorties/restrictions", vs, Some(&restriction)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let ctrl = m.appel("POST", "/vs/sorties/controle", vs, Some(&json!({"eleve_id": e, "creneau": "midi"}))).await;
        assert!(ctrl.texte.contains("refusee") && ctrl.texte.contains("restreinte"), "{}", ctrl.texte);
        // Ni le départ d'une sortie déjà acceptée.
        let r = m.appel("POST", "/vs/sorties/imperieuse", dir, Some(&corps)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let j = m.appel("GET", "/vs/sorties/jour", vs, None).await;
        let bloquee = j.json.as_array().expect("sorties").iter().find(|s| s["sortie"] == false).expect("non partie")["id"]
            .as_str()
            .expect("id")
            .to_string();
        let r = m.appel("POST", &format!("/vs/sorties/demandes/{bloquee}/depart"), vs, None).await;
        assert_eq!(r.statut, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.texte);
        let liste = m.appel("GET", "/vs/sorties/restrictions", vs, None).await;
        let id = liste.json[0]["id"].as_str().expect("restriction").to_string();
        let r = m.appel("POST", &format!("/vs/sorties/restrictions/{id}/levee"), vs, None).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);

        // Départ sans autorisation : un professeur peut le signaler, pas une famille ; la famille est prévenue.
        let p = m.appel("POST", "/vs/sorties/parti", parent, Some(&json!({"eleve_id": e}))).await;
        assert_eq!(p.statut, StatusCode::FORBIDDEN, "{}", p.texte);
        let p = m.appel("POST", "/vs/sorties/parti", Some(m.jeton(Prof)), Some(&json!({"eleve_id": e, "note": "vu au portail"}))).await;
        assert_eq!(p.statut, StatusCode::CREATED, "{}", p.texte);
        assert!(m.appel("GET", "/notifications", parent, None).await.texte.contains("quitté"));

        // Carte inconnue : refus clair ; un professeur n'est pas au portail.
        let carte = json!({"numero": "ZZZ-0000", "creneau": "midi"});
        let r = m.appel("POST", "/vs/sorties/controle-carte", vs, Some(&carte)).await;
        assert_eq!(r.statut, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.texte);
        let r = m.appel("POST", "/vs/sorties/controle-carte", parent, Some(&carte)).await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
    });
}
