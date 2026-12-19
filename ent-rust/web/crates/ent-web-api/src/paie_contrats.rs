//! Socle 49 (paie), salariés et contrats : les routes `/rh/salaries/{id}/contrats`, `/rh/contrats/{id}/signature` et
//! `/rh/contrats/{id}/remunerations` d'`ent-api`, inchangées. Les corps `PreparerContratBody` et `SignerBody` ne sont que
//! désérialisables côté `ent-types` : le client les envoie en JSON construit à la main (mêmes noms de champs).

use chrono::NaiveDate;
use ent_types::paie_rh::{
    AvenantDto, ContratDto, DocumentRhDto, DossierDto, PieceAttendueDto, PieceDeposeeDto,
    RemunerationDto, SalarieDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/salaries/{id}/contrats` : les contrats d'un salarié, avec la quotité en vigueur (`rh.dossier.lire`).
    pub async fn rh_contrats(&self, salarie: Uuid) -> Result<Vec<ContratDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/contrats"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/contrats` : prépare un contrat, sans le signer (`rh.contrat.preparer`). `corps` : voir
    /// `PreparerContratBody` (le modèle d'écran le construit et le teste).
    pub async fn rh_preparer_contrat(
        &self,
        salarie: Uuid,
        corps: Value,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/contrats"),
            Some(corps),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/signature` : date des deux signatures, attestée par la direction (`rh.contrat.signer`).
    pub async fn rh_signer_contrat(
        &self,
        contrat: Uuid,
        signe_salarie_le: NaiveDate,
        signe_employeur_le: NaiveDate,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/signature"),
            Some(json!({ "signe_salarie_le": signe_salarie_le, "signe_employeur_le": signe_employeur_le })),
        )
        .await
    }

    /// `GET /rh/contrats/{id}/remunerations` : l'historique de la rémunération de référence (`paie.lire_remunerations`).
    pub async fn rh_remunerations(&self, contrat: Uuid) -> Result<Vec<RemunerationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/contrats/{contrat}/remunerations"),
            None,
        )
        .await
    }

    /// `POST /rh/contrats/{id}/remunerations` : fixe la rémunération à partir d'une date (`paie.remunerations.gerer`).
    pub async fn rh_fixer_remuneration(
        &self,
        contrat: Uuid,
        du: NaiveDate,
        salaire_base_mensuel_centimes: i64,
    ) -> Result<RemunerationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/remunerations"),
            Some(
                json!({ "du": du, "salaire_base_mensuel_centimes": salaire_base_mensuel_centimes }),
            ),
        )
        .await
    }

    /// `POST /rh/salaries` : fait d'un agent un salarié d'un employeur (`rh.dossier.gerer`). Le NIR est scellé par le
    /// serveur et n'est jamais renvoyé.
    pub async fn rh_enroler_salarie(
        &self,
        agent_id: Uuid,
        employeur_id: Uuid,
        matricule: &str,
        nir: &str,
    ) -> Result<SalarieDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/salaries",
            Some(json!({ "agent_id": agent_id, "employeur_id": employeur_id, "matricule": matricule, "nir": nir })),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/avenants` : prépare un avenant à un contrat signé (`rh.contrat.preparer`).
    pub async fn rh_preparer_avenant(
        &self,
        contrat: Uuid,
        corps: Value,
    ) -> Result<AvenantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/avenants"),
            Some(corps),
        )
        .await
    }

    /// `POST /rh/avenants/{id}/signature` : date de signature d'un avenant (`rh.contrat.signer`).
    pub async fn rh_signer_avenant(
        &self,
        avenant: Uuid,
        signe_le: NaiveDate,
    ) -> Result<AvenantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/avenants/{avenant}/signature"),
            Some(json!({ "signe_le": signe_le })),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/fin` : rupture ou arrivée du terme (`rh.dossier.gerer`).
    pub async fn rh_terminer_contrat(
        &self,
        contrat: Uuid,
        fin_le: NaiveDate,
        motif: &str,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/fin"),
            Some(json!({ "fin_le": fin_le, "motif": motif })),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/essai-renouvele` (204) : renouvelle la période d'essai jusqu'à `nouvelle_fin` (`rh.dossier.gerer`).
    pub async fn rh_renouveler_essai(
        &self,
        contrat: Uuid,
        nouvelle_fin: NaiveDate,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/contrats/{contrat}/essai-renouvele"),
                Some(json!({ "nouvelle_fin": nouvelle_fin })),
            )
            .await?;
        Ok(())
    }

    /// `POST /rh/contrats/{id}/annulation` (204) : annule un contrat encore « à signer » (`rh.contrat.preparer`).
    pub async fn rh_annuler_contrat(&self, contrat: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/contrats/{contrat}/annulation"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    /// `GET /rh/salaries/{id}/dossier` : pièces actives et complétude du dossier d'embauche (lecture journalisée).
    pub async fn rh_dossier(&self, salarie: Uuid) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/dossier"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/pieces` : rattache un document RH de l'agent au dossier (`rh.dossier.gerer`).
    pub async fn rh_deposer_piece(
        &self,
        salarie: Uuid,
        nature_piece: &str,
        document_id: Uuid,
        valide_du: Option<NaiveDate>,
        expire_le: Option<NaiveDate>,
    ) -> Result<PieceDeposeeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/pieces"),
            Some(json!({
                "nature_piece": nature_piece, "document_id": document_id,
                "valide_du": valide_du, "expire_le": expire_le,
            })),
        )
        .await
    }

    /// `DELETE /rh/salaries/{id}/pieces/{piece}` (204) : retire une pièce (tracé, jamais effacé) (`rh.dossier.gerer`).
    pub async fn rh_retirer_piece(&self, salarie: Uuid, piece: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Delete,
                &format!("/rh/salaries/{salarie}/pieces/{piece}"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `GET /rh/salaries/{id}/documents` : les documents RH de l'agent, sans contenu (`rh.dossier.lire`, lecture journalisée).
    pub async fn rh_documents_agent(&self, salarie: Uuid) -> Result<Vec<DocumentRhDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/documents"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/documents` (201) : téléverse un fichier comme document RH de l'agent (`rh.dossier.gerer`).
    /// Le contenu part en base64 ; le serveur contrôle le type par signature binaire.
    pub async fn rh_televerser_document(
        &self,
        salarie: Uuid,
        titre: &str,
        nom: &str,
        mime_type: &str,
        octets: &[u8],
    ) -> Result<DocumentRhDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/documents"),
            Some(json!({
                "titre": titre,
                "fichier": crate::depot_fichier(nom, mime_type, octets),
            })),
        )
        .await
    }

    /// `GET /rh/pieces-attendues?type_contrat=…` : les pièces attendues d'un type de contrat (`rh.dossier.lire` ou `rh.parametrer`).
    pub async fn rh_pieces_attendues(
        &self,
        type_contrat: &str,
    ) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/pieces-attendues?type_contrat={type_contrat}"),
            None,
        )
        .await
    }

    /// `PUT /rh/pieces-attendues` : remplace la liste des pièces attendues d'un type de contrat (`rh.parametrer`).
    pub async fn rh_parametrer_pieces(
        &self,
        type_contrat: &str,
        pieces: &[PieceAttendueDto],
    ) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Put,
            "/rh/pieces-attendues",
            Some(json!({ "type_contrat": type_contrat, "pieces": pieces })),
        )
        .await
    }
}
