//! Socle 14, AS10 : avis aux personnels, signal d'un témoin, décisions, contre le routeur réel (sans base : SKIP).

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
fn signal_alerte_avis_et_decisions() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let dir = Some(m.jeton(Direction));
        let signal = json!({"kind": "intrusion", "lieu": "Cour nord"});
        let famille = m
            .appel(
                "POST",
                "/accueil/alerte/signalements",
                Some(m.jeton(Parent)),
                Some(&signal),
            )
            .await;
        assert_eq!(famille.statut, StatusCode::FORBIDDEN, "{}", famille.texte);
        let vu = m
            .appel(
                "POST",
                "/accueil/alerte/signalements",
                Some(m.jeton(Prof)),
                Some(&signal),
            )
            .await;
        assert_eq!(vu.statut, StatusCode::CREATED, "{}", vu.texte);
        let prof_liste = m
            .appel(
                "GET",
                "/accueil/alerte/signalements",
                Some(m.jeton(Prof)),
                None,
            )
            .await;
        assert_eq!(
            prof_liste.statut,
            StatusCode::FORBIDDEN,
            "{}",
            prof_liste.texte
        );
        let liste = m
            .appel("GET", "/accueil/alerte/signalements", dir, None)
            .await;
        assert!(liste.texte.contains("Cour nord"), "{}", liste.texte);
        let id = liste.json[0]["id"].as_str().expect("id").to_string();
        let traite = m
            .appel(
                "POST",
                &format!("/accueil/alerte/signalements/{id}/traiter"),
                dir,
                None,
            )
            .await;
        assert_eq!(traite.statut, StatusCode::NO_CONTENT, "{}", traite.texte);

        let a = m
            .appel(
                "POST",
                "/accueil/alerte",
                dir,
                Some(&json!({"kind": "intrusion", "exercice": true})),
            )
            .await;
        assert_eq!(a.statut, StatusCode::CREATED, "{}", a.texte);
        let alerte = a.json["id"].as_str().expect("alerte").to_string();
        let avis = m
            .appel("GET", "/notifications", Some(m.jeton(Prof)), None)
            .await;
        assert!(
            avis.texte.contains("EXERCICE"),
            "le personnel est prévenu : {}",
            avis.texte
        );
        assert!(!m
            .appel("GET", "/notifications", Some(m.jeton(Parent)), None)
            .await
            .texte
            .contains("EXERCICE"));

        let dec = format!("/accueil/alerte/{alerte}/decisions");
        let n = m
            .appel(
                "POST",
                &dec,
                dir,
                Some(&json!({"texte": "Confinement du bâtiment B"})),
            )
            .await;
        assert_eq!(n.statut, StatusCode::CREATED, "{}", n.texte);
        assert!(m
            .appel("GET", &dec, dir, None)
            .await
            .texte
            .contains("bâtiment B"));
        let lever = m
            .appel(
                "POST",
                &format!("/accueil/alerte/{alerte}/lever"),
                dir,
                None,
            )
            .await;
        assert!(lever.statut.is_success(), "{}", lever.texte);
        let apres = m
            .appel("GET", "/notifications", Some(m.jeton(Prof)), None)
            .await;
        assert!(apres.texte.contains("Fin d'alerte"), "{}", apres.texte);
    });
}

#[test]
fn le_ppms_se_lit_par_les_personnels_et_cache_l_aide_a_l_evacuation() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let dir = Some(m.jeton(Direction));
        let fiche = json!({"rubrique": "fiche_reflexe", "nature": "intrusion", "titre": "Se barricader", "contenu": "Fermer, éteindre, silence."});
        let aide = json!({"rubrique": "evacuation", "titre": "Aidants", "contenu": "Salle 12 : fauteuil roulant."});
        for b in [&fiche, &aide] {
            let r = m.appel("POST", "/accueil/ppms", dir, Some(b)).await;
            assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        }
        let r = m.appel("POST", "/accueil/ppms", Some(m.jeton(Prof)), Some(&fiche)).await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
        let prof = m.appel("GET", "/accueil/ppms", Some(m.jeton(Prof)), None).await;
        assert!(prof.texte.contains("barricader") && !prof.texte.contains("fauteuil"), "{}", prof.texte);
        assert!(m.appel("GET", "/accueil/ppms", dir, None).await.texte.contains("fauteuil"));
        let famille = m.appel("GET", "/accueil/ppms", Some(m.jeton(Parent)), None).await;
        assert_eq!(famille.statut, StatusCode::FORBIDDEN, "{}", famille.texte);
    });
}

#[test]
fn un_appareil_partage_raccourcit_la_session_sans_la_couper() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let prof = Some(m.jeton(Prof));
        let r = m.appel("POST", "/auth/poste-partage", prof, None).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let r = m.appel("GET", "/auth/me", prof, None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
    });
}

#[test]
fn acces_refuse_alerte_sans_refuser_et_posture_reservee_a_la_direction() {
    let m = monde_ou_skip!();
    rt().block_on(async move {
        let dir = Some(m.jeton(Direction));
        let refus = json!({"nom": "Lefèvre", "prenom": "Jean-Marc", "consigne": "Prévenir la direction", "motif": "incident au portail"});
        let r = m.appel("POST", "/accueil/acces-refuses", dir, Some(&refus)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let r = m.appel("POST", "/accueil/acces-refuses", Some(m.jeton(Prof)), Some(&refus)).await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
        let arrivee = json!({"nom": "LEFEVRE", "prenom": "jean marc", "motif": "parent", "service_visite": "Vie scolaire",
            "piece_verifiee": false, "nb_accompagnants": 0});
        let r = m.appel("POST", "/accueil/visites", dir, Some(&arrivee)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        assert!(r.texte.contains("Prévenir la direction"), "{}", r.texte);
        assert!(!r.texte.contains("incident au portail"));
        let r = m.appel("PUT", "/accueil/posture", dir, Some(&json!({"niveau": "securite_renforcee", "consignes": "Ouvrir les sacs"}))).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let r = m.appel("GET", "/accueil/posture", dir, None).await;
        assert!(r.texte.contains("Ouvrir les sacs"), "{}", r.texte);
        let lot = json!({"organisme": "Toitures SA", "referent": "Intendance", "debut": "2020-01-01", "fin": "2020-01-02", "intervenants": "Paul Martin"});
        let r = m.appel("POST", "/accueil/acces-temporaires", dir, Some(&lot)).await;
        assert_eq!(r.statut, StatusCode::UNPROCESSABLE_ENTITY, "période passée refusée : {}", r.texte);
    });
}

#[test]
fn un_fait_se_qualifie_par_la_direction_sans_rien_creer_ailleurs() {
    let m = monde_ou_skip!();
    rt().block_on(async move {
        let dir = Some(m.jeton(Direction));
        let fait = json!({"categorie": "intrusion", "texte": "Portail forcé", "personnes": ["inconnu"], "transmis_a": "direction"});
        let r = m.appel("POST", "/accueil/main-courante", dir, Some(&fait)).await;
        assert!(r.statut.is_success(), "{}", r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();
        let q = json!({"qualification": "faits_etablissement"});
        let chemin = format!("/accueil/main-courante/{id}/qualification");
        let r = m.appel("POST", &chemin, dir, Some(&q)).await;
        assert_eq!(r.statut, StatusCode::UNPROCESSABLE_ENTITY, "gravité exigée : {}", r.texte);
        let q = json!({"qualification": "faits_etablissement", "gravite": 2});
        let r = m.appel("POST", &chemin, dir, Some(&q)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let r = m.appel("GET", &format!("/accueil/main-courante/{id}/faits-etablissement"), dir, None).await;
        assert!(r.texte.contains("Portail forcé") && r.texte.contains("Gravité : 2"), "{}", r.texte);
        let r = m.appel("POST", &chemin, Some(m.jeton(Prof)), Some(&q)).await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
        let jour = domain_eleve::horloge::jour_paris();
        let r = m.appel("GET", &format!("/accueil/main-courante/csv?du={jour}&au={jour}"), dir, None).await;
        assert!(r.texte.contains("faits_etablissement"), "{}", r.texte);
    });
}

#[test]
fn le_bilan_de_l_accueil_compte_sans_nommer() {
    let m = monde_ou_skip!();
    rt().block_on(async move {
        let jour = domain_eleve::horloge::jour_paris();
        let chemin = format!("/accueil/pilotage?du={jour}&au={jour}");
        let r = m
            .appel("GET", &chemin, Some(m.jeton(Direction)), None)
            .await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert!(r.texte.contains("Visiteurs reçus"), "{}", r.texte);
        let r = m.appel("GET", &chemin, Some(m.jeton(Prof)), None).await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
    });
}

#[test]
fn un_appelant_inconnu_donne_une_liste_vide_et_la_lecture_est_reservee() {
    let m = monde_ou_skip!();
    rt().block_on(async move {
        let r = m
            .appel(
                "GET",
                "/accueil/appelant?numero=0612345678",
                Some(m.jeton(Direction)),
                None,
            )
            .await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.texte, "[]");
        let r = m
            .appel(
                "GET",
                "/accueil/appelant?numero=abc",
                Some(m.jeton(Direction)),
                None,
            )
            .await;
        assert_eq!(r.statut, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.texte);
        let r = m
            .appel(
                "GET",
                "/accueil/appelant?numero=0612345678",
                Some(m.jeton(Parent)),
                None,
            )
            .await;
        assert_eq!(r.statut, StatusCode::FORBIDDEN, "{}", r.texte);
    });
}
