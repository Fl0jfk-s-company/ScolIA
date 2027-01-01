//! Cinquième série de petits lots : commission des menus et signal au CPE, attente et argent du périscolaire,
//! personne de confiance de l'inclusion.

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use harness::*;
use serde_json::json;

/// Un établissement n'a qu'une alerte ouverte à la fois : les essais qui en déclenchent passent l'un après l'autre.
static ALERTE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn restauration_periscolaire_et_personne_de_confiance() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let prof = m.jeton(Acteur::Prof);
        let parent = m.jeton(Acteur::Parent);
        let autre = m.jeton(Acteur::ParentAutreFoyer);
        let proche = m.jeton(Acteur::ParentSansDrapeaux);

        // Signal au CPE : désactivé par défaut, réglé par qui exploite la restauration.
        let r = m.appel("GET", "/repas/signal-cpe", Some(dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.json["jours"], json!(0), "{}", r.texte);
        assert_eq!(m.appel("POST", "/repas/signal-cpe", Some(parent), Some(&json!({ "jours": 3 }))).await.statut, StatusCode::FORBIDDEN);
        assert_eq!(m.appel("GET", "/repas/remarques?du=2026-01-01&au=2027-01-01", Some(parent), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("GET", "/repas/remarques?du=2026-09-01&au=2026-10-01", Some(dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);

        // Périscolaire : délai de la place proposée, sommes et heures, fermés aux familles.
        for url in ["/periscolaire/reglage-attente", "/periscolaire/etat-facturation?du=2026-09-01&au=2026-10-01", "/periscolaire/heures?du=2026-09-01&au=2026-10-01"] {
            let r = m.appel("GET", url, Some(dir), None).await;
            assert!(!r.statut.is_server_error() && r.statut != StatusCode::NOT_FOUND, "{url} : {} {}", r.statut, r.texte);
            assert_eq!(m.appel("GET", url, Some(parent), None).await.statut, StatusCode::FORBIDDEN, "{url}");
        }

        // Personne de confiance. Sans rattachement à l'enfant, personne n'est proposable.
        let harry = m.a.objets.eleve;
        let liste = format!("/inclusion/delegations?eleve={harry}");
        let mesures = format!("/inclusion/mes-mesures?eleve={harry}");
        for jeton in [prof, autre, proche, dir] {
            assert_eq!(m.appel("GET", &liste, Some(jeton), None).await.statut, StatusCode::FORBIDDEN);
        }
        assert_eq!(m.appel("GET", &mesures, Some(proche), None).await.statut, StatusCode::FORBIDDEN);

        // L'établissement rattache à Harry un proche qui a déjà un compte (le parent de Ginny), sans autorité.
        let fiche = m.appel("GET", &format!("/dossier/eleves/{}/fiche", m.a.objets.eleve_ginny), Some(dir), None).await;
        let personne = fiche.json["responsables"][0]["personne"]["id"].clone();
        assert!(personne.is_string(), "responsable de Ginny : {}", fiche.texte);
        let lien = json!({ "personne_id": personne, "lien": "tante", "autorite_parentale": false,
                           "peut_voir_notes": false, "peut_voir_vs": false });
        let r = m.appel("POST", &format!("/dossier/eleves/{harry}/responsables"), Some(dir), Some(&lien)).await;
        // La personne a déjà un compte : le rattachement attend son accord.
        assert_eq!(r.statut, StatusCode::ACCEPTED, "{}", r.texte);
        let attente = r.json["attente_id"].as_str().unwrap().to_string();
        let oui = json!({ "accepter": true });
        let r = m.appel("POST", &format!("/dossier/mes-liens-en-attente/{attente}/reponse"), Some(proche), Some(&oui)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let r = m.appel("GET", &liste, Some(parent), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        let qui = r.json["candidats"][0]["user_id"].clone();
        assert!(qui.is_string(), "{}", r.texte);

        // Seul un titulaire désigne ; la personne lit, sans pouvoir désigner à son tour.
        let corps = json!({ "eleve_id": harry, "user_id": qui });
        assert_eq!(m.appel("POST", "/inclusion/delegations", Some(proche), Some(&corps)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", "/inclusion/delegations", Some(parent), Some(&corps)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();
        let r = m.appel("GET", "/inclusion/delegations/recues", Some(proche), None).await;
        assert_eq!(r.json[0]["eleve_id"], json!(harry), "{}", r.texte);
        let r = m.appel("GET", &mesures, Some(proche), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(m.appel("GET", &liste, Some(proche), None).await.statut, StatusCode::FORBIDDEN);
        assert_eq!(m.appel("GET", &mesures, Some(autre), None).await.statut, StatusCode::FORBIDDEN);

        // La date de fin est bornée ; la nature d'une réunion reste masquée sans accord.
        let modifier = format!("/inclusion/delegations/{id}/modifier");
        let loin = json!({ "fin": "2040-01-01", "nature_visible": false });
        assert!(m.appel("POST", &modifier, Some(parent), Some(&loin)).await.statut.is_client_error());
        let r = m.appel("GET", &liste, Some(parent), None).await;
        let fin = r.json["delegations"][0]["fin"].clone();
        assert_eq!(fin, r.json["fin_proposee"], "{}", r.texte);
        let corps = json!({ "fin": fin, "nature_visible": true });
        assert_eq!(m.appel("POST", &modifier, Some(proche), Some(&corps)).await.statut, StatusCode::NOT_FOUND);
        assert_eq!(m.appel("POST", &modifier, Some(parent), Some(&corps)).await.statut, StatusCode::NO_CONTENT);

        // Réglage de l'établissement : coupé, l'accès s'arrête aussitôt ; rouvert, il revient.
        let reglage = "/inclusion/delegations/reglage";
        assert_eq!(m.appel("POST", reglage, Some(parent), Some(&json!({ "active": false }))).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", reglage, Some(dir), Some(&json!({ "active": false }))).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(m.appel("GET", &mesures, Some(proche), None).await.statut, StatusCode::FORBIDDEN);
        assert_eq!(m.appel("GET", "/inclusion/delegations/recues", Some(proche), None).await.json, json!([]));
        assert_eq!(m.appel("POST", reglage, Some(dir), Some(&json!({ "active": true }))).await.statut, StatusCode::OK);
        assert_eq!(m.appel("GET", &mesures, Some(proche), None).await.statut, StatusCode::OK);

        // Retrait : un autre foyer ne le peut pas (et n'apprend rien), le titulaire oui.
        let url = format!("/inclusion/delegations/{id}/revoquer");
        assert_eq!(m.appel("POST", &url, Some(autre), None).await.statut, StatusCode::NOT_FOUND);
        assert_eq!(m.appel("POST", &url, Some(parent), None).await.statut, StatusCode::NO_CONTENT);
        assert_eq!(m.appel("GET", &mesures, Some(proche), None).await.statut, StatusCode::FORBIDDEN);
    });
}

#[test]
fn salle_signalee_par_son_code_fermee_puis_rouverte() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let prof = m.jeton(Acteur::Prof);
        let parent = m.jeton(Acteur::Parent);

        // La saisie courte passe par le référentiel : droit, site et journal (RRM-02).
        let site = json!({ "code": "RM4", "libelle": "Bâtiment des salles" });
        let r = m.appel("POST", "/referentiel/sites", Some(dir), Some(&site)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let salle = json!({ "code": "rm4-b12", "libelle": "Salle B12", "site": "RM4" });
        assert_eq!(m.appel("POST", "/salles", Some(prof), Some(&salle)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", "/salles", Some(dir), Some(&salle)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);

        let demande = json!({ "salle_code": "rm4-b12", "nature": "securite", "urgence": "haute",
                              "description": "Vitre cassée" });
        assert_eq!(m.appel("POST", "/materiel/interventions", Some(parent), Some(&demande)).await.statut, StatusCode::FORBIDDEN);
        let inconnue = json!({ "salle_code": "nulle", "nature": "panne", "urgence": "basse", "description": "Rien" });
        assert_eq!(m.appel("POST", "/materiel/interventions", Some(prof), Some(&inconnue)).await.statut, StatusCode::NOT_FOUND);
        let r = m.appel("POST", "/materiel/interventions", Some(prof), Some(&demande)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        assert_eq!(r.json["lieu_libelle"], json!("Salle B12"), "{}", r.texte);
        assert!(r.json["salle_id"].is_string(), "{}", r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();

        let fermer = format!("/materiel/interventions/{id}/fermeture-salle");
        let rouvrir = format!("/materiel/interventions/{id}/reouverture-salle");
        let constat = json!({ "constat": "Vitre remplacée" });
        assert_eq!(m.appel("POST", &fermer, Some(prof), None).await.statut, StatusCode::FORBIDDEN);
        assert_eq!(m.appel("POST", &rouvrir, Some(dir), Some(&constat)).await.statut, StatusCode::CONFLICT);
        let r = m.appel("POST", &fermer, Some(dir), None).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        assert_eq!(m.appel("POST", &fermer, Some(dir), None).await.statut, StatusCode::CONFLICT);
        let r = m.appel("GET", "/materiel/interventions?ouvertes=true", Some(dir), None).await;
        let ligne = r.json.as_array().unwrap().iter().find(|i| i["id"] == json!(id)).unwrap().clone();
        assert_eq!(ligne["salle_fermee"], json!(true), "{}", r.texte);

        assert!(m.appel("POST", &rouvrir, Some(dir), Some(&json!({ "constat": " " }))).await.statut.is_client_error());
        let r = m.appel("POST", &rouvrir, Some(dir), Some(&constat)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);

        assert_eq!(m.appel("GET", "/materiel/salles/etiquettes", Some(prof), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("GET", "/materiel/salles/etiquettes", Some(dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert!(r.json["nombre"].as_i64().unwrap() >= 1, "{}", r.texte);
    });
}

#[test]
fn sous_categorie_et_badge_perdu_a_desactiver() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let prof = m.jeton(Acteur::Prof);
        let nom = json!({ "categorie": "cle", "libelle": "Badge portail" });
        assert_eq!(m.appel("POST", "/materiel/sous-categories", Some(prof), Some(&nom)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", "/materiel/sous-categories", Some(dir), Some(&nom)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let sc = r.json.clone();
        let bien = json!({ "etiquette": "BDG-001", "categorie": "cle", "libelle": "Badge 1" });
        let r = m.appel("POST", "/materiel/biens", Some(dir), Some(&bien)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();
        let version = r.json["version"].clone();
        let classer = json!({ "etiquette": "BDG-001", "sous_categorie_id": sc, "badge": true });
        let r = m.appel("POST", "/materiel/classement", Some(dir), Some(&classer)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let r = m.appel("GET", "/materiel/classement", Some(dir), None).await;
        assert_eq!(r.json[0]["a_desactiver"], json!(false), "{}", r.texte);
        let desactivation = format!("/materiel/badges/{id}/desactivation");
        assert_eq!(m.appel("POST", &desactivation, Some(prof), Some(&json!({ "faite": true }))).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", &desactivation, Some(dir), Some(&json!({ "faite": false }))).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{} (version {version})", r.texte);
        let r = m.appel("GET", "/materiel/classement", Some(dir), None).await;
        assert_eq!(r.json[0]["a_desactiver"], json!(true), "{}", r.texte);
        let r = m.appel("POST", &desactivation, Some(dir), Some(&json!({ "faite": true }))).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        assert_eq!(m.appel("POST", &desactivation, Some(dir), Some(&json!({ "faite": true }))).await.statut, StatusCode::CONFLICT);
        let r = m.appel("GET", "/materiel/classement", Some(dir), None).await;
        assert_eq!(r.json[0]["desactive"], json!(true), "{}", r.texte);
    });
}

#[test]
fn cdi_frequentation_et_eleve_non_arrive() {
    use chrono::{Datelike, Timelike};
    let Some(m) = monde() else { return };
    let _seule = ALERTE.lock().unwrap_or_else(|e| e.into_inner());
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let parent = m.jeton(Acteur::Parent);
        let utc = chrono::Utc::now();
        let maintenant = utc + chrono::Duration::hours(domain_eleve::horloge::decalage_paris_heures(utc));
        let jour = maintenant.date_naive();

        let reglage = "/cdi/lieu/reglage-non-arrives";
        assert_eq!(m.appel("GET", reglage, Some(parent), None).await.statut, StatusCode::FORBIDDEN);
        let freq = format!("/cdi/lieu/frequentation?du={jour}&au={jour}");
        assert_eq!(m.appel("GET", &freq, Some(parent), None).await.statut, StatusCode::FORBIDDEN);

        let r = m.appel("GET", "/cdi/parametres", Some(dir), None).await;
        let actif = json!({ "actif": true, "catalogue_public": false, "delai_deliement_jours": 30, "mode": "sigb",
                            "version": r.json["version"].as_i64().filter(|v| *v > 0) });
        let r = m.appel("PUT", "/cdi/parametres", Some(dir), Some(&actif)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("POST", reglage, Some(dir), Some(&json!({ "actif": true, "minutes": 5 }))).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        let r = m.appel("GET", reglage, Some(dir), None).await;
        assert_eq!(r.json["minutes"], json!(5), "{}", r.texte);
        assert!(m.appel("POST", reglage, Some(dir), Some(&json!({ "actif": true, "minutes": 0 }))).await.statut.is_client_error());

        // La direction confie le comptoir à un membre de l'équipe (CDI-111).
        let role = json!({ "nom": "Comptoir CDI", "droits": [{ "action": "cdi.preter", "portee": "etablissement" }] });
        let r = m.appel("POST", "/roles", Some(dir), Some(&role)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let qui = m.a.user_ids[&Acteur::Prof];
        let url = format!("/roles/{}/membres/{qui}", r.json["id"].as_str().unwrap());
        let r = m.appel("PUT", &url, Some(dir), Some(&json!({}))).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let comptoir = m.jeton(Acteur::Prof);

        let journee = json!({ "jour": jour, "debut": "00:00:00", "fin": "23:59:00" });
        let creneau = json!({ "jour_semaine": jour.weekday().number_from_monday(), "debut": "00:00:00", "fin": "23:59:00", "jauge": 30 });
        let r = m.appel("POST", "/cdi/lieu/creneaux", Some(dir), Some(&creneau)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("POST", "/cdi/lieu/responsables", Some(comptoir), Some(&journee)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let venue = json!({ "eleve_ids": [m.a.objets.eleve], "jour": jour, "debut": "00:00:00", "fin": "23:59:00", "deja_la": false });
        let r = m.appel("POST", "/cdi/lieu/venues", Some(comptoir), Some(&venue)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);

        // La fenêtre d'alerte est ouverte sauf dans les premières et la dernière minute de la journée.
        let minute = maintenant.hour() * 60 + maintenant.minute();
        if (7..1438).contains(&minute) {
            assert!(m.ent.cdi_non_arrives_tache().await.unwrap() >= 1);
            assert_eq!(m.ent.cdi_non_arrives_tache().await.unwrap(), 0, "une seule alerte par venue");
        }

        let r = m.appel("GET", &freq, Some(dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.json["passages"], json!(0), "un attendu n'est pas un passage : {}", r.texte);

        // CDI-200 : en alerte, l'élève arrivé au CDI est à chercher ; à l'abri puis parti, il ne l'est plus.
        let r = m.appel("GET", &format!("/cdi/lieu/journee?jour={jour}"), Some(&comptoir), None).await;
        let venue_id = r.json["venues"][0]["id"].as_str().unwrap().to_string();
        let geste = json!({ "geste": "arrivee", "heure": "00:00:00" });
        let r = m.appel("POST", &format!("/cdi/lieu/venues/{venue_id}/pointage"), Some(&comptoir), Some(&geste)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let alerte = json!({ "kind": "incendie", "exercice": true });
        let r = m.appel("POST", "/accueil/alerte", Some(&dir), Some(&alerte)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let alerte_id = r.json["id"].as_str().unwrap().to_string();
        let eleve = json!(m.a.objets.eleve);
        let r = m.appel("GET", "/accueil/alerte/presents", Some(&dir), None).await;
        assert!(r.json["a_chercher"].as_array().unwrap().contains(&eleve), "{}", r.texte);
        assert_eq!(r.json["eleves_en_classe"], json!(1), "{}", r.texte);
        let r = m.appel("POST", &format!("/accueil/alerte/{alerte_id}/lever"), Some(&dir), Some(&json!({}))).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
    });
}

#[test]
fn exercices_de_surete() {
    let Some(m) = monde() else { return };
    let _seule = ALERTE.lock().unwrap_or_else(|e| e.into_inner());
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let prof = m.jeton(Acteur::Prof);
        let parent = m.jeton(Acteur::Parent);
        let base = "/accueil/securite/exercices";

        let saisie = json!({ "kind": "intrusion", "scenario": "Une personne force le portail", "prevu_le": "2027-03-02" });
        for jeton in [prof, parent] {
            assert_eq!(m.appel("POST", base, Some(&jeton), Some(&saisie)).await.statut, StatusCode::FORBIDDEN);
        }
        assert_eq!(m.appel("GET", base, Some(&parent), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", base, Some(&dir), Some(&saisie)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let id = r.json.as_str().unwrap().to_string();

        // Un exercice pas encore lancé n'est pas montré aux autres personnels.
        let r = m.appel("GET", base, Some(&prof), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.json["exercices"], json!([]), "{}", r.texte);

        // Intrusion : pas de lancement sans les quatre préalables.
        let lancer = format!("{base}/{id}/lancer");
        assert_eq!(m.appel("POST", &lancer, Some(&prof), None).await.statut, StatusCode::FORBIDDEN);
        assert_eq!(m.appel("POST", &lancer, Some(&dir), None).await.statut, StatusCode::CONFLICT);
        let prets = json!({ "forces_prevenues": true, "communaute_informee": true,
                            "eleves_besoins_prepares": true, "sans_arme_factice": true });
        let r = m.appel("POST", &format!("{base}/{id}/prealables"), Some(&dir), Some(&prets)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let constat = json!({ "texte": "Sortie nord bloquée" });
        let constats = format!("{base}/{id}/constats");
        assert_eq!(m.appel("POST", &constats, Some(&prof), Some(&constat)).await.statut, StatusCode::CONFLICT);
        let r = m.appel("POST", &lancer, Some(&dir), None).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        assert_eq!(m.appel("POST", &lancer, Some(&dir), None).await.statut, StatusCode::CONFLICT);

        // Le personnel écrit son constat sans voir le scénario.
        let r = m.appel("POST", &constats, Some(&prof), Some(&constat)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        let r = m.appel("GET", base, Some(&prof), None).await;
        assert_eq!(r.json["exercices"][0]["etat"], json!("en_cours"), "{}", r.texte);
        assert_eq!(r.json["exercices"][0]["scenario"], json!(""), "{}", r.texte);
        assert_eq!(r.json["peut_preparer"], json!(false), "{}", r.texte);

        // Une alerte réelle arrête l'exercice ; un second exercice reste refusé pendant l'alerte réelle.
        let reelle = json!({ "kind": "incendie", "exercice": false });
        let r = m.appel("POST", "/accueil/alerte", Some(&dir), Some(&reelle)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let alerte = r.json["id"].as_str().unwrap().to_string();
        let essai = json!({ "kind": "incendie", "exercice": true });
        assert_eq!(m.appel("POST", "/accueil/alerte", Some(&dir), Some(&essai)).await.statut, StatusCode::CONFLICT);
        assert_eq!(m.appel("POST", "/accueil/alerte", Some(&dir), Some(&reelle)).await.statut, StatusCode::CONFLICT);
        let r = m.appel("POST", &format!("/accueil/alerte/{alerte}/lever"), Some(&dir), Some(&json!({}))).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);

        // Réalisé, chronométré ; la transmission attend un compte rendu validé.
        let r = m.appel("GET", base, Some(&dir), None).await;
        assert_eq!(r.json["exercices"][0]["etat"], json!("realise"), "{}", r.texte);
        assert!(r.json["exercices"][0]["chronometrage"]["levee"].is_i64(), "{}", r.texte);
        assert_eq!(r.json["exercices"][0]["constats"][0]["texte"], json!("Sortie nord bloquée"), "{}", r.texte);
        let dsden = json!({ "texte": "DSDEN" });
        let transmission = format!("{base}/{id}/transmission");
        assert_eq!(m.appel("POST", &transmission, Some(&dir), Some(&dsden)).await.statut, StatusCode::CONFLICT);
        let exercice_alerte: serde_json::Value = m.appel("GET", "/accueil/securite/registre", Some(&dir), None).await.json;
        let realisee = exercice_alerte["entrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["alerte"]["exercice"] == json!(true))
            .unwrap()["alerte"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let cr = format!("/accueil/securite/comptes-rendus/{realisee}");
        let r = m.appel("POST", &cr, Some(&dir), Some(&json!({ "observations": "Fait" }))).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("POST", &format!("{cr}/valider"), Some(&dir), None).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("POST", &transmission, Some(&dir), Some(&dsden)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);

        // Familles : message obligatoire, une seule fois.
        let familles = format!("{base}/{id}/familles");
        assert_eq!(m.appel("POST", &familles, Some(&dir), Some(&json!({ "texte": " " }))).await.statut, StatusCode::UNPROCESSABLE_ENTITY);
        let message = json!({ "texte": "Un exercice a eu lieu ce matin." });
        assert_eq!(m.appel("POST", &familles, Some(&prof), Some(&message)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", &familles, Some(&dir), Some(&message)).await;
        assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
        assert_eq!(m.appel("POST", &familles, Some(&dir), Some(&message)).await.statut, StatusCode::CONFLICT);

        exercice_intrusion_seulement_depuis_sa_fiche(m).await;
    });
}

#[test]
fn vie_d_une_ligne_de_car() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let parent = m.jeton(Acteur::Parent);

        let ligne = json!({ "code": "car_12", "libelle": "Ligne 12", "organisateur": "region",
                            "arrets": [{ "ordre": 1, "libelle": "Mairie", "heure_matin": "07:10:00" },
                                       { "ordre": 2, "libelle": "Collège", "heure_matin": "07:40:00" }] });
        let r = m.appel("POST", "/transports/lignes", Some(&dir), Some(&ligne)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();

        let incidents = format!("/transports/lignes/{id}/incidents");
        let incident = json!({ "jour": "2026-09-15", "nature": "comportement", "description": "=ceinture refusée" });
        assert_eq!(m.appel("POST", &incidents, Some(&parent), Some(&incident)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", &incidents, Some(&dir), Some(&incident)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let futur = json!({ "jour": "2099-01-01", "nature": "autre", "description": "x" });
        assert_eq!(m.appel("POST", &incidents, Some(&dir), Some(&futur)).await.statut, StatusCode::UNPROCESSABLE_ENTITY);
        let exercice = json!({ "jour": "2026-09-20", "eleves": 31, "duree_secondes": 95, "observations": "" });
        let r = m.appel("POST", &format!("/transports/lignes/{id}/exercices"), Some(&dir), Some(&exercice)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);

        let historique = format!("/transports/lignes/{id}/historique?du=2026-09-01");
        assert_eq!(m.appel("GET", &historique, Some(&parent), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("GET", &historique, Some(&dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.json[0]["genre"], json!("exercice"), "{}", r.texte);
        assert_eq!(r.json[1]["genre"], json!("incident"), "{}", r.texte);
        let r = m.appel("GET", &format!("/transports/lignes/{id}/historique.csv?du=2026-09-01"), Some(&dir), None).await;
        assert!(r.texte.contains("évacuation en 95 s"), "{}", r.texte);

        // Covoiturage : un compte ordinaire n'apparaît pas, la page est réservée.
        let url = "/transports/covoiturage-a-regarder";
        assert_eq!(m.appel("GET", url, Some(&parent), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("GET", url, Some(&dir), None).await;
        assert_eq!(r.json, json!([]), "{}", r.texte);
    });
}

#[test]
fn etats_des_lieux_des_chambres() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let parent = m.jeton(Acteur::Parent);

        let chambre = json!({ "batiment": "A", "code": "12", "capacite": 2, "public": "filles" });
        let r = m.appel("POST", "/internat/chambres", Some(&dir), Some(&chambre)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();

        let saisie = json!({ "lieu": "", "chambre_id": id, "moment": "entree", "observations": "Bon état" });
        assert_eq!(m.appel("POST", "/materiel/etats-lieux", Some(&parent), Some(&saisie)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", "/materiel/etats-lieux", Some(&dir), Some(&saisie)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let inconnue = json!({ "lieu": "", "chambre_id": uuid::Uuid::new_v4(), "moment": "sortie", "observations": "x" });
        assert_eq!(m.appel("POST", "/materiel/etats-lieux", Some(&dir), Some(&inconnue)).await.statut, StatusCode::NOT_FOUND);

        let r = m.appel("GET", "/materiel/etats-lieux/chambres", Some(&dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.json[0]["libelle"], json!("A 12"), "{}", r.texte);
        assert!(r.json[0]["entree_le"].is_string() && r.json[0]["sortie_le"].is_null(), "{}", r.texte);
        assert_eq!(m.appel("GET", "/materiel/etats-lieux/chambres", Some(&parent), None).await.statut, StatusCode::FORBIDDEN);
    });
}

#[test]
fn catalogue_du_cdi_lots_d_import_et_articles() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let parent = m.jeton(Acteur::Parent);

        let lieu = json!({ "id": null, "libelle": "Rayon A", "site_id": null, "salle_id": null, "actif": true });
        let r = m.appel("POST", "/cdi/localisations", Some(&dir), Some(&lieu)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let rayon = r.json["id"].as_str().unwrap().to_string();

        let csv = "titre;auteur;isbn;nature;nombre;cote\nLe Horla;Maupassant;;livre;2;R MAU";
        let import = json!({ "csv": csv, "localisation_id": rayon, "apercu": false });
        let r = m.appel("POST", "/cdi/import", Some(&dir), Some(&import)).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!((r.json["notices"].clone(), r.json["exemplaires"].clone()), (json!(1), json!(2)), "{}", r.texte);
        let lot = r.json["lot_id"].as_str().unwrap().to_string();

        let annuler = format!("/cdi/imports/{lot}/annulation");
        assert_eq!(m.appel("POST", &annuler, Some(&parent), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", &annuler, Some(&dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(r.json, json!({ "exemplaires_retires": 2, "notices_retirees": 1, "conserves": 0 }), "{}", r.texte);
        assert_eq!(m.appel("POST", &annuler, Some(&dir), None).await.statut, StatusCode::CONFLICT);
        let r = m.appel("GET", "/cdi/imports", Some(&dir), None).await;
        assert!(r.json[0]["annule_le"].is_string(), "{}", r.texte);

        // Dépouillement : un numéro reçu porte des articles.
        let revue = json!({ "nature": "periodique", "titre": "Phosphore", "auteurs": [], "sujets": [] });
        let r = m.appel("POST", "/cdi/notices", Some(&dir), Some(&revue)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let abo = json!({ "notice_id": r.json["id"], "du": "2026-09-01", "au": "2027-07-01",
                          "periodicite": "mensuel", "premier_le": "2026-09-01", "conservation_mois": 12 });
        let r = m.appel("POST", "/cdi/abonnements", Some(&dir), Some(&abo)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let abo_id = r.json["id"].as_str().unwrap().to_string();
        let r = m.appel("GET", &format!("/cdi/abonnements/{abo_id}/numeros"), Some(&dir), None).await;
        let numero = r.json[0]["id"].as_str().unwrap().to_string();
        let articles = format!("/cdi/numeros/{numero}/articles");
        let article = json!({ "titre": "Dormir pour apprendre", "auteur_nom": "Martin", "auteur_prenom": "Zoé" });
        assert_eq!(m.appel("POST", &articles, Some(&dir), Some(&article)).await.statut, StatusCode::CONFLICT);
        let recu = json!({ "action": "recu", "localisation_id": rayon });
        let r = m.appel("POST", &format!("/cdi/numeros/{numero}"), Some(&dir), Some(&recu)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("POST", &articles, Some(&dir), Some(&article)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("GET", &articles, Some(&dir), None).await;
        assert_eq!(r.json[0]["auteurs"], json!("Zoé Martin"), "{}", r.texte);

        let r = m.appel("GET", "/cdi/bilan-annuel", Some(&dir), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert!(r.json["prets_n1"].is_i64(), "{}", r.texte);
    });
}

#[test]
fn badge_rappele_au_depart_d_un_agent() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let admin = m.jeton(Acteur::Admin);
        let prof_user = m.a.user_ids[&Acteur::Prof];

        let agent = json!({ "personne": { "nom": "Badge", "prenom": "Agent" }, "confirmer_nouvelle": true });
        let r = m.appel("POST", "/personnels/agents", Some(&dir), Some(&agent)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let agent_id = r.json["agent_id"].as_str().unwrap().to_string();
        let personne: uuid::Uuid = r.json["personne_id"].as_str().unwrap().parse().unwrap();
        let engagement = json!({ "du": "2025-09-01", "nature": "titulaire", "employeur_type": "organisme_gestion" });
        let r = m.appel("POST", &format!("/personnels/agents/{agent_id}/engagements"), Some(&dir), Some(&engagement)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);

        // Le compte du professeur devient celui de cet agent : c'est à lui qu'on remet le badge.
        let url = std::env::var("ENT_DATABASE_URL").unwrap();
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let mut t = pool.begin().await.unwrap();
        for cle in ["app.etablissement_id", "app.tenant_id"] {
            sqlx::query("SELECT set_config($1, $2, true)").bind(cle).bind(m.a.objets.etab.to_string()).execute(&mut *t).await.unwrap();
        }
        sqlx::query("UPDATE ent_personne SET user_id = NULL WHERE user_id = $1").bind(prof_user).execute(&mut *t).await.unwrap();
        sqlx::query("UPDATE ent_personne SET user_id = $1 WHERE id = $2").bind(prof_user).bind(personne).execute(&mut *t).await.unwrap();
        t.commit().await.unwrap();

        let bien = json!({ "categorie": "cle", "etiquette": "BADGE-DEPART", "libelle": "Badge portail" });
        let r = m.appel("POST", "/materiel/biens", Some(&admin), Some(&bien)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let bien_id = r.json["id"].as_str().unwrap().to_string();
        let classement = json!({ "etiquette": "BADGE-DEPART", "sous_categorie_id": null, "badge": true });
        let r = m.appel("POST", "/materiel/classement", Some(&admin), Some(&classement)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let pret = json!({ "bien_id": bien_id, "user_id": prof_user, "retour_prevu": "2027-07-01" });
        let r = m.appel("POST", "/materiel/prets", Some(&admin), Some(&pret)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);

        let depart = json!({ "date_depart": chrono::Utc::now().date_naive(), "motif_fin": "demission" });
        let r = m.appel("POST", &format!("/personnels/agents/{agent_id}/departs"), Some(&dir), Some(&depart)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        assert_eq!(r.json["recap"]["badges_a_desactiver"], json!(1), "{}", r.texte);
        let id = r.json["id"].as_str().unwrap().to_string();
        let liste = m.appel("GET", "/materiel/classement", Some(&admin), None).await;
        assert_eq!(liste.json[0]["a_desactiver"], json!(true), "{}", liste.texte);

        let r = m.appel("POST", &format!("/materiel/badges/{bien_id}/desactivation"), Some(&admin), Some(&json!({ "faite": true }))).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("GET", &format!("/personnels/departs/{id}"), Some(&dir), None).await;
        assert_eq!(r.json["recap"]["badges_a_desactiver"], json!(0), "{}", r.texte);
    });
}

/// R-AS15. Appelé à la suite de `exercices_de_surete` : une seule alerte peut être ouverte par établissement.
async fn exercice_intrusion_seulement_depuis_sa_fiche(m: &Monde) {
        let dir = m.jeton(Acteur::Direction);
        // 1. Déclenchement direct d'un exercice d'intrusion ou de confinement : refusé, avec le chemin à suivre.
        for nature in ["intrusion", "confinement"] {
            let r = m.appel("POST", "/accueil/alerte", Some(&dir), Some(&json!({ "kind": nature, "exercice": true }))).await;
            assert_eq!(r.statut, StatusCode::CONFLICT, "{}", r.texte);
            assert!(r.texte.contains("Exercices de sûreté"), "{}", r.texte);
        }
        // 2. Depuis la fiche, une fois les préalables cochés.
        let base = "/accueil/securite/exercices";
        let fiche = json!({ "kind": "confinement", "prevu_le": chrono::Utc::now().date_naive(), "scenario": "Nuage", "observateurs": "" });
        let r = m.appel("POST", base, Some(&dir), Some(&fiche)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let id = r.json.as_str().unwrap().to_string();
        let prets = json!({ "forces_prevenues": true, "communaute_informee": true, "eleves_besoins_prepares": true, "sans_arme_factice": true });
        let r = m.appel("POST", &format!("{base}/{id}/prealables"), Some(&dir), Some(&prets)).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        let r = m.appel("POST", &format!("{base}/{id}/lancer"), Some(&dir), None).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
        // 3. L'alerte réelle passe toujours, même pendant l'exercice.
        let r = m.appel("POST", "/accueil/alerte", Some(&dir), Some(&json!({ "kind": "intrusion", "exercice": false }))).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let alerte = r.json["id"].as_str().unwrap().to_string();
        let r = m.appel("POST", &format!("/accueil/alerte/{alerte}/lever"), Some(&dir), None).await;
        assert!(r.statut.is_success(), "{} {}", r.statut, r.texte);
}
