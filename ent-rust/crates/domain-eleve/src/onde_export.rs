//! Export de travail ONDE (non officiel) — CSV ; n'est **pas** un fichier ONDE (socle 9, X0).
//! Formats officiels : socles 22, 23, 37, 38, 50 sur le moteur d'exports du socle 9 (X7).

use crate::csv_travail::cellule_csv;
use crate::DomainError;
use chrono::NaiveDate;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct LigneOnde {
    pub ine: String,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: String,
    pub sexe: String,
    pub classe: String,
    pub mef: String,
}

pub fn render_onde_csv(lignes: &[LigneOnde]) -> String {
    let mut out = String::from("ine;nom;prenom;date_naissance;sexe;classe;mef\n");
    for l in lignes {
        out.push_str(&format!(
            "{};{};{};{};{};{};{}\n",
            cellule_csv(&l.ine),
            cellule_csv(&l.nom),
            cellule_csv(&l.prenom),
            cellule_csv(&l.date_naissance),
            cellule_csv(&l.sexe),
            cellule_csv(&l.classe),
            cellule_csv(&l.mef),
        ));
    }
    out
}

#[derive(Debug, Clone)]
pub struct ExporterOnde {
    pub etablissement_id: Uuid,
    pub classe: Option<String>,
    pub jour_reference: NaiveDate,
}

pub fn plan_exporter_onde(cmd: ExporterOnde) -> Result<ExporterOnde, DomainError> {
    if cmd.etablissement_id.is_nil() {
        return Err(DomainError::Event(
            ent_events::EventBusError::MissingEtablissement,
        ));
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header() {
        let csv = render_onde_csv(&[]);
        assert!(csv.starts_with("ine;nom;"));
    }
}
