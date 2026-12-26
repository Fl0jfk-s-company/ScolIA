//! Logique pure de la saisie d'une consommation à facturer (socle 24, F6) : contrôles et corps de la requête.

use chrono::NaiveDate;
use ent_web_api::types_finances::ConsommationBody;
use uuid::Uuid;

use crate::modules::finances::modele::centimes_depuis_saisie;

/// Quantité entière de 1 à 1 000 (borne du serveur).
pub fn quantite_depuis_saisie(s: &str) -> Result<i32, String> {
    match s.trim().parse::<i32>() {
        Ok(q) if (1..=1_000).contains(&q) => Ok(q),
        _ => Err("Quantité : un nombre entier de 1 à 1 000.".into()),
    }
}

fn date_facultative(s: &str, nom: &str) -> Result<Option<NaiveDate>, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.parse::<NaiveDate>()
        .map(Some)
        .map_err(|_| format!("{nom} : date au format AAAA-MM-JJ."))
}

#[allow(clippy::too_many_arguments)]
pub fn composer_consommation(
    source: &str,
    eleve: Option<Uuid>,
    article: &str,
    libelle: &str,
    quantite: &str,
    prix: &str,
    debut: &str,
    fin: &str,
) -> Result<ConsommationBody, String> {
    let eleve_id = eleve.ok_or("Choisissez l'élève concerné.")?;
    let article_id =
        Uuid::parse_str(article).map_err(|_| "Choisissez l'article à facturer.".to_string())?;
    let libelle = libelle.trim();
    if libelle.is_empty() {
        return Err("Le libellé qui figurera sur la facture est obligatoire.".into());
    }
    let (periode_debut, periode_fin) = (
        date_facultative(debut, "Début")?,
        date_facultative(fin, "Fin")?,
    );
    if let (Some(d), Some(f)) = (periode_debut, periode_fin) {
        if f < d {
            return Err("La fin de période précède son début.".into());
        }
    }
    let montant_unitaire_centimes = centimes_depuis_saisie(prix)?;
    if montant_unitaire_centimes == 0 {
        return Err("Le prix unitaire doit être supérieur à zéro.".into());
    }
    Ok(ConsommationBody {
        source: source.to_string(),
        eleve_id,
        article_id,
        libelle: libelle.to_string(),
        quantite: quantite_depuis_saisie(quantite)?,
        montant_unitaire_centimes,
        periode_debut,
        periode_fin,
    })
}

/// « 2 lignes ajoutées sur 1 facture » / « déjà enregistrée ».
pub fn phrase_resultat(creees: i64, deja: i64) -> String {
    match (creees, deja) {
        (0, d) if d > 0 => {
            "Cette consommation était déjà enregistrée : rien n'a été ajouté.".into()
        }
        (c, _) => format!("{c} ligne(s) ajoutée(s) à la facturation du foyer payeur."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ART: &str = "00000000-0000-0000-0000-000000000009";

    #[test]
    fn consommation_complete() {
        let b = composer_consommation(
            "manuel:1",
            Some(Uuid::nil()),
            ART,
            " Sortie piscine ",
            "2",
            "4,50",
            "2026-10-01",
            "",
        )
        .unwrap();
        assert_eq!((b.quantite, b.montant_unitaire_centimes), (2, 450));
        assert_eq!(b.libelle, "Sortie piscine");
        assert_eq!(b.periode_fin, None);
    }

    #[test]
    fn refus_clairs() {
        let c = |e: Option<Uuid>, a: &str, l: &str, q: &str, p: &str, d: &str, f: &str| {
            composer_consommation("s", e, a, l, q, p, d, f)
        };
        assert!(c(None, ART, "x", "1", "1", "", "").is_err());
        assert!(c(Some(Uuid::nil()), "", "x", "1", "1", "", "").is_err());
        assert!(c(Some(Uuid::nil()), ART, " ", "1", "1", "", "").is_err());
        assert!(c(Some(Uuid::nil()), ART, "x", "0", "1", "", "").is_err());
        assert!(c(Some(Uuid::nil()), ART, "x", "1", "0", "", "").is_err());
        assert!(c(
            Some(Uuid::nil()),
            ART,
            "x",
            "1",
            "1",
            "2026-10-05",
            "2026-10-01"
        )
        .is_err());
        assert!(c(Some(Uuid::nil()), ART, "x", "1", "1", "hier", "").is_err());
    }

    #[test]
    fn phrases() {
        assert!(phrase_resultat(0, 1).contains("déjà"));
        assert!(phrase_resultat(2, 0).starts_with("2 ligne"));
    }
}
