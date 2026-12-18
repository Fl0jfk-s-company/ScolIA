//! Export de travail Notanet (non officiel) — CSV ; n'est **pas** un fichier Notanet (socle 9, X0).
//! Formats officiels : socles 22, 23, 37, 38, 50 sur le moteur d'exports du socle 9 (X7).

use crate::csv_travail::cellule_csv;
use crate::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct LigneNotanet {
    pub ine: String,
    pub nom: String,
    pub prenom: String,
    pub matiere: String,
    /// Valeur publiée telle quelle (aucun recalcul d'échelle, EX0 XD3).
    pub note: f64,
    /// Barème publié de la note.
    pub sur: f64,
}

pub fn render_notanet_csv(lignes: &[LigneNotanet]) -> String {
    let mut out = String::from("ine;nom;prenom;matiere;note;sur\n");
    for l in lignes {
        out.push_str(&format!(
            "{};{};{};{};{};{}\n",
            cellule_csv(&l.ine),
            cellule_csv(&l.nom),
            cellule_csv(&l.prenom),
            cellule_csv(&l.matiere),
            l.note,
            l.sur
        ));
    }
    out
}

#[derive(Debug, Clone)]
pub struct ExporterNotanet {
    pub etablissement_id: Uuid,
    pub periode_id: Uuid,
    pub classe: String,
}

pub fn plan_exporter_notanet(cmd: ExporterNotanet) -> Result<ExporterNotanet, DomainError> {
    if cmd.etablissement_id.is_nil() || cmd.periode_id.is_nil() {
        return Err(DomainError::Event(
            ent_events::EventBusError::MissingEtablissement,
        ));
    }
    if cmd.classe.trim().is_empty() {
        return Err(DomainError::NotFound);
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv() {
        assert!(render_notanet_csv(&[]).starts_with("ine;nom;"));
    }

    #[test]
    fn la_note_publiee_n_est_jamais_remise_sur_20() {
        let l = LigneNotanet {
            ine: "1".into(),
            nom: "A".into(),
            prenom: "B".into(),
            matiere: "MATH".into(),
            note: 7.5,
            sur: 10.0,
        };
        let csv = render_notanet_csv(&[l]);
        assert!(csv.ends_with("MATH;7.5;10\n"), "{csv}");
        assert!(csv.starts_with("ine;nom;prenom;matiere;note;sur\n"));
    }
}
