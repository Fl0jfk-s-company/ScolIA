//! Pilotage des stages (socle 39, lot ST11) : tableau, export, organismes, journal de recherche.

use ent_types::stages_pilotage::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn encoder(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn requete(f: &FiltrePilotageStages) -> String {
    let mut q = Vec::new();
    if let Some(p) = f.periode_id {
        q.push(format!("periode_id={p}"));
    }
    if let Some(c) = &f.classe {
        q.push(format!("classe={}", encoder(c)));
    }
    if q.is_empty() {
        String::new()
    } else {
        format!("?{}", q.join("&"))
    }
}

impl ApiClient {
    async fn pilotage_envoyer<T: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        chemin: &str,
        b: &T,
    ) -> Result<R, ApiError> {
        let b = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, chemin, Some(b)).await
    }

    pub async fn stages_pilotage(
        &self,
        f: &FiltrePilotageStages,
    ) -> Result<PilotageStagesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/pilotage{}", requete(f)),
            None,
        )
        .await
    }

    pub async fn stages_impact_edt(
        &self,
        f: &FiltreImpactEdtStages,
    ) -> Result<ImpactEdtStagesDto, ApiError> {
        let mut q = format!("periode_id={}", f.periode_id);
        if let Some(d) = f.du {
            q.push_str(&format!("&du={d}"));
        }
        if let Some(d) = f.au {
            q.push_str(&format!("&au={d}"));
        }
        self.appel(
            Methode::Get,
            &format!("/stages/pilotage/emploi-du-temps?{q}"),
            None,
        )
        .await
    }

    pub async fn stages_pilotage_export(
        &self,
        f: &FiltrePilotageStages,
    ) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/pilotage/export.csv{}", requete(f)))
            .await
    }

    pub async fn stages_historique_organismes(
        &self,
        code_postal: &str,
    ) -> Result<Vec<HistoriqueOrganismeDto>, ApiError> {
        let q = if code_postal.trim().is_empty() {
            String::new()
        } else {
            format!("?code_postal={}", encoder(code_postal.trim()))
        };
        self.appel(
            Methode::Get,
            &format!("/stages/pilotage/organismes{q}"),
            None,
        )
        .await
    }

    pub async fn stages_sollicitations(
        &self,
        organisme: Uuid,
    ) -> Result<Vec<SollicitationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/organismes/{organisme}/sollicitations"),
            None,
        )
        .await
    }

    pub async fn stages_solliciter(
        &self,
        organisme: Uuid,
        b: &SolliciterBody,
    ) -> Result<bool, ApiError> {
        self.pilotage_envoyer(&format!("/stages/organismes/{organisme}/sollicitations"), b)
            .await
    }

    pub async fn stages_repondre_sollicitation(
        &self,
        id: Uuid,
        b: &ReponseSollicitationBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .pilotage_envoyer(&format!("/stages/sollicitations/{id}/reponse"), b)
            .await?;
        Ok(())
    }

    pub async fn stages_mes_eleves_recherche(&self) -> Result<Vec<EleveRechercheDto>, ApiError> {
        self.appel(Methode::Get, "/stages/recherche/mes-eleves", None)
            .await
    }

    pub async fn stages_journal_recherche(
        &self,
        eleve: Uuid,
    ) -> Result<JournalRechercheDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/recherche/{eleve}"), None)
            .await
    }

    pub async fn stages_noter_demarche(
        &self,
        eleve: Uuid,
        b: &NoterDemarcheBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .pilotage_envoyer(&format!("/stages/recherche/{eleve}"), b)
            .await?;
        Ok(())
    }

    pub async fn stages_resultat_demarche(
        &self,
        eleve: Uuid,
        demarche: Uuid,
        b: &ResultatDemarcheBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .pilotage_envoyer(&format!("/stages/recherche/{eleve}/{demarche}/resultat"), b)
            .await?;
        Ok(())
    }
}
