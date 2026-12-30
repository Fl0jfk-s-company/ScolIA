use ent_types::documents_pieces::{DemanderPieceBody, DemandesCreeesDto};

pub const MOTIFS_REFUS: [(&str, &str); 6] = [
    ("illisible", "Illisible"),
    ("incomplet", "Incomplète"),
    ("perime", "Périmée"),
    ("ne_correspond_pas", "Ne correspond pas à la personne"),
    ("mauvais_document", "Ce n'est pas le bon document"),
    ("autre", "Autre (préciser)"),
];

pub fn libelle_refus(code: &str) -> &'static str {
    if code == "analyse" {
        return "le fichier n'a pas pu être lu, envoyez-le à nouveau";
    }
    MOTIFS_REFUS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("à déposer de nouveau", |(_, l)| l)
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "a_fournir" => "À fournir",
        "en_analyse" => "Reçue, analyse en cours",
        "a_controler" => "Reçue, à contrôler",
        "refusee" => "Refusée",
        "perimee" => "Périmée",
        _ => "En attente",
    }
}

/// Corps de la demande sans destinataires ; le serveur revérifie tout.
pub fn saisie_demande(
    type_code: &str,
    motif: &str,
    echeance: &str,
    obligatoire: bool,
) -> Result<DemanderPieceBody, String> {
    if type_code.is_empty() {
        return Err("Choisissez la pièce.".into());
    }
    let motif = motif.trim();
    if !(3..=300).contains(&motif.chars().count()) {
        return Err("Le motif fait de 3 à 300 caractères.".into());
    }
    let echeance = match echeance.trim() {
        "" => None,
        d => Some(
            d.parse()
                .map_err(|_| "Date limite non comprise.".to_string())?,
        ),
    };
    Ok(DemanderPieceBody {
        type_code: type_code.into(),
        eleve_ids: Vec::new(),
        motif: motif.into(),
        echeance,
        obligatoire,
    })
}

pub fn bilan_demande(r: &DemandesCreeesDto) -> String {
    let mut s = format!("{} demande(s) envoyée(s)", r.creees);
    if r.deja_ouvertes > 0 {
        s.push_str(&format!(", {} déjà en cours", r.deja_ouvertes));
    }
    if r.deja_au_dossier > 0 {
        s.push_str(&format!(
            ". {} élève(s) ont déjà une pièce valable au dossier",
            r.deja_au_dossier
        ));
    }
    s.push('.');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_saisie_est_controlee() {
        assert!(saisie_demande("", "motif", "", true).is_err());
        assert!(saisie_demande("assurance", "a", "", true).is_err());
        assert!(saisie_demande("assurance", "Sortie", "demain", true).is_err());
        let b = saisie_demande("assurance", " Sortie ", "2027-01-15", true).unwrap();
        assert_eq!(b.motif, "Sortie");
        assert!(b.echeance.is_some());
    }
}
