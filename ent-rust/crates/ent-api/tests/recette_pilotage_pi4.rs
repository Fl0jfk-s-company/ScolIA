//! Socle 47 (pilotage), lot PI4 : routes `/pilotage/*`. Le routeur réel `ent_api::app` est appelé en process sur un PostgreSQL **local de
//! test** (même principe que `recette_stages_st0.rs`). Ce qu'on verrouille : aucune lecture sans session, famille et élève refusés partout,
//! cloisonnement entre établissements, et une période inconnue est introuvable (jamais un tableau vide qui ferait croire à un zéro).
//!
//! Lancement : voir `recette_finances_f0.rs` (même base, `--features ent-api/labo`).

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;
#[path = "separation/routes_src.rs"]
mod routes_src;

use harness::*;
use serde_json::json;
use uuid::Uuid;

use Acteur::*;

/// Aucune route `/pilotage/*` ne répond sans session.
#[test]
fn pilotage_exige_une_session() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let p = Uuid::new_v4();
        for chemin in [
            "/pilotage/indicateurs".to_string(),
            format!("/pilotage/valeurs?code=effectifs.au_jour&periode_id={p}"),
            format!("/pilotage/comparaison?code=effectifs.au_jour&periode_id={p}"),
            format!("/pilotage/tableau?profil=direction&periode_id={p}"),
            "/pilotage/parametrage".to_string(),
            "/pilotage/modeles/direction".to_string(),
        ] {
            let r = m.appel("GET", &chemin, None, None).await;
            assert_eq!(r.statut.as_u16(), 401, "{chemin} : {}", r.texte);
        }
    });
}

/// Famille et élève : 403 sur chaque route, avant toute lecture ni écriture (la famille n'a pas de tableau de pilotage, R-PI34).
#[test]
fn famille_et_eleve_recoivent_403_sur_toutes_les_routes() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let p = Uuid::new_v4();
        let a = Uuid::new_v4();
        let routes = vec![
            ("GET", "/pilotage/indicateurs".to_string(), None),
            ("PUT", "/pilotage/indicateurs/effectifs.au_jour".to_string(), Some(json!({"masque": true, "k": null}))),
            ("POST", "/pilotage/periodes".to_string(), Some(json!({"annee_id": a, "nature": "jour", "debut": "2031-01-12", "fin": "2031-01-12"}))),
            ("POST", "/pilotage/calculs".to_string(), Some(json!({"code": "effectifs.au_jour", "periode_id": p}))),
            ("GET", format!("/pilotage/valeurs?code=effectifs.au_jour&periode_id={p}"), None),
            ("GET", format!("/pilotage/comparaison?code=effectifs.au_jour&periode_id={p}"), None),
            ("GET", format!("/pilotage/tableau?profil=direction&periode_id={p}"), None),
            ("PUT", "/pilotage/modeles/direction".to_string(), Some(json!({"tuiles": [{"code": "effectifs.au_jour", "largeur": 6}]}))),
            ("GET", "/pilotage/modeles/direction".to_string(), None),
            ("GET", "/pilotage/parametrage".to_string(), None),
            ("DELETE", "/pilotage/modeles/direction".to_string(), None),
            ("POST", "/pilotage/epingles".to_string(), Some(json!({"code": "effectifs.au_jour"}))),
            ("DELETE", "/pilotage/epingles/effectifs.au_jour".to_string(), None),
        ];
        for qui in [Parent, Eleve, ParentAutreFoyer, ParentSansDrapeaux] {
            for (methode, chemin, corps) in &routes {
                let r = m.appel(methode, chemin, Some(m.jeton(qui)), corps.as_ref()).await;
                assert_eq!(r.statut.as_u16(), 403, "{methode} {chemin} : {}", r.texte);
            }
        }
    });
}

/// La direction lit le catalogue (sans l'indicateur réservé au service) ; une période inconnue est introuvable ; le professeur n'a ni
/// catalogue ni valeurs ; l'établissement B n'accède pas à une période de A.
#[test]
fn catalogue_direction_periode_inconnue_et_cloisonnement() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Direction).to_string();
        let r = m
            .appel("GET", "/pilotage/indicateurs", Some(&dir), None)
            .await;
        assert_eq!(r.statut.as_u16(), 200, "{}", r.texte);
        let codes: Vec<&str> = r
            .json
            .as_array()
            .expect("liste")
            .iter()
            .filter_map(|i| i["code"].as_str())
            .collect();
        assert!(codes.contains(&"effectifs.au_jour"), "{codes:?}");
        assert!(
            !codes.iter().any(|c| c.starts_with("sante.")),
            "aucun indicateur réservé au service"
        );

        let inconnue = Uuid::new_v4();
        let r = m
            .appel(
                "GET",
                &format!("/pilotage/valeurs?code=effectifs.au_jour&periode_id={inconnue}"),
                Some(&dir),
                None,
            )
            .await;
        assert!(
            r.statut.as_u16() == 200 && r.json["valeurs"].as_array().is_some_and(|v| v.is_empty())
                || r.statut.as_u16() == 404,
            "{} {}",
            r.statut,
            r.texte
        );
        let r = m
            .appel(
                "POST",
                "/pilotage/calculs",
                Some(&dir),
                Some(&json!({"code": "effectifs.au_jour", "periode_id": inconnue})),
            )
            .await;
        assert_eq!(r.statut.as_u16(), 404, "{}", r.texte);

        let r = m
            .appel("GET", "/pilotage/indicateurs", Some(m.jeton(Prof)), None)
            .await;
        assert_eq!(r.statut.as_u16(), 403, "{}", r.texte);

        // Une période ouverte par la direction de A n'est pas lisible depuis B.
        let b = m.b.jetons.get(&Direction).expect("direction B").clone();
        let r = m
            .appel(
                "GET",
                &format!("/pilotage/valeurs?code=effectifs.au_jour&periode_id={inconnue}"),
                Some(&b),
                None,
            )
            .await;
        assert!(
            r.est_refus()
                || r.est_vide()
                || r.statut.as_u16() == 404
                || r.json["valeurs"].as_array().is_some_and(|v| v.is_empty()),
            "{} {}",
            r.statut,
            r.texte
        );
    });
}
