//! Socle 9 : historique des imports, contrôle avant export, registre des exports et liens de téléchargement.

use ent_types::echanges_ecrans::{
    AnnulationImportDto, CorrespondanceDto, DeciderEcartBody, EcartImportDto, ExportTraceDto,
    ImportAgendaBody, LeverGardeFouBody, LotImportResumeDto, PaquetChiffreDto,
    PreControleExportDto, RapportImportAgendaDto, RapprochementLigneDto, RapprocherBody,
    RetourBanqueBody, RetourBanqueDto, TransmissionDto,
};
use ent_types::inscriptions::LotImportDto;
use ent_types::sso::{SsoLienDto, SsoMotifBody, SsoRefusDto};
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

fn motif_sso(motif: &str) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(SsoMotifBody {
        motif: motif.to_string(),
    })
    .map_err(|e| ApiError::Decodage(e.to_string()))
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

pub fn lien_export_sds() -> String {
    format!("{PREFIXE_RELAIS}/exports/sds.zip")
}

pub fn lien_export_apple() -> String {
    format!("{PREFIXE_RELAIS}/exports/apple.zip")
}

impl ApiClient {
    /// ★ passkey récente : l'archive revient chiffrée avec son mot de passe.
    pub async fn exporter_reversibilite(&self, partie: &str) -> Result<PaquetChiffreDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/exports/reversibilite/{partie}"),
            None,
        )
        .await
    }

    pub async fn traces_eleve(&self, eleve: Uuid) -> Result<Vec<TransmissionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/exports/traces/eleves/{eleve}"),
            None,
        )
        .await
    }

    pub async fn mes_transmissions(&self) -> Result<Vec<TransmissionDto>, ApiError> {
        self.appel(Methode::Get, "/exports/mes-transmissions", None)
            .await
    }

    pub async fn sso_liens(&self) -> Result<Vec<SsoLienDto>, ApiError> {
        self.appel(Methode::Get, "/sso/liens", None).await
    }

    pub async fn sso_refus(&self) -> Result<Vec<SsoRefusDto>, ApiError> {
        self.appel(Methode::Get, "/sso/refus", None).await
    }

    /// `geste` : `suspendre`, `reactiver` ou `revoquer` (★ passkey récente).
    pub async fn sso_lien_geste(
        &self,
        lien: Uuid,
        geste: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sso/liens/{lien}/{geste}"),
            Some(motif_sso(motif)?),
        )
        .await
    }

    pub async fn sso_couper(&self, compte: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sso/comptes/{compte}/couper"),
            Some(motif_sso(motif)?),
        )
        .await
    }

    /// Défait un lot déjà appliqué : les fiches qui ont servi depuis sont gardées.
    pub async fn defaire_import(&self, lot: Uuid) -> Result<AnnulationImportDto, ApiError> {
        self.appel(Methode::Post, &format!("/imports/{lot}/defaire"), None)
            .await
    }

    pub async fn import_ecarts(&self, lot: Uuid) -> Result<Vec<EcartImportDto>, ApiError> {
        self.appel(Methode::Get, &format!("/imports/{lot}/ecarts"), None)
            .await
    }

    pub async fn decider_import_ecart(
        &self,
        lot: Uuid,
        b: &DeciderEcartBody,
    ) -> Result<(), ApiError> {
        let c = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/imports/{lot}/ecarts/decider"),
            Some(c),
        )
        .await
    }

    pub async fn import_rapprochements(
        &self,
        lot: Uuid,
    ) -> Result<Vec<RapprochementLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/imports/{lot}/rapprochements"),
            None,
        )
        .await
    }

    pub async fn rapprocher_ligne_import(&self, ligne: Uuid, meme: bool) -> Result<(), ApiError> {
        let c = serde_json::to_value(RapprocherBody { meme })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/imports/lignes/{ligne}/rapprochement"),
            Some(c),
        )
        .await
    }

    pub async fn import_correspondances(&self) -> Result<Vec<CorrespondanceDto>, ApiError> {
        self.appel(Methode::Get, "/imports/correspondances", None)
            .await
    }

    pub async fn oublier_correspondance(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/imports/correspondances/{id}/oublier"),
            None,
        )
        .await
    }

    /// ★ passkey récente.
    pub async fn lever_garde_fou(&self, lot: Uuid, motif: &str) -> Result<(), ApiError> {
        let c = serde_json::to_value(LeverGardeFouBody {
            motif: motif.to_string(),
        })
        .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, &format!("/imports/{lot}/garde-fou"), Some(c))
            .await
    }

    pub async fn noter_import_ecarts(&self, lot: Uuid) -> Result<i64, ApiError> {
        self.appel(Methode::Post, &format!("/imports/{lot}/ecarts"), None)
            .await
    }

    pub async fn traiter_retour_banque(
        &self,
        contenu: String,
    ) -> Result<RetourBanqueDto, ApiError> {
        let c = serde_json::to_value(RetourBanqueBody { contenu })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/banque/retours", Some(c)).await
    }

    pub async fn importer_agenda(
        &self,
        b: &ImportAgendaBody,
    ) -> Result<RapportImportAgendaDto, ApiError> {
        let c = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/imports/agenda", Some(c)).await
    }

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
