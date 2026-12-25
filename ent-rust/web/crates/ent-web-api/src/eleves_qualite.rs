//! Service « qualité des fiches élèves » (socle 2, lots E9d et E9e) : file des propositions de
//! modification (E5) et doublons (E6). Routes `/eleves/propositions…` et `/eleves/doublons…`
//! d'`ent-api` ; droits, périmètre et règles de décision restent au serveur, ce client transporte.

use ent_types::fusion::{BilanDetectionDto, DoublonDto, NonDoublonBody};
use ent_types::propositions::{
    ChampSignalableDto, DecisionPropositionBody, DeposerPropositionBody, PropositionDto,
    ResultatDepotDto,
};
use uuid::Uuid;

use crate::communication::encoder_requete;
use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Chemin de la file des propositions (`statut` vide : toutes ; `limite` 0 : celle du serveur).
pub fn chemin_propositions(statut: &str, limite: u32) -> String {
    let mut p: Vec<String> = Vec::new();
    if !statut.trim().is_empty() {
        p.push(format!("statut={}", encoder_requete(statut.trim())));
    }
    if limite > 0 {
        p.push(format!("limite={limite}"));
    }
    if p.is_empty() {
        "/eleves/propositions".to_string()
    } else {
        format!("/eleves/propositions?{}", p.join("&"))
    }
}

impl ApiClient {
    /// `GET /eleves/{id}/propositions` : celles du déposant (famille, élève) ou de l'élève (secrétariat).
    pub async fn propositions_de_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<PropositionDto>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/propositions"), None)
            .await
    }

    /// `GET /eleves/{id}/propositions/champs` : ce que l'établissement ouvre à la famille.
    pub async fn champs_signalables_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ChampSignalableDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/propositions/champs"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/propositions` : dépose une proposition (jamais une modification directe).
    pub async fn deposer_proposition_eleve(
        &self,
        eleve: Uuid,
        corps: &DeposerPropositionBody,
    ) -> Result<ResultatDepotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/propositions"),
            Some(self::corps(corps)?),
        )
        .await
    }

    /// `POST /eleves/propositions/{id}/retrait` : le déposant retire sa proposition en attente (204).
    pub async fn retirer_proposition_eleve(&self, proposition: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/propositions/{proposition}/retrait"),
            None,
        )
        .await
    }

    /// `GET /eleves/propositions` : la file du secrétariat (personnel ayant le droit de traiter).
    pub async fn propositions_eleves(
        &self,
        statut: &str,
        limite: u32,
    ) -> Result<Vec<PropositionDto>, ApiError> {
        self.appel(Methode::Get, &chemin_propositions(statut, limite), None)
            .await
    }

    /// `POST /eleves/propositions/{id}/decision` : accepte les champs listés, refuse le reste.
    pub async fn decider_proposition_eleve(
        &self,
        proposition: Uuid,
        decision: &DecisionPropositionBody,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/propositions/{proposition}/decision"),
            Some(corps(decision)?),
        )
        .await
    }

    /// `GET /eleves/doublons` : paires d'élèves à comparer (score décroissant).
    pub async fn doublons_eleves(&self, limite: u32) -> Result<Vec<DoublonDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/doublons?limite={limite}"),
            None,
        )
        .await
    }

    /// `POST /eleves/doublons/detecter` : relance la détection (secrétariat, direction).
    pub async fn detecter_doublons_eleves(&self) -> Result<BilanDetectionDto, ApiError> {
        self.appel(Methode::Post, "/eleves/doublons/detecter", None)
            .await
    }

    /// `POST /eleves/doublons/non-doublon` : « ce sont bien deux élèves » (204).
    pub async fn declarer_non_doublon_eleves(
        &self,
        eleve_a: Uuid,
        eleve_b: Uuid,
        motif_code: &str,
    ) -> Result<(), ApiError> {
        let b = NonDoublonBody {
            eleve_a,
            eleve_b,
            motif_code: motif_code.to_string(),
        };
        self.appel::<()>(
            Methode::Post,
            "/eleves/doublons/non-doublon",
            Some(corps(&b)?),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemin_de_la_file() {
        assert_eq!(chemin_propositions("", 0), "/eleves/propositions");
        assert_eq!(
            chemin_propositions(" en_attente ", 100),
            "/eleves/propositions?statut=en_attente&limite=100"
        );
        assert_eq!(
            chemin_propositions("", 50),
            "/eleves/propositions?limite=50"
        );
    }
}
