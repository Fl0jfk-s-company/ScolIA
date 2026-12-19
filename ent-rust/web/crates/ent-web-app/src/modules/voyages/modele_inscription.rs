//! Inscription des familles (lot V14a), vue du porteur : lecture lisible. **Aucune règle métier** : places, critère,
//! ordre, tirage au sort, liste d'attente et promotion sont ceux du serveur ; l'écran ne fait que transmettre.

use ent_types::voyages::{InscriptionDto, OuvertureInscriptionSaisieDto};

pub const CRITERES: [(&str, &str); 2] = [
    ("date", "Premier arrivé, premier servi"),
    ("pedagogique", "Critère pédagogique"),
];

pub fn libelle_critere(c: &str) -> &'static str {
    match c {
        "date" => "Ordre des candidatures",
        "pedagogique" => "Critère pédagogique",
        _ => "Critère",
    }
}

pub fn libelle_mode(m: &str) -> &'static str {
    match m {
        "date" => "ordre des candidatures",
        "pedagogique" => "classement pédagogique",
        "tirage" => "tirage au sort",
        _ => "mode inconnu",
    }
}

/// Phrase d'état en tête de section.
pub fn phrase_etat(i: &InscriptionDto) -> String {
    let statut = if i.attribuee {
        format!(
            "Places attribuées ({})",
            i.attribuee_mode.as_deref().map(libelle_mode).unwrap_or("—")
        )
    } else if i.ferme {
        "Candidatures closes, places à attribuer".to_string()
    } else {
        "Candidatures ouvertes".to_string()
    };
    let critere = match (i.critere.as_str(), i.critere_libelle.as_deref()) {
        ("pedagogique", Some(l)) if !l.is_empty() => {
            format!("{} : {l}", libelle_critere(&i.critere))
        }
        (c, _) => libelle_critere(c).to_string(),
    };
    format!(
        "{statut} · {critere} · {} place(s), {} occupée(s), {} candidat(s), {} en liste d'attente",
        i.places, i.occupees, i.candidats, i.en_liste_attente
    )
}

/// Corps d'ouverture : un critère pédagogique doit être déclaré (le serveur revérifie).
pub fn composer_ouverture(
    critere: &str,
    libelle: &str,
) -> Result<OuvertureInscriptionSaisieDto, String> {
    let l = libelle.trim();
    match critere {
        "date" => Ok(OuvertureInscriptionSaisieDto {
            critere: "date".into(),
            critere_libelle: None,
        }),
        "pedagogique" if l.is_empty() => Err("Indiquez le critère pédagogique retenu.".into()),
        "pedagogique" => Ok(OuvertureInscriptionSaisieDto {
            critere: "pedagogique".into(),
            critere_libelle: Some(l.to_string()),
        }),
        _ => Err("Choisissez un critère.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vue() -> InscriptionDto {
        InscriptionDto {
            critere: "pedagogique".into(),
            critere_libelle: Some("Latinistes".into()),
            ferme: false,
            attribuee: false,
            attribuee_mode: None,
            places: 30,
            occupees: 0,
            candidats: 12,
            en_liste_attente: 0,
        }
    }

    #[test]
    fn phrase_ouverte() {
        let p = phrase_etat(&vue());
        assert!(
            p.contains("Candidatures ouvertes")
                && p.contains("Latinistes")
                && p.contains("12 candidat")
        );
    }

    #[test]
    fn phrase_attribuee() {
        let mut v = vue();
        v.attribuee = true;
        v.attribuee_mode = Some("tirage".into());
        assert!(phrase_etat(&v).contains("tirage au sort"));
    }

    #[test]
    fn ouverture_valide() {
        assert!(composer_ouverture("date", "").is_ok());
        assert!(composer_ouverture("pedagogique", "  ").is_err());
        assert_eq!(
            composer_ouverture("pedagogique", " X ")
                .unwrap()
                .critere_libelle
                .as_deref(),
            Some("X")
        );
        assert!(composer_ouverture("autre", "").is_err());
    }
}
