//! Logique d'écran pure.

use chrono::NaiveDate;
use ent_web_api::types_invitations::InvPersonneBody;

/// Une ligne par personne : « Prénom ; Nom », puis au choix une adresse e-mail et une date de naissance.
pub fn personnes_saisies(texte: &str) -> Result<Vec<InvPersonneBody>, String> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|ligne| {
            let mut c = ligne.split([';', '\t']).map(str::trim);
            let (Some(prenom), Some(nom)) = (c.next(), c.next()) else {
                return Err(format!("Ligne à compléter (prénom ; nom) : {ligne}"));
            };
            if prenom.is_empty() || nom.is_empty() {
                return Err(format!("Ligne à compléter (prénom ; nom) : {ligne}"));
            }
            let (mut email, mut naissance) = (None, None);
            for champ in c.filter(|c| !c.is_empty()) {
                if champ.contains('@') {
                    email = Some(champ.to_string());
                } else {
                    naissance = Some(
                        NaiveDate::parse_from_str(champ, "%d/%m/%Y")
                            .or_else(|_| NaiveDate::parse_from_str(champ, "%Y-%m-%d"))
                            .map_err(|_| format!("Date illisible (JJ/MM/AAAA) : {ligne}"))?,
                    );
                }
            }
            Ok(InvPersonneBody {
                prenom: prenom.into(),
                nom: nom.into(),
                naissance,
                email,
            })
        })
        .collect()
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "brouillon" => "Brouillon",
        "publie" => "Publié",
        "clos" => "Réponses closes",
        _ => "Autre",
    }
}

/// La nouvelle durée de conservation ferait-elle effacer l'événement dès la prochaine purge ?
pub fn effacement_immediat(fin: NaiveDate, mois: i32, aujourdhui: NaiveDate) -> bool {
    u32::try_from(mois)
        .ok()
        .and_then(|m| fin.checked_add_months(chrono::Months::new(m)))
        .is_some_and(|limite| limite <= aujourdhui)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies() {
        let l = personnes_saisies("Zoé ; Martin ; 02/03/2010\n\nLéo;Durand").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].naissance, NaiveDate::from_ymd_opt(2010, 3, 2));
        assert_eq!(l[1].naissance, None);
        assert!(personnes_saisies("Zoé").is_err());
        assert!(personnes_saisies("Zoé;Martin;hier").is_err());
    }

    #[test]
    fn conservation_raccourcie() {
        let j = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        assert!(effacement_immediat(j(1, 10), 2, j(3, 10)));
        assert!(!effacement_immediat(j(1, 10), 6, j(3, 10)));
    }
}
