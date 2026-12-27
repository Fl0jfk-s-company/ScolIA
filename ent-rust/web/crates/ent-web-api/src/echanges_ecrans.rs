//! Socle 9 : historique des imports, contrôle avant export, registre des exports et liens de téléchargement.

use ent_types::echanges_ecrans::{ExportTraceDto, LotImportResumeDto, PreControleExportDto};
use ent_types::inscriptions::LotImportDto;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

fn encoder(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Export de travail d'une classe sur une période : `quoi` vaut `lsl`, `lsun` ou `notanet`.
pub fn lien_export_periode(quoi: &str, classe: &str, periode: Uuid) -> String {
    let chemin = if quoi == "notanet" {
        "officiels/notanet-travail"
    } else {
        quoi
    };
    format!(
        "{PREFIXE_RELAIS}/exports/{chemin}?classe={}&periode_id={periode}",
        encoder(classe)
    )
}

pub fn lien_export_parcoursup(classe: &str, annee_scolaire: &str) -> String {
    format!(
        "{PREFIXE_RELAIS}/exports/parcoursup?classe={}&annee_scolaire={}",
        encoder(classe),
        encoder(annee_scolaire)
    )
}

/// Sans classe : tous les élèves.
pub fn lien_export_onde(classe: &str) -> String {
    if classe.is_empty() {
        format!("{PREFIXE_RELAIS}/exports/onde")
    } else {
        format!("{PREFIXE_RELAIS}/exports/onde?classe={}", encoder(classe))
    }
}

pub fn lien_export_oneroster() -> String {
    format!("{PREFIXE_RELAIS}/exports/oneroster.zip")
}

impl ApiClient {
    pub async fn imports_historique(&self) -> Result<Vec<LotImportResumeDto>, ApiError> {
        self.appel(Methode::Get, "/imports", None).await
    }

    pub async fn annuler_import(&self, lot: Uuid) -> Result<LotImportDto, ApiError> {
        self.appel(Methode::Post, &format!("/imports/{lot}/annuler"), None)
            .await
    }

    pub async fn exports_precontrole(
        &self,
        classe: &str,
    ) -> Result<PreControleExportDto, ApiError> {
        let chemin = if classe.is_empty() {
            "/exports/pre-controle".to_string()
        } else {
            format!("/exports/pre-controle?classe={}", encoder(classe))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn exports_registre(&self) -> Result<Vec<ExportTraceDto>, ApiError> {
        self.appel(Methode::Get, "/exports/registre", None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_parametres_sont_encodes() {
        assert!(lien_export_onde("CM2 A&B").ends_with("/exports/onde?classe=CM2%20A%26B"));
        assert!(lien_export_onde("").ends_with("/exports/onde"));
        assert!(lien_export_periode("notanet", "3A", Uuid::nil())
            .contains("/exports/officiels/notanet-travail?classe=3A"));
    }
}
