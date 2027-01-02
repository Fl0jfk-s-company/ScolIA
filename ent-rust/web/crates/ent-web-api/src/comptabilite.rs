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

    /// `GET /comptabilite/regimes` : régime en vigueur de chaque fonction pendant le doublon.
    pub async fn cg_regimes(&self) -> Result<Vec<RegimeFonctionDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/regimes", None)
            .await
    }

    /// `PUT /comptabilite/regimes` (`comptabilite.parametrer`) : décide le régime d'une fonction.
    pub async fn cg_decider_regime(
        &self,
        b: &DecideRegimeBody,
    ) -> Result<Vec<RegimeFonctionDto>, ApiError> {
        self.appel(Methode::Put, "/comptabilite/regimes", Some(corps(b)?))
            .await
    }

    /// `GET /comptabilite/schemas` : schémas comptables (versions et lignes), en lecture seule.
    pub async fn cg_schemas(&self) -> Result<Vec<SchemaComptableDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/schemas", None)
            .await
    }

    /// `GET /comptabilite/exercices/{id}/inventaire` : livraisons sans facture proposées, lignes passées, arrêté, réglages.
    pub async fn cg_inventaire(&self, exercice: Uuid) -> Result<InventaireDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/inventaire"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/inventaire` : passe une écriture d'inventaire en brouillard.
    pub async fn cg_passer_inventaire(
        &self,
        exercice: Uuid,
        b: &PasserInventaireBody,
    ) -> Result<InventaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/inventaire"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/arrete`.
    pub async fn cg_arreter_comptes(
        &self,
        exercice: Uuid,
        b: &ArreterComptesBody,
    ) -> Result<InventaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/arrete"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/arrete/lever`.
    pub async fn cg_lever_arrete(
        &self,
        exercice: Uuid,
        motif: &str,
    ) -> Result<InventaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/arrete/lever"),
            Some(corps(&LeverArreteBody {
                motif: motif.to_string(),
            })?),
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/livre-inventaire`.
    pub async fn cg_livre_inventaire(
        &self,
        exercice: Uuid,
    ) -> Result<LivreInventaireDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/livre-inventaire"),
            None,
        )
        .await
    }

    /// `PUT /comptabilite/reglages-cloture` (`comptabilite.parametrer`).
    pub async fn cg_regler_cloture(
        &self,
        b: &ReglagesCloture,
    ) -> Result<ReglagesCloture, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/reglages-cloture",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/ecritures/post-arrete` : écriture saisie après l'arrêté, avec son motif.
    pub async fn cg_saisir_post_arrete(&self, b: &PostArreteBody) -> Result<EcritureDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/ecritures/post-arrete",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/annexe`.
    pub async fn cg_annexe(&self, exercice: Uuid) -> Result<AnnexeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/annexe"),
            None,
        )
        .await
    }

    /// `PUT /comptabilite/exercices/{id}/annexe` : un texte de l'annexe.
    pub async fn cg_ecrire_annexe(
        &self,
        exercice: Uuid,
        b: &TexteAnnexeBody,
    ) -> Result<AnnexeDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/exercices/{exercice}/annexe"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/affectation` (`comptabilite.parametrer`).
    pub async fn cg_affecter_resultat(
        &self,
        exercice: Uuid,
        b: &AffecterResultatBody,
    ) -> Result<AnnexeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/affectation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/publication` (`comptabilite.exporter`).
    pub async fn cg_paquet_publication(
        &self,
        exercice: Uuid,
    ) -> Result<PaquetPublicationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/publication"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/contributions-volontaires`.
    pub async fn cg_recenser_contribution(
        &self,
        b: &ContributionVolontaireBody,
    ) -> Result<EcritureDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/contributions-volontaires",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/reprise-immobilisations`.
    pub async fn cg_reprendre_immobilisations(
        &self,
        exercice: Uuid,
        b: &ReprendreImmobilisationsBody,
    ) -> Result<RepriseImmobilisationsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/reprise-immobilisations"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/balance-n1` : nombre de comptes enregistrés.
    pub async fn cg_saisir_balance_n1(
        &self,
        exercice: Uuid,
        b: &BalanceN1Body,
    ) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/balance-n1"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/archive` : écritures validées, empreintes et sceaux (vérifiable hors ligne).
    pub async fn cg_archive(&self, exercice: Uuid) -> Result<ArchiveExerciceDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/archive"),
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

    /// `POST /comptabilite/budgets/{id}/variation` : scénario sur un brouillon.
    pub async fn cg_varier_budget(
        &self,
        id: Uuid,
        b: &VariationBudgetBody,
    ) -> Result<BudgetDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/budgets/{id}/variation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/budgets/{id}/presentation` : le document PDF du conseil.
    pub async fn cg_presentation_budget(&self, id: Uuid) -> Result<FichierBudgetDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/budgets/{id}/presentation"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/commande-publique` : compteur par famille d'achat.
    pub async fn cg_compteur_commande(&self) -> Result<CompteurCommandeDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/commande-publique", None)
            .await
    }

    pub async fn cg_regler_compteur_commande(
        &self,
        b: &ReglerCompteurBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/commande-publique",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_export_engagements(&self) -> Result<ExportEngagementsDto, ApiError> {
        self.appel(
            Methode::Get,
            "/comptabilite/commande-publique/engagements",
            None,
        )
        .await
    }

    pub async fn cg_attestation_service_fait(
        &self,
        id: Uuid,
    ) -> Result<FichierBudgetDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/commandes/{id}/service-fait"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/enveloppes` : celles du dernier exercice ouvert.
    pub async fn cg_enveloppes(&self) -> Result<EnveloppesDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/enveloppes", None)
            .await
    }

    pub async fn cg_creer_enveloppe(
        &self,
        b: &CreerEnveloppeBody,
    ) -> Result<EnveloppesDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/enveloppes", Some(corps(b)?))
            .await
    }

    pub async fn cg_virer_enveloppe(&self, b: &VirementEnveloppeBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/enveloppes/virements",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_rattacher_demande_enveloppe(
        &self,
        id: Uuid,
        b: &RattacherDemandeBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/enveloppes/{id}/demandes"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_demander_depassement(
        &self,
        id: Uuid,
        b: &DepassementEnveloppeBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/enveloppes/{id}/depassements"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_decider_depassement(
        &self,
        id: Uuid,
        b: &DeciderDepassementBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/enveloppes/depassements/{id}/decision"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/budgets/{id}/proposition`.
    pub async fn cg_budget_proposition(
        &self,
        id: Uuid,
        b: &PropositionBudgetBody,
    ) -> Result<PropositionBudgetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/budgets/{id}/proposition"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/budgets/{id}/lignes-en-lot`.
    pub async fn cg_budget_lignes_lot(
        &self,
        id: Uuid,
        b: &LignesBudgetLotBody,
    ) -> Result<BudgetDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/budgets/{id}/lignes-en-lot"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/enveloppes/repartition`.
    pub async fn cg_repartition_credits(
        &self,
        b: &RepartitionCreditsBody,
    ) -> Result<RepartitionCreditsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/enveloppes/repartition",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/enveloppes/repartition/creer`.
    pub async fn cg_creer_credits(&self, b: &CreerCreditsBody) -> Result<EnveloppesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/enveloppes/repartition/creer",
            Some(corps(b)?),
        )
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

    // ───────────── CG9b : lettrage, balance du cabinet, dossier de révision ─────────────

    /// `GET /comptabilite/lettrage/lignes?compte=…&tiers=…&etat=…` : lignes validées d'un compte.
    pub async fn cg_lignes_lettrables(
        &self,
        compte: &str,
        tiers: Option<&str>,
        etat: &str,
    ) -> Result<Vec<LigneLettrableDto>, ApiError> {
        let mut u = format!("/comptabilite/lettrage/lignes?compte={compte}&etat={etat}");
        if let Some(t) = tiers.filter(|t| !t.is_empty()) {
            u.push_str(&format!("&tiers={t}"));
        }
        self.appel(Methode::Get, &u, None).await
    }

    /// `GET /comptabilite/lettrage` : lots de lettrage.
    pub async fn cg_lettrages(
        &self,
        compte: Option<&str>,
        delettres: bool,
    ) -> Result<Vec<LettrageDto>, ApiError> {
        let mut u = format!("/comptabilite/lettrage?delettres={delettres}");
        if let Some(c) = compte.filter(|c| !c.is_empty()) {
            u.push_str(&format!("&compte={c}"));
        }
        self.appel(Methode::Get, &u, None).await
    }

    /// `POST /comptabilite/lettrage`.
    pub async fn cg_lettrer(&self, b: &LettrerBody) -> Result<LettrageDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/lettrage", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/lettrage/{id}/delettrer`.
    pub async fn cg_delettrer(&self, id: Uuid, b: &DelettrerBody) -> Result<LettrageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/lettrage/{id}/delettrer"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/lettrage/automatique` : propose, ou applique.
    pub async fn cg_lettrage_auto(
        &self,
        b: &LettrageAutoBody,
    ) -> Result<RapportLettrageAutoDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/lettrage/automatique",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/rapprochement-cabinet?exercice=…`.
    pub async fn cg_balances_cabinet(
        &self,
        exercice: Uuid,
    ) -> Result<Vec<BalanceCabinetDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/rapprochement-cabinet?exercice={exercice}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/rapprochement-cabinet` : importe la balance du cabinet.
    pub async fn cg_importer_balance_cabinet(
        &self,
        b: &ImporterBalanceCabinetBody,
    ) -> Result<BalanceCabinetDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/rapprochement-cabinet",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/rapprochement-cabinet/{id}` : écarts compte par compte.
    pub async fn cg_rapprochement_cabinet(
        &self,
        id: Uuid,
    ) -> Result<RapprochementCabinetDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/rapprochement-cabinet/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/rapprochement-cabinet/{id}/justifier`.
    pub async fn cg_justifier_ecart(
        &self,
        id: Uuid,
        b: &JustifierEcartBody,
    ) -> Result<RapprochementCabinetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/rapprochement-cabinet/{id}/justifier"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/rapprochement-cabinet/{id}/annuler`.
    pub async fn cg_annuler_balance_cabinet(
        &self,
        id: Uuid,
        b: &AnnulerBalanceCabinetBody,
    ) -> Result<BalanceCabinetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/rapprochement-cabinet/{id}/annuler"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/revision?exercice=…`.
    pub async fn cg_dossier_revision(
        &self,
        exercice: Uuid,
    ) -> Result<DossierRevisionDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/revision?exercice={exercice}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/revision/preparer`.
    pub async fn cg_preparer_revision(
        &self,
        b: &PreparerRevisionBody,
    ) -> Result<DossierRevisionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/revision/preparer",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/revision/viser`.
    pub async fn cg_viser_revision(
        &self,
        b: &VisaRevisionBody,
    ) -> Result<DossierRevisionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/revision/viser",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/etats/grand-livre?exercice=…&compte=…[&du=…][&au=…]`.
    pub async fn cg_grand_livre(
        &self,
        exercice: Uuid,
        compte: &str,
        du: Option<chrono::NaiveDate>,
        au: Option<chrono::NaiveDate>,
    ) -> Result<GrandLivreDto, ApiError> {
        let mut u = format!("/comptabilite/etats/grand-livre?exercice={exercice}&compte={compte}");
        if let Some(d) = du {
            u.push_str(&format!("&du={d}"));
        }
        if let Some(a) = au {
            u.push_str(&format!("&au={a}"));
        }
        self.appel(Methode::Get, &u, None).await
    }

    /// `GET /comptabilite/etats/journaux?exercice=…[&du=…][&au=…]`.
    pub async fn cg_journaux(
        &self,
        exercice: Uuid,
        du: Option<chrono::NaiveDate>,
        au: Option<chrono::NaiveDate>,
    ) -> Result<Vec<JournalRecapDto>, ApiError> {
        let mut u = format!("/comptabilite/etats/journaux?exercice={exercice}");
        if let Some(d) = du {
            u.push_str(&format!("&du={d}"));
        }
        if let Some(a) = au {
            u.push_str(&format!("&au={a}"));
        }
        self.appel(Methode::Get, &u, None).await
    }

    /// `GET /comptabilite/etats/balance?exercice=…[&au=…]`.
    pub async fn cg_balance_detaillee(
        &self,
        exercice: Uuid,
        au: Option<chrono::NaiveDate>,
    ) -> Result<BalanceDetailleeDto, ApiError> {
        let mut u = format!("/comptabilite/etats/balance?exercice={exercice}");
        if let Some(a) = au {
            u.push_str(&format!("&au={a}"));
        }
        self.appel(Methode::Get, &u, None).await
    }

    /// `GET /comptabilite/etats/balance-agee?exercice=…&au=…`.
    pub async fn cg_balance_agee(
        &self,
        exercice: Uuid,
        au: chrono::NaiveDate,
    ) -> Result<BalanceAgeeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/etats/balance-agee?exercice={exercice}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/preparation-cloture` : contrôles de pré-clôture et résultat provisoire (CG13a).
    pub async fn cg_preparer_cloture(&self, exercice: Uuid) -> Result<PreclotureDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/preparation-cloture"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/cloturer` : clôture définitive et à-nouveaux (CG13a).
    pub async fn cg_cloturer_exercice(
        &self,
        exercice: Uuid,
    ) -> Result<ClotureExerciceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/cloturer"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/comptes-annuels` : l'état figé, sinon la dernière version (CG13b).
    pub async fn cg_comptes_annuels(
        &self,
        exercice: Uuid,
    ) -> Result<Option<EtatAnnuelDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/comptes-annuels"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/comptes-annuels` : nouvelle version de travail (CG13b).
    pub async fn cg_generer_comptes_annuels(
        &self,
        exercice: Uuid,
    ) -> Result<EtatAnnuelDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/comptes-annuels"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/comptes-annuels/{id}/figer` (CG13b).
    pub async fn cg_figer_comptes_annuels(&self, etat: Uuid) -> Result<EtatAnnuelDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/comptes-annuels/{etat}/figer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/fec/enregistrer` : produit et conserve un FEC (empreinte figée).
    pub async fn cg_fec_enregistrer(&self, exercice: Uuid) -> Result<FecExportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/fec/enregistrer"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/fec/exports` : FEC conservés, sans contenu.
    pub async fn cg_fec_exports(&self, exercice: Uuid) -> Result<Vec<FecExportDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/fec/exports"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/fec/{id}` : un FEC conservé, relu à l'identique.
    pub async fn cg_fec_telecharger(&self, id: Uuid) -> Result<FecTelechargementDto, ApiError> {
        self.appel(Methode::Get, &format!("/comptabilite/fec/{id}"), None)
            .await
    }

    /// `POST /comptabilite/fec/{id}/annuler` : annulation motivée d'un FEC conservé.
    pub async fn cg_fec_annuler(&self, id: Uuid, motif: &str) -> Result<FecExportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fec/{id}/annuler"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn cg_journal_actes(&self) -> Result<Vec<ActeComptableDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/actes", None).await
    }

    /// `POST /comptabilite/exercices/{id}/sceller` (CG16a).
    pub async fn cg_sceller(&self, exercice: Uuid) -> Result<SceauDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/sceller"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/exercices/{id}/sceaux` : contrôle des sceaux (CG16a).
    pub async fn cg_controler_sceaux(
        &self,
        exercice: Uuid,
    ) -> Result<Vec<SceauControleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/exercices/{exercice}/sceaux"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/exercices/{id}/reprise` : balance d'ouverture à la bascule (CG18).
    pub async fn cg_reprendre_balance(
        &self,
        exercice: Uuid,
        b: &ReprendreBalanceBody,
    ) -> Result<RepriseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/reprise"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/analytique/synthese` : réalisé, unités et coûts de revient d'un axe (CG11).
    pub async fn cg_synthese(&self, exercice: Uuid, axe: &str) -> Result<SyntheseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/analytique/synthese?exercice={exercice}&axe={axe}"),
            None,
        )
        .await
    }

    /// `PUT /comptabilite/analytique/cles` (`comptabilite.parametrer`) : définit ou remplace une clé de répartition.
    pub async fn cg_definir_cle(&self, b: &DefinirCleBody) -> Result<CleRepartitionDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/analytique/cles",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/analytique/lignes/{id}/cle` (`comptabilite.saisir`) : applique une clé à une ligne en brouillard.
    pub async fn cg_appliquer_cle(&self, ligne: Uuid, cle_code: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/analytique/lignes/{ligne}/cle"),
            Some(corps(&AppliquerCleBody {
                cle_code: cle_code.to_string(),
            })?),
        )
        .await
    }

    /// `PUT /comptabilite/analytique/lignes/{id}` (`comptabilite.saisir`) : remplace la ventilation d'une ligne en brouillard.
    pub async fn cg_repartir_ligne(
        &self,
        ligne: Uuid,
        parts: Vec<PartAnalytiqueBody>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/analytique/lignes/{ligne}"),
            Some(corps(&RepartirLigneBody { parts })?),
        )
        .await
    }

    /// `GET /comptabilite/analytique/cles` (CG11).
    pub async fn cg_cles(&self) -> Result<Vec<CleRepartitionDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/analytique/cles", None)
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
