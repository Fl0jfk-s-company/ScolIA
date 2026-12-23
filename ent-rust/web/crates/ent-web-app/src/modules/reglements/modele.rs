//! Logique d'écran des règlements (socle 25, lot P1d), sans Leptos ni réseau : analyse de la saisie en série, parts désignées,
//! libellés. Le serveur reste juge de tout (droits, plafond des espèces, imputation, remise en banque).

use ent_types::paiements_reglement::{ImputationDemandee, LigneSerie};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

/// Nature d'une pièce stockée.
pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "recu" => "Reçu",
        "quittance" => "Quittance",
        "annulation" => "Pièce d'annulation",
        _ => "Pièce",
    }
}

pub fn libelle_annulation(nature: &str) -> &'static str {
    match nature {
        "erreur_saisie" => "Annulé (erreur de saisie)",
        "cheque_impaye" => "Chèque impayé",
        _ => "Annulé",
    }
}

pub fn ton_annulation(annule: bool) -> TonEtat {
    if annule {
        TonEtat::Mal
    } else {
        TonEtat::Ok
    }
}

/// Compte rendu d'une série : ce qu'un premier envoi avait déjà enregistré est dit, pas recompté comme nouveau.
pub fn resume_serie(enregistres: usize, deja: usize, total_centimes: i64) -> String {
    let mut s = format!(
        "{enregistres} chèque(s) enregistré(s) pour {}",
        euros(total_centimes)
    );
    if deja > 0 {
        s.push_str(&format!(", dont {deja} déjà par un envoi précédent"));
    }
    s.push('.');
    s
}

/// Début de l'empreinte, pour l'œil ; la valeur entière se lit dans le reçu.
pub fn empreinte_courte(e: &str) -> String {
    e.chars().take(12).collect()
}

/// Parts désignées : une saisie par pièce, vide = pas de désignation. Au moins un euro de sens, jamais négatif.
pub fn parts_designees(saisies: &[(Uuid, String)]) -> Result<Vec<ImputationDemandee>, String> {
    let mut v = Vec::new();
    for (id, s) in saisies {
        if s.trim().is_empty() {
            continue;
        }
        let c = centimes_depuis_saisie(s)?;
        if c <= 0 {
            return Err("Une part désignée est strictement positive.".into());
        }
        v.push(ImputationDemandee {
            facture_id: *id,
            montant_centimes: c,
        });
    }
    Ok(v)
}

/// Saisie en série : une ligne par chèque, `Foyer ; montant ; n° de chèque ; tireur (facultatif)`. Le foyer se reconnaît à son
/// libellé, sans tenir compte de la casse ; deux foyers de même libellé sont refusés (ambiguïté).
pub fn analyser_serie(
    texte: &str,
    foyers: &[(Uuid, String)],
) -> Result<Vec<LigneSerie>, Vec<String>> {
    let mut lignes = Vec::new();
    let mut erreurs = Vec::new();
    for (i, brut) in texte.lines().enumerate() {
        let l = brut.trim();
        if l.is_empty() {
            continue;
        }
        let n = i + 1;
        let champs: Vec<&str> = l.split(';').map(str::trim).collect();
        if champs.len() < 2 || champs.len() > 4 {
            erreurs.push(format!(
                "Ligne {n} : foyer ; montant ; n° de chèque ; tireur."
            ));
            continue;
        }
        let trouves: Vec<&Uuid> = foyers
            .iter()
            .filter(|f| f.1.trim().to_lowercase() == champs[0].to_lowercase())
            .map(|f| &f.0)
            .collect();
        let foyer = match trouves.as_slice() {
            [] => {
                erreurs.push(format!("Ligne {n} : foyer « {} » inconnu.", champs[0]));
                continue;
            }
            [f] => **f,
            _ => {
                erreurs.push(format!(
                    "Ligne {n} : plusieurs foyers portent le nom « {} ».",
                    champs[0]
                ));
                continue;
            }
        };
        match centimes_depuis_saisie(champs[1]) {
            Ok(c) if c > 0 => lignes.push(LigneSerie {
                foyer_id: foyer,
                montant_centimes: c,
                reference: champs
                    .get(2)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string()),
                payeur_libelle: champs
                    .get(3)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string()),
            }),
            Ok(_) => erreurs.push(format!("Ligne {n} : montant strictement positif attendu.")),
            Err(e) => erreurs.push(format!("Ligne {n} : {e}")),
        }
    }
    if lignes.is_empty() && erreurs.is_empty() {
        erreurs.push("Aucun chèque saisi.".into());
    }
    if erreurs.is_empty() {
        Ok(lignes)
    } else {
        Err(erreurs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serie_renvoyee_le_dit() {
        assert!(!resume_serie(3, 0, 30_000).contains("déjà"));
        assert!(resume_serie(3, 2, 30_000).contains("dont 2 déjà"));
    }

    fn f(n: u128, nom: &str) -> (Uuid, String) {
        (Uuid::from_u128(n), nom.into())
    }

    #[test]
    fn la_serie_reconnait_les_foyers_et_les_montants() {
        let foyers = [f(1, "Famille Martin"), f(2, "Famille Durand")];
        let l = analyser_serie(
            "famille martin ; 125,50 ; 4512\nFamille Durand;80;;Grand-mère\n\n",
            &foyers,
        )
        .unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(
            (l[0].foyer_id, l[0].montant_centimes),
            (Uuid::from_u128(1), 12_550)
        );
        assert_eq!(l[0].reference.as_deref(), Some("4512"));
        assert_eq!(l[1].reference, None);
        assert_eq!(l[1].payeur_libelle.as_deref(), Some("Grand-mère"));
    }

    #[test]
    fn la_serie_signale_chaque_ligne_en_defaut() {
        let foyers = [f(1, "Martin"), f(2, "Dupont"), f(3, "Dupont")];
        let e = analyser_serie(
            "Inconnu;10\nMartin;abc\nMartin;0\nDupont;5\nMartin",
            &foyers,
        )
        .unwrap_err();
        assert_eq!(e.len(), 5);
        assert!(e[0].starts_with("Ligne 1") && e[3].contains("plusieurs foyers"));
        assert!(analyser_serie("   \n", &foyers).is_err());
    }

    #[test]
    fn les_parts_designees_ignorent_les_vides_et_refusent_le_nul() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let v = parts_designees(&[(a, "".into()), (b, "80,00".into())]).unwrap();
        assert_eq!(
            v,
            vec![ImputationDemandee {
                facture_id: b,
                montant_centimes: 8_000
            }]
        );
        assert!(parts_designees(&[(a, "0".into())]).is_err());
        assert!(parts_designees(&[(a, "x".into())]).is_err());
    }

    #[test]
    fn libelles_et_empreinte() {
        assert_eq!(libelle_nature("quittance"), "Quittance");
        assert_eq!(libelle_annulation("cheque_impaye"), "Chèque impayé");
        assert_eq!(empreinte_courte("0123456789abcdef0123"), "0123456789ab");
    }
}
