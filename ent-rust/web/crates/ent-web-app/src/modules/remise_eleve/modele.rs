//! Logique pure de la remise d'un élève à l'accueil.

use ent_types::accueil::{PersonnesAutoriseesDto, RemiseSaisieDto};
use ent_web_api::ApiError;
use uuid::Uuid;

pub const MOTIFS: [(&str, &str); 5] = [
    ("fin_de_journee", "Fin de journée"),
    ("sortie_anticipee", "Sortie anticipée"),
    ("rendez_vous", "Rendez-vous"),
    ("maladie_famille", "Maladie ou motif familial"),
    ("autre", "Autre"),
];

/// Les motifs en options de liste (code, libellé).
pub fn options_motifs() -> Vec<(String, String)> {
    MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_motif(code: &str) -> &str {
    MOTIFS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(code)
}

/// Aucune remise possible : une interdiction sans personne identifiée est en vigueur.
pub fn bloquee(p: &PersonnesAutoriseesDto) -> bool {
    p.interdiction_sans_cible
}

/// La demande part même pour une personne « interdite » : le serveur refuse et trace le refus.
pub fn demande(
    eleve: Uuid,
    personne: &str,
    motif: &str,
    piece_verifiee: bool,
) -> Result<RemiseSaisieDto, String> {
    let personne_id =
        Uuid::parse_str(personne).map_err(|_| "Choisissez la personne.".to_string())?;
    if motif.is_empty() {
        return Err("Choisissez le motif.".into());
    }
    if !piece_verifiee {
        return Err("Vérifiez la pièce d'identité avant la remise.".into());
    }
    Ok(RemiseSaisieDto {
        eleve_id: eleve,
        personne_id,
        motif: motif.to_string(),
        piece_verifiee,
    })
}

/// Le refus d'une remise porte sa consigne : elle doit être lue telle quelle par l'accueil.
pub fn message_refus(e: &ApiError) -> Option<String> {
    match e {
        ApiError::Interdit(m) if m.starts_with("remise refusée") => {
            let mut c = m.chars();
            c.next()
                .map(|p| p.to_uppercase().collect::<String>() + c.as_str())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_piece_est_exigee() {
        let id = Uuid::nil().to_string();
        assert!(demande(Uuid::nil(), &id, "fin_de_journee", false).is_err());
        assert!(demande(Uuid::nil(), "", "fin_de_journee", true).is_err());
        assert!(demande(Uuid::nil(), &id, "fin_de_journee", true).is_ok());
    }

    #[test]
    fn le_refus_garde_la_consigne() {
        let e = ApiError::Interdit("remise refusée : prévenir la direction".into());
        assert_eq!(
            message_refus(&e).as_deref(),
            Some("Remise refusée : prévenir la direction")
        );
        assert_eq!(message_refus(&ApiError::Interdit("droit".into())), None);
    }
}
