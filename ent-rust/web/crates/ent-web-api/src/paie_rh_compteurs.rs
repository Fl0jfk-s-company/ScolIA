//! Socle 49 (paie) : congés et compteurs (RH3), recrutement et lien d'embauche (RH2). Types d'`ent-types::paie_rh`.

use chrono::NaiveDate;
use ent_types::paie_rh::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn rh_types_compteur(&self) -> Result<Vec<CompteurTypeDto>, ApiError> {
        self.appel(Methode::Get, "/rh/compteurs/types", None).await
    }

    pub async fn rh_regles_acquisition(&self) -> Result<Vec<RegleAcquisitionDto>, ApiError> {
        self.appel(Methode::Get, "/rh/compteurs/regles-acquisition", None)
            .await
    }

    pub async fn rh_definir_regle(
        &self,
        code: &str,
        du: NaiveDate,
        quantite_milli: i64,
        plafond_milli: Option<i64>,
        source: &str,
    ) -> Result<RegleAcquisitionDto, ApiError> {
        let corps = json!({
            "du": du, "quantite_mensuelle_milli": quantite_milli, "plafond_milli": plafond_milli,
            "assimile_absences": true, "source_texte": source,
        });
        self.appel(
            Methode::Put,
            &format!("/rh/compteurs/{code}/regle-acquisition"),
            Some(corps),
        )
        .await
    }

    pub async fn rh_reglages_compteurs_defaut(
        &self,
        depuis: Option<NaiveDate>,
    ) -> Result<Vec<RegleAcquisitionDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/compteurs/reglages-defaut",
            Some(json!({ "depuis": depuis })),
        )
        .await
    }

    pub async fn rh_passer_compteurs(&self) -> Result<PassageCompteursDto, ApiError> {
        self.appel(Methode::Post, "/rh/compteurs/passage", Some(json!({})))
            .await
    }

    pub async fn rh_acquerir_mois(&self, mois: NaiveDate) -> Result<AcquisitionMoisDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/acquisitions",
            Some(json!({ "mois": mois })),
        )
        .await
    }

    pub async fn rh_soldes(&self, salarie: Uuid) -> Result<Vec<SoldeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/compteurs"),
            None,
        )
        .await
    }

    pub async fn rh_mouvement_compteur(
        &self,
        salarie: Uuid,
        code: &str,
        origine: &str,
        date: NaiveDate,
        quantite_milli: i64,
        motif: Option<&str>,
    ) -> Result<SoldeDto, ApiError> {
        let corps = json!({ "origine": origine, "date": date, "quantite_milli": quantite_milli, "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/compteurs/{code}/mouvements"),
            Some(corps),
        )
        .await
    }

    pub async fn rh_regimes_temps(&self, contrat: Uuid) -> Result<Vec<RegimeTempsDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/contrats/{contrat}/regime-temps"),
            None,
        )
        .await
    }

    pub async fn rh_definir_regime_temps(
        &self,
        contrat: Uuid,
        du: NaiveDate,
        heures_annuelles_milli: Option<i64>,
    ) -> Result<RegimeTempsDto, ApiError> {
        let corps = json!({ "du": du, "annualise": heures_annuelles_milli.is_some(), "heures_annuelles_milli": heures_annuelles_milli });
        self.appel(
            Methode::Put,
            &format!("/rh/contrats/{contrat}/regime-temps"),
            Some(corps),
        )
        .await
    }

    pub async fn rh_proposer_regularisation(
        &self,
        regime: Uuid,
    ) -> Result<RegularisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/regimes-temps/{regime}/regularisation"),
            Some(json!({})),
        )
        .await
    }

    pub async fn rh_regularisations(
        &self,
        salarie: Uuid,
    ) -> Result<Vec<RegularisationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/regularisations"),
            None,
        )
        .await
    }

    pub async fn rh_decider_regularisation(
        &self,
        id: Uuid,
        accepter: bool,
        motif: Option<&str>,
    ) -> Result<RegularisationDto, ApiError> {
        let corps = json!({ "accepter": accepter, "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/rh/regularisations/{id}/decision"),
            Some(corps),
        )
        .await
    }

    pub async fn rh_candidats(&self, poste: Uuid) -> Result<Vec<CandidatDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/postes/{poste}/candidats"), None)
            .await
    }

    pub async fn rh_candidat_ajouter(
        &self,
        poste: Uuid,
        nom: &str,
        prenom: &str,
        contact: Option<&str>,
        recu_le: NaiveDate,
    ) -> Result<CandidatDto, ApiError> {
        let corps = json!({ "nom": nom, "prenom": prenom, "contact": contact, "recu_le": recu_le });
        self.appel(
            Methode::Post,
            &format!("/rh/postes/{poste}/candidats"),
            Some(corps),
        )
        .await
    }

    pub async fn rh_candidat_decider(&self, id: Uuid, retenu: bool) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/candidats/{id}/decision"),
                Some(json!({ "retenu": retenu })),
            )
            .await?;
        Ok(())
    }

    pub async fn rh_candidats_purger(&self) -> Result<i64, ApiError> {
        self.appel(Methode::Post, "/rh/candidats/purge", Some(json!({})))
            .await
    }

    pub async fn rh_attester_dpae(
        &self,
        contrat: Uuid,
        deposee_le: NaiveDate,
        accuse_ref: &str,
    ) -> Result<DpaeDto, ApiError> {
        let corps = json!({ "deposee_le": deposee_le, "accuse_ref": accuse_ref });
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/dpae"),
            Some(corps),
        )
        .await
    }

    pub async fn rh_titres_echeances(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<TitreSejourDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/titres-sejour/echeances?au={au}"),
            None,
        )
        .await
    }

    pub async fn rh_saisir_titre(
        &self,
        salarie: Uuid,
        type_titre: &str,
        valable_du: NaiveDate,
        expire_le: NaiveDate,
    ) -> Result<(), ApiError> {
        let corps =
            json!({ "type_titre": type_titre, "valable_du": valable_du, "expire_le": expire_le });
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/salaries/{salarie}/titre-sejour"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    pub async fn rh_requalification(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<AlerteRequalificationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/requalification/alertes?au={au}"),
            None,
        )
        .await
    }

    pub async fn rh_lien_embauche(&self, salarie: Uuid) -> Result<LienEmbaucheDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/lien-embauche"),
            Some(json!({})),
        )
        .await
    }

    pub async fn rh_embauche_reponses(
        &self,
        salarie: Uuid,
    ) -> Result<Vec<EmbaucheReponseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/embauche-reponses"),
            None,
        )
        .await
    }

    pub async fn embauche_consulter(&self, jeton: &str) -> Result<EmbaucheAccueilDto, ApiError> {
        self.appel(
            Methode::Post,
            "/public/rh/embauche/consulter",
            Some(json!({ "jeton": jeton })),
        )
        .await
    }

    /// `champs` : téléphone, courriel, adresse, personne à prévenir (nom, téléphone) ; vides ignorés par le serveur.
    pub async fn embauche_repondre(&self, jeton: &str, champs: [&str; 5]) -> Result<(), ApiError> {
        let [telephone, courriel, adresse, urgence_nom, urgence_telephone] = champs;
        let corps = json!({
            "jeton": jeton, "telephone": telephone, "courriel": courriel, "adresse": adresse,
            "urgence_nom": urgence_nom, "urgence_telephone": urgence_telephone,
        });
        let _: Value = self
            .appel(Methode::Post, "/public/rh/embauche/repondre", Some(corps))
            .await?;
        Ok(())
    }
}
