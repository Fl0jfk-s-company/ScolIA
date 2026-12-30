//! Taxe d'apprentissage et conseil de perfectionnement du CFA partenaire (socle 51, lot PBA12-M1) :
//! `/apprentissage/taxe/*` et `/apprentissage/conseil/*`. Le serveur juge le droit `postbac.unites` et toutes les règles ; ce client ne
//! fait que transporter. Les montants sont en centimes. Aucune donnée d'apprenant (R-PBA38).

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HabilitationTaxeApi {
    pub id: Uuid,
    pub campagne: i16,
    pub statut: String,
    pub deposee_le: Option<NaiveDate>,
    pub decision_le: Option<NaiveDate>,
    pub reference: Option<String>,
    pub preuve_objet_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VersementTaxeApi {
    pub id: Uuid,
    pub campagne: i16,
    pub verseur_libelle: String,
    pub verseur_siret: Option<String>,
    pub unite_id: Option<Uuid>,
    pub montant_annonce_centimes: i64,
    pub annonce_le: NaiveDate,
    pub reference: Option<String>,
    pub recu_le: Option<NaiveDate>,
    pub montant_recu_centimes: Option<i64>,
    /// Reçu moins annoncé ; absent tant que le versement n'est pas reçu.
    pub ecart_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanTaxeApi {
    pub campagne: i16,
    pub annonce_centimes: i64,
    pub annonce_recus_centimes: i64,
    pub recu_centimes: i64,
    pub ecart_centimes: i64,
    pub en_attente: i64,
    pub en_attente_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReunionPerfectionnementApi {
    pub id: Uuid,
    pub cfa_partenaire_id: Uuid,
    pub reunion_le: NaiveDate,
    pub objet: String,
    pub compte_rendu_objet_id: Option<Uuid>,
    /// Instance du socle 46 rattachée (facultatif).
    pub instance_id: Option<Uuid>,
    pub annulee_le: Option<NaiveDate>,
    pub participants: i64,
    pub presents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParticipantPerfectionnementApi {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub qualite: String,
    pub presence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConvocationInstanceApi {
    pub convoquees: usize,
    pub ignorees: usize,
}

impl ApiClient {
    pub async fn taxe_campagnes(&self) -> Result<Vec<HabilitationTaxeApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/taxe/campagnes", None)
            .await
    }

    pub async fn taxe_ouvrir_campagne(&self, campagne: i16) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/taxe/campagnes",
            Some(serde_json::json!({ "campagne": campagne })),
        )
        .await
    }

    pub async fn taxe_deposer(
        &self,
        campagne: i16,
        deposee_le: NaiveDate,
        reference: Option<&str>,
        preuve: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/taxe/campagnes/{campagne}/deposer"),
            Some(serde_json::json!({ "deposee_le": deposee_le, "reference": reference, "preuve_objet_id": preuve })),
        )
        .await
    }

    pub async fn taxe_decider(
        &self,
        campagne: i16,
        habilitee: bool,
        decision_le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/taxe/campagnes/{campagne}/decider"),
            Some(serde_json::json!({ "habilitee": habilitee, "decision_le": decision_le })),
        )
        .await
    }

    pub async fn taxe_versements(&self, campagne: i16) -> Result<Vec<VersementTaxeApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/taxe/campagnes/{campagne}/versements"),
            None,
        )
        .await
    }

    pub async fn taxe_bilan(&self, campagne: i16) -> Result<BilanTaxeApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/taxe/campagnes/{campagne}/bilan"),
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn taxe_annoncer_versement(
        &self,
        campagne: i16,
        verseur: &str,
        siret: Option<&str>,
        unite: Option<Uuid>,
        montant_centimes: i64,
        annonce_le: NaiveDate,
        reference: Option<&str>,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/taxe/versements",
            Some(serde_json::json!({
                "campagne": campagne, "verseur_libelle": verseur, "verseur_siret": siret, "unite_id": unite,
                "montant_centimes": montant_centimes, "annonce_le": annonce_le, "reference": reference,
            })),
        )
        .await
    }

    pub async fn taxe_recevoir_versement(
        &self,
        versement: Uuid,
        recu_le: NaiveDate,
        montant_centimes: i64,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/taxe/versements/{versement}/recevoir"),
            Some(serde_json::json!({ "recu_le": recu_le, "montant_centimes": montant_centimes })),
        )
        .await
    }

    pub async fn taxe_rappel(
        &self,
        campagne: i16,
        rappel_le: chrono::NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/taxe/campagnes/{campagne}/rappel"),
            Some(serde_json::json!({ "rappel_le": rappel_le })),
        )
        .await
    }

    pub async fn conseil_reunions(&self) -> Result<Vec<ReunionPerfectionnementApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/conseil/reunions", None)
            .await
    }

    pub async fn conseil_creer_reunion(
        &self,
        cfa: Uuid,
        reunion_le: NaiveDate,
        objet: &str,
        instance: Option<Uuid>,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/conseil/reunions",
            Some(serde_json::json!({ "cfa_partenaire_id": cfa, "reunion_le": reunion_le, "objet": objet, "instance_id": instance })),
        )
        .await
    }

    pub async fn conseil_completer_reunion(
        &self,
        reunion: Uuid,
        objet: &str,
        compte_rendu: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/conseil/reunions/{reunion}/completer"),
            Some(serde_json::json!({ "objet": objet, "compte_rendu_objet_id": compte_rendu })),
        )
        .await
    }

    pub async fn conseil_annuler_reunion(
        &self,
        reunion: Uuid,
        le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/conseil/reunions/{reunion}/annuler"),
            Some(serde_json::json!({ "le": le })),
        )
        .await
    }

    pub async fn conseil_participants(
        &self,
        reunion: Uuid,
    ) -> Result<Vec<ParticipantPerfectionnementApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/conseil/reunions/{reunion}/participants"),
            None,
        )
        .await
    }

    pub async fn conseil_convoquer(
        &self,
        reunion: Uuid,
        personne: Uuid,
        qualite: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/conseil/reunions/{reunion}/participants"),
            Some(serde_json::json!({ "personne_id": personne, "qualite": qualite })),
        )
        .await
    }

    /// Convoque les membres en exercice de l'instance rattachée ; rend (convoquées, ignorées).
    pub async fn conseil_convoquer_instance(
        &self,
        reunion: Uuid,
        qualite: &str,
    ) -> Result<ConvocationInstanceApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/conseil/reunions/{reunion}/convoquer-instance"),
            Some(serde_json::json!({ "qualite": qualite })),
        )
        .await
    }

    pub async fn conseil_presence(
        &self,
        reunion: Uuid,
        personne: Uuid,
        presence: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/conseil/reunions/{reunion}/presence"),
            Some(serde_json::json!({ "personne_id": personne, "presence": presence })),
        )
        .await
    }
}

/// Publipostage des entreprises partenaires (CSV, sans donnée d'apprenant).
pub fn lien_campagne_entreprises(campagne: i16) -> String {
    format!(
        "{}/apprentissage/taxe/campagnes/{campagne}/entreprises",
        crate::PREFIXE_RELAIS
    )
}

/// Lettre de remerciement d'un versement reçu (PDF).
pub fn lien_remerciement_taxe(versement: Uuid) -> String {
    format!(
        "{}/apprentissage/taxe/versements/{versement}/remerciement",
        crate::PREFIXE_RELAIS
    )
}
