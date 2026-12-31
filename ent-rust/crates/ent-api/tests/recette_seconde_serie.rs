//! Seconde série de petits lots : aménagements par défaut et levée (CDT-266), visas et export du professeur, progressions.

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use harness::*;
use serde_json::json;

#[test]
fn amenagements_par_defaut_levee_et_export_du_professeur() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let etab = m.a.objets.etab;
        let prof = m.jeton(Acteur::Prof);
        let dir = m.jeton(Acteur::Direction);
        let cours = m.a.objets.cours.expect("cours du professeur du labo");

        // Réglage : actif par défaut, refusé au professeur, modifiable par la direction.
        let r = m.appel("GET", "/cahier/c7/amenagements-auto", Some(&dir), None).await;
        assert_eq!((r.statut, r.json.as_bool()), (StatusCode::OK, Some(true)), "{}", r.texte);
        assert_eq!(m.appel("GET", "/cahier/c7/amenagements-auto", Some(&prof), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("PUT", "/cahier/c7/amenagements-auto", Some(&dir), Some(&json!({ "actif": true }))).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);

        // Un travail publié du cours : la passe de fond tourne (SQL réel), la levée s'écrit, se lit et se retire.
        let jour = domain_eleve::horloge::jour_paris() + chrono::Duration::days(6);
        let r = m
            .appel(
                "POST",
                "/cahier/c2/travaux",
                Some(&prof),
                Some(&json!({ "cours_ids": [cours], "echeance_jour": jour, "echeance_heure": "18:00:00", "nature": "exercices",
                              "titre": "Fractions", "consigne": "Exercice 4", "publication": "maintenant" })),
            )
            .await;
        assert!(r.statut == StatusCode::OK || r.statut == StatusCode::CREATED, "{}", r.texte);
        let travail = r.json["travaux"][0]["id"].as_str().expect("travail créé").to_string();
        m.ent.cdt_amenagements_auto_etab(etab).await.unwrap();
        let pastilles = m.appel("GET", &format!("/cahier/c7/cours/{cours}/pastilles"), Some(&prof), None).await;
        let eleve = pastilles.json["eleves"][0]["eleve_id"].as_str().expect("un élève du cours").to_string();
        let levee = format!("/cahier/c7/travaux/{travail}/amenagements/levee");
        for leve in [true, false] {
            let r = m.appel("POST", &levee, Some(&prof), Some(&json!({ "eleve_id": eleve, "leve": leve }))).await;
            assert_eq!(r.statut, StatusCode::NO_CONTENT, "{}", r.texte);
            let r = m.appel("GET", &levee, Some(&prof), None).await;
            assert_eq!(r.json.as_array().unwrap().len(), usize::from(leve), "{}", r.texte);
        }
        assert_eq!(m.appel("GET", &levee, Some(&dir), None).await.statut, StatusCode::FORBIDDEN);

        // Le professeur lit ses visas et prépare son export sans connaître l'identifiant de l'année.
        assert_eq!(m.appel("GET", "/cahier/c8/visas", Some(&prof), None).await.statut, StatusCode::OK);
        let r = m.appel("GET", "/cahier/c8/mon-export", Some(&prof), None).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
    });
}
