//! Calculs purs de l'écran de cohabitation : lecture du fichier qui dit à qui va chaque facture.

use chrono::NaiveDate;
use ent_web_api::types_finances::DepotFactureExterneBody;

pub const MODELE_MANIFESTE: &str =
    "\u{feff}fichier;numero;nom;prenom;date_naissance;payeur_nom;payeur_prenom;libelle\nfacture_0001.pdf;;Dupont;Léa;04/05/2014;Dupont;Marc;Facture de septembre\n";

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .ok()
}

/// Une ligne du manifeste : le PDF attendu et ce qui désigne l'élève et le payeur (contenu vide, à remplir).
pub fn lire_manifeste(texte: &str) -> Result<Vec<DepotFactureExterneBody>, String> {
    let mut out = Vec::new();
    for (i, ligne) in texte.trim_start_matches('\u{feff}').lines().enumerate() {
        let c: Vec<&str> = ligne
            .split(';')
            .map(|c| c.trim().trim_matches('"').trim())
            .collect();
        if ligne.trim().is_empty() || (i == 0 && c[0].eq_ignore_ascii_case("fichier")) {
            continue;
        }
        let [fichier, numero, nom, prenom, naissance, payeur_nom, payeur_prenom, libelle] =
            c.as_slice()
        else {
            return Err(format!("Ligne {} : huit colonnes attendues.", i + 1));
        };
        let naissance = match *naissance {
            "" => None,
            s => Some(
                date(s).ok_or_else(|| format!("Ligne {} : date de naissance illisible.", i + 1))?,
            ),
        };
        if fichier.is_empty() || payeur_nom.is_empty() || libelle.is_empty() {
            return Err(format!(
                "Ligne {} : le fichier, le nom du payeur et le titre sont obligatoires.",
                i + 1
            ));
        }
        out.push(DepotFactureExterneBody {
            eleve_numero: numero.to_string(),
            eleve_nom: nom.to_string(),
            eleve_prenom: prenom.to_string(),
            eleve_naissance: naissance,
            payeur_nom: payeur_nom.to_string(),
            payeur_prenom: payeur_prenom.to_string(),
            libelle: libelle.to_string(),
            nom_fichier: fichier.to_string(),
            contenu_base64: String::new(),
        });
    }
    if out.is_empty() {
        return Err("Le fichier de correspondance ne contient aucune facture.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifeste_lu_et_refuse() {
        let l = lire_manifeste(MODELE_MANIFESTE).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].eleve_naissance, NaiveDate::from_ymd_opt(2014, 5, 4));
        assert!(lire_manifeste("a.pdf;1;Dupont").is_err());
        assert!(lire_manifeste("a.pdf;;D;L;hier;D;M;F").is_err());
        assert!(lire_manifeste("a.pdf;;D;L;;;M;F").is_err());
        assert!(lire_manifeste("fichier;numero\n").is_err());
    }
}
