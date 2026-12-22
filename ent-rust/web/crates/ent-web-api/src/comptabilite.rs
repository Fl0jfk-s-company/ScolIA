//! Comptabilité (socle 48, lot CG1b) : routes `/comptabilite/*` d'`ent-api`. Droits, équilibre, période ouverte et
//! immuabilité sont décidés par le serveur ; ce client transporte.

use ent_types::comptabilite::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /comptabilite/entite` : l'entité comptable de l'établissement (404 tant qu'elle n'est pas créée).
    pub async fn cg_entite(&self) -> Result<EntiteDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/entite", None).await
    }

    /// `POST /comptabilite/entite`.
    pub async fn cg_creer_entite(&self, b: &CreerEntiteBody) -> Result<EntiteDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/entite", Some(corps(b)?))
            .await
    }

    /// `GET /comptabilite/exercices`.
    pub async fn cg_exercices(&self) -> Result<Vec<ExerciceDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/exercices", None)
            .await
    }

    /// `POST /comptabilite/exercices`.
    pub async fn cg_ouvrir_exercice(
        &self,
        b: &OuvrirExerciceBody,
    ) -> Result<ExerciceDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/exercices", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/exercices/{id}/integrite`.
    pub async fn cg_integrite(&self, exercice: Uuid) -> Result<IntegriteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/integrite"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/periodes/{id}/cloturer`.
    pub async fn cg_cloturer_periode(&self, periode: Uuid) -> Result<PeriodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/periodes/{periode}/cloturer"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/plan`.
    pub async fn cg_plan(&self) -> Result<Vec<CompteDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/plan", None).await
    }

    /// `POST /comptabilite/plan/comptes` : ajoute un sous-compte.
    pub async fn cg_ajouter_compte(&self, b: &AjouterCompteBody) -> Result<CompteDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/plan/comptes", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/plan/comptes/{numero}/actif` : active ou masque un compte.
    pub async fn cg_activer_compte(&self, numero: &str, actif: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/plan/comptes/{numero}/actif"),
            Some(json!({ "actif": actif })),
        )
        .await
    }

    /// `POST /comptabilite/tiers`.
    pub async fn cg_creer_tiers(&self, b: &CreerTiersBody) -> Result<TiersDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/tiers", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/operations-diverses` : saisie en brouillard.
    pub async fn cg_saisir_od(&self, b: &SaisirOdBody) -> Result<EcritureDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/operations-diverses",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/ecritures?exercice=…&etat=…&journal=…`.
    pub async fn cg_ecritures(
        &self,
        exercice: Uuid,
        etat: Option<&str>,
        journal: Option<&str>,
    ) -> Result<Vec<EcritureDto>, ApiError> {
        let mut chemin = format!("/comptabilite/ecritures?exercice={exercice}");
        if let Some(e) = etat {
            chemin.push_str(&format!("&etat={e}"));
        }
        if let Some(j) = journal {
            chemin.push_str(&format!("&journal={j}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /comptabilite/ecritures/valider` : tout ou rien.
    pub async fn cg_valider(&self, ids: Vec<Uuid>) -> Result<Vec<EcritureDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/ecritures/valider",
            Some(corps(&ValiderBody { ecriture_ids: ids })?),
        )
        .await
    }

    /// `POST /comptabilite/ecritures/{id}/contrepasser`.
    pub async fn cg_contrepasser(&self, id: Uuid, motif: &str) -> Result<EcritureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/ecritures/{id}/contrepasser"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /comptabilite/balance?exercice=…`.
    pub async fn cg_balance(&self, exercice: Uuid) -> Result<Vec<BalanceLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/balance?exercice={exercice}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/faits/finances` : comptabilise en brouillard les faits des finances de la période.
    pub async fn cg_comptabiliser_finances(
        &self,
        du: chrono::NaiveDate,
        au: chrono::NaiveDate,
    ) -> Result<RapportFaitsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/faits/finances",
            Some(corps(&ComptabiliserFinancesBody { du, au })?),
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/fec` : le fichier des écritures comptables et les anomalies du validateur.
    pub async fn cg_fec(&self, exercice: Uuid) -> Result<FecDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/fec"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/analytique/axes`.
    pub async fn cg_axes(&self) -> Result<Vec<AxeDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/analytique/axes", None)
            .await
    }

    /// `POST /comptabilite/analytique/initialiser` : pose les axes fixes d'une entité plus ancienne.
    pub async fn cg_analytique_initialiser(&self) -> Result<Vec<AxeDto>, ApiError> {
        self.appel(Methode::Post, "/comptabilite/analytique/initialiser", None)
            .await
    }

    /// `POST /comptabilite/analytique/sections`.
    pub async fn cg_creer_section(&self, b: &CreerSectionBody) -> Result<SectionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/analytique/sections",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/analytique/sections/{id}/actif`.
    pub async fn cg_activer_section(&self, id: Uuid, actif: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/analytique/sections/{id}/actif"),
            Some(json!({ "actif": actif })),
        )
        .await
    }

    /// `GET /comptabilite/analytique/realise?exercice=…&axe=…`.
    pub async fn cg_realise(&self, exercice: Uuid, axe: &str) -> Result<RealiseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/analytique/realise?exercice={exercice}&axe={axe}"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/budgets?exercice=…` : les versions du budget d'un exercice.
    pub async fn cg_budgets(&self, exercice: Uuid) -> Result<Vec<BudgetDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/budgets?exercice={exercice}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/budgets` : première version, ou décision modificative.
    pub async fn cg_creer_budget(&self, b: &CreerBudgetBody) -> Result<BudgetDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/budgets", Some(corps(b)?))
            .await
    }

    /// `GET /comptabilite/budgets/{id}`.
    pub async fn cg_budget(&self, id: Uuid) -> Result<BudgetDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/comptabilite/budgets/{id}"), None)
            .await
    }

    /// `GET /comptabilite/budgets/suivi?exercice=…` : voté, réalisé, disponible, taux.
    pub async fn cg_budget_suivi(&self, exercice: Uuid) -> Result<SuiviBudgetDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/budgets/suivi?exercice={exercice}"),
            None,
        )
        .await
    }

    /// `PUT /comptabilite/budgets/{id}/lignes` : fixe le montant d'un compte (0 retire la ligne).
    pub async fn cg_budget_ligne(
        &self,
        id: Uuid,
        b: &LigneBudgetBody,
    ) -> Result<BudgetDetailDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/budgets/{id}/lignes"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/budgets/{id}/proposer`.
    pub async fn cg_budget_proposer(&self, id: Uuid) -> Result<BudgetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/budgets/{id}/proposer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/budgets/{id}/renvoyer` : retour en brouillon.
    pub async fn cg_budget_renvoyer(&self, id: Uuid) -> Result<BudgetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/budgets/{id}/renvoyer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/budgets/{id}/voter`.
    pub async fn cg_budget_voter(
        &self,
        id: Uuid,
        b: &VoterBudgetBody,
    ) -> Result<BudgetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/budgets/{id}/voter"),
            Some(corps(b)?),
        )
        .await
    }

    /// `DELETE /comptabilite/budgets/{id}` : supprime un brouillon.
    pub async fn cg_budget_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/comptabilite/budgets/{id}"),
            None,
        )
        .await
    }

    // ── Immobilisations, subventions, fonds dédiés (lot CG10) ──

    /// `GET /comptabilite/immobilisations` : les biens en valeur.
    pub async fn cg_immobilisations(&self) -> Result<Vec<ImmobilisationDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/immobilisations", None)
            .await
    }

    /// `POST /comptabilite/immobilisations`.
    pub async fn cg_creer_immobilisation(
        &self,
        b: &CreerImmobilisationBody,
    ) -> Result<ImmobilisationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/immobilisations",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/immobilisations/{id}/plan`.
    pub async fn cg_plan_amortissement(&self, id: Uuid) -> Result<PlanAmortissementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/immobilisations/{id}/plan"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/immobilisations/{id}/sortir`.
    pub async fn cg_sortir_immobilisation(
        &self,
        id: Uuid,
        b: &SortirImmobilisationBody,
    ) -> Result<ImmobilisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/immobilisations/{id}/sortir"),
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /comptabilite/immobilisations/{id}` : corrige un bien sans dotation en vigueur.
    pub async fn cg_corriger_immobilisation(
        &self,
        id: Uuid,
        b: &CorrigerImmobilisationBody,
    ) -> Result<ImmobilisationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/immobilisations/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/immobilisations/{id}/dotations/{exercice_id}/annuler`.
    pub async fn cg_annuler_dotation(
        &self,
        id: Uuid,
        exercice: Uuid,
        motif: &str,
    ) -> Result<ImmobilisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/immobilisations/{id}/dotations/{exercice}/annuler"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /comptabilite/immobilisations/dotations` : dotations et quotes-parts d'un exercice, en brouillard.
    pub async fn cg_proposer_dotations(
        &self,
        exercice: Uuid,
    ) -> Result<RapportDotationsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/immobilisations/dotations",
            Some(json!({ "exercice_id": exercice })),
        )
        .await
    }

    /// `GET /comptabilite/subventions`.
    pub async fn cg_subventions(&self) -> Result<Vec<SubventionDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/subventions", None)
            .await
    }

    /// `POST /comptabilite/subventions`.
    pub async fn cg_creer_subvention(
        &self,
        b: &CreerSubventionBody,
    ) -> Result<SubventionDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/subventions", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/subventions/{id}/recevoir`.
    pub async fn cg_recevoir_subvention(
        &self,
        id: Uuid,
        b: &RecevoirSubventionBody,
    ) -> Result<SubventionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/subventions/{id}/recevoir"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/fonds-dedies?exercice=…`.
    pub async fn cg_fonds_dedies(&self, exercice: Uuid) -> Result<Vec<FondsDedieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/fonds-dedies?exercice={exercice}"),
            None,
        )
        .await
    }

    /// `PUT /comptabilite/fonds-dedies`.
    pub async fn cg_poser_fonds_dedie(
        &self,
        b: &FondsDedieBody,
    ) -> Result<FondsDedieDto, ApiError> {
        self.appel(Methode::Put, "/comptabilite/fonds-dedies", Some(corps(b)?))
            .await
    }
}
