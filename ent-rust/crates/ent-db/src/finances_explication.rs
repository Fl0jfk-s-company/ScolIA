//! D'où vient une ligne de facture (socle 24, F7) : une phrase pour la famille, déduite à la lecture de la clé
//! d'origine et de la période. Rien n'est enregistré : les lignes déjà émises sont expliquées aussi.

use chrono::NaiveDate;

pub(crate) fn explication_ligne(
    source_cle: Option<&str>,
    categorie: Option<&str>,
    debut: Option<NaiveDate>,
    fin: Option<NaiveDate>,
) -> String {
    let periode = match (debut, fin) {
        (Some(d), Some(f)) => format!(
            " pour la période du {} au {}",
            d.format("%d/%m/%Y"),
            f.format("%d/%m/%Y")
        ),
        _ => String::new(),
    };
    let cle = source_cle.unwrap_or("");
    let texte = match cle.split(':').next().unwrap_or("") {
        "annuel" if cle.contains(":bourse:") => "Bourse ou aide déduite de vos frais",
        "annuel" if cle.contains(":red:") => "Réduction accordée par l'établissement",
        "annuel" => "Frais de l'année selon le tarif de votre enfant",
        "absence" => "Somme rendue pour des jours d'absence justifiée",
        "remise" => "Remise d'ordre : jours non pris (fermeture, stage ou voyage)",
        "sortie" => "Somme rendue à la suite du départ de l'élève",
        "regime" => "Ajustement à la suite d'un changement de régime",
        "regul" => "Régularisation demandée par la comptabilité",
        "bourse" => "Ajustement d'une bourse",
        "conso" => "Consommations enregistrées",
        "repas" => "Repas",
        "chgpayeur" => "Report à la suite d'un changement de payeur",
        "exc" => "Ligne exceptionnelle saisie par la comptabilité",
        "aide" => "Aide accordée par l'établissement",
        "relance" => "Frais de relance",
        _ => match categorie {
            Some("reduction") => "Réduction accordée par l'établissement",
            _ => "Ligne saisie par la comptabilité",
        },
    };
    format!("{texte}{periode}.")
}

#[cfg(test)]
mod tests {
    use super::explication_ligne;
    use chrono::NaiveDate;

    #[test]
    fn explique_selon_l_origine() {
        let d = NaiveDate::from_ymd_opt(2030, 11, 4);
        let f = NaiveDate::from_ymd_opt(2030, 11, 8);
        assert_eq!(
            explication_ligne(Some("remise:2030-11-04_2030-11-08:x"), Some("restauration"), d, f),
            "Remise d'ordre : jours non pris (fermeture, stage ou voyage) pour la période du 04/11/2030 au 08/11/2030."
        );
        assert!(
            explication_ligne(Some("annuel:2030-2031:e:bourse:b:f"), None, None, None)
                .starts_with("Bourse")
        );
        assert!(explication_ligne(None, None, None, None).starts_with("Ligne saisie"));
    }
}
