//! Socle 48, lot CG4b : la photo d'un justificatif de régie dépasse la limite de corps par défaut (2 Mo) et doit passer.

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;
#[path = "separation/routes_src.rs"]
mod routes_src;

use harness::*;
use serde_json::json;
use uuid::Uuid;

#[test]
fn justificatif_de_3_mo_accepte_par_les_deux_routes() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let jeton = m.jeton(Acteur::Direction).to_string();
        let photo = "A".repeat(4 * 1024 * 1024);
        let id = Uuid::new_v4();
        for (chemin, corps) in [
            (
                format!("/comptabilite/regies/depenses/{id}/justificatif"),
                json!({"fichier": {"nom": "t.png", "mime_type": "image/png", "contenu_base64": photo}}),
            ),
            (
                format!("/comptabilite/regies/{id}/depenses"),
                json!({"date_depense": "2031-01-12", "montant_centimes": 100, "libelle": "x",
                       "fichier": {"nom": "t.png", "mime_type": "image/png", "contenu_base64": photo}}),
            ),
        ] {
            let r = m.appel("POST", &chemin, Some(&jeton), Some(&corps)).await;
            assert_ne!(r.statut.as_u16(), 413, "{chemin} : {}", r.texte);
            assert!(!r.statut.is_success(), "{chemin} : {}", r.texte);
        }
    });
}
