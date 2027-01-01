//! Service des finances (socle 2, lot S2-9) : routes `/finances/*` et `/scolarite/*`
//! d'`ent-api`. Droits, montants, répartition entre payeurs, émission, prélèvements,
//! rejets et relances sont décidés par le serveur ; ce client transporte.

use ent_types::finances::*;
use uuid::Uuid;

use crate::{transport, ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn parametres_finances(&self) -> Result<ParametresFinancesDto, ApiError> {
        self.appel(Methode::Get, "/finances/parametres", None).await
    }

    pub async fn modifier_parametres_finances(
        &self,
        b: &ParametresFinancesBody,
    ) -> Result<ParametresFinancesDto, ApiError> {
        self.appel(Methode::Put, "/finances/parametres", Some(corps(b)?))
            .await
    }

    pub async fn articles_finances(&self) -> Result<Vec<ArticleDto>, ApiError> {
        self.appel(Methode::Get, "/finances/articles", None).await
    }

    /// `GET /finances/reductions?annee=` : réductions d'une année scolaire (fratrie, personnel, autres).
    pub async fn reductions(&self, annee: &str) -> Result<Vec<ReductionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/reductions?annee={annee}"),
            None,
        )
        .await
    }

    /// `POST /finances/reductions` (201).
    pub async fn creer_reduction(&self, b: &ReductionBody) -> Result<ReductionDto, ApiError> {
        self.appel(Methode::Post, "/finances/reductions", Some(corps(b)?))
            .await
    }

    /// `POST /finances/reductions/{id}/eleves` : accorde une réduction `personnel` ou `autre` à un élève.
    pub async fn accorder_reduction(
        &self,
        id: Uuid,
        eleve_id: Uuid,
        du: Option<chrono::NaiveDate>,
        au: Option<chrono::NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/finances/reductions/{id}/eleves"),
            Some(corps(&EleveReductionBody { eleve_id, du, au })?),
        )
        .await
    }

    /// `GET /finances/echeancier-type?annee=` : dates d'échéance proposées aux familles pour l'année.
    pub async fn echeancier_type(&self, annee: &str) -> Result<EcheancierTypeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/echeancier-type?annee={annee}"),
            None,
        )
        .await
    }

    /// `PUT /finances/echeancier-type`.
    pub async fn poser_echeancier_type(
        &self,
        b: &EcheancierTypeDto,
    ) -> Result<EcheancierTypeDto, ApiError> {
        self.appel(Methode::Put, "/finances/echeancier-type", Some(corps(b)?))
            .await
    }

    pub async fn creer_article(&self, b: &ArticleBody) -> Result<ArticleDto, ApiError> {
        self.appel(Methode::Post, "/finances/articles", Some(corps(b)?))
            .await
    }

    pub async fn tarifs(&self, annee: &str) -> Result<Vec<TarifDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/tarifs?annee={annee}"),
            None,
        )
        .await
    }

    pub async fn creer_tarif(&self, b: &TarifBody) -> Result<TarifDto, ApiError> {
        self.appel(Methode::Post, "/finances/tarifs", Some(corps(b)?))
            .await
    }

    pub async fn generer_annee(
        &self,
        b: &GenerationBody,
    ) -> Result<RapportGenerationDto, ApiError> {
        self.appel(Methode::Post, "/finances/generation", Some(corps(b)?))
            .await
    }

    pub async fn factures_finances(
        &self,
        statut: Option<&str>,
    ) -> Result<Vec<FactureResumeDto>, ApiError> {
        let chemin = match statut {
            Some(s) => format!("/finances/factures?statut={s}"),
            None => "/finances/factures".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn facture_finances(&self, id: Uuid) -> Result<FactureDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/finances/factures/{id}"), None)
            .await
    }

    pub async fn emettre_factures(
        &self,
        factures: Vec<Uuid>,
    ) -> Result<RapportEmissionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/factures/emettre",
            Some(corps(&EmissionBody { factures })?),
        )
        .await
    }

    pub async fn creer_avoir(&self, id: Uuid, b: &AvoirBody) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/factures/{id}/avoir"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prelevements(
        &self,
        statut: Option<&str>,
    ) -> Result<Vec<PrelevementDto>, ApiError> {
        let chemin = match statut {
            Some(s) => format!("/finances/prelevements?statut={s}"),
            None => "/finances/prelevements".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn preparer_prelevements(
        &self,
        b: &PreparationBody,
    ) -> Result<RapportPreparationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/prelevements/preparer",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn modifier_mode_paiement(
        &self,
        foyer: Uuid,
        b: &ModePaiementBody,
    ) -> Result<CompteFoyerDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/finances/foyers/{foyer}/mode-paiement"),
            Some(corps(b)?),
        )
        .await
    }

    /// Ce que la préparation donnerait, sans rien créer.
    pub async fn apercu_prelevements(
        &self,
        b: &PreparationBody,
    ) -> Result<RapportPreparationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/prelevements/apercu",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn reporter_du_lot(&self, b: &ReportLotBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/prelevements/reporter",
            Some(corps(b)?),
        )
        .await
    }

    /// Lignes que la création du fichier retirera ou réduira.
    pub async fn controler_lot(
        &self,
        b: &ExportPrelevementsBody,
    ) -> Result<Vec<AjustementLotDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/prelevements/controle",
            Some(corps(b)?),
        )
        .await
    }

    /// Fichier de prélèvements (pain.008 XML ou CSV) : contenu brut.
    pub async fn exporter_prelevements(
        &self,
        b: &ExportPrelevementsBody,
    ) -> Result<String, ApiError> {
        let (statut, texte) = transport::envoyer(
            Methode::Post,
            &self.url("/finances/prelevements/export"),
            self.auth(),
            Some(corps(b)?),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(texte)
        } else {
            Err(ApiError::depuis_statut(statut, texte))
        }
    }

    pub async fn constater_execution(
        &self,
        b: &ExecutionBody,
    ) -> Result<RapportExecutionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/prelevements/execution",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn traiter_rejet(&self, prelevement: Uuid, code: &str) -> Result<RejetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/prelevements/{prelevement}/rejet"),
            Some(corps(&RejetBody { code: code.into() })?),
        )
        .await
    }

    pub async fn rejets(&self) -> Result<Vec<RejetDto>, ApiError> {
        self.appel(Methode::Get, "/finances/rejets", None).await
    }

    pub async fn enregistrer_reglement(&self, b: &ReglementBody) -> Result<ReglementDto, ApiError> {
        self.appel(Methode::Post, "/finances/reglements", Some(corps(b)?))
            .await
    }

    pub async fn compte_foyer(&self, foyer: Uuid) -> Result<CompteFoyerDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/foyers/{foyer}/compte"),
            None,
        )
        .await
    }

    pub async fn relances(&self, statut: Option<&str>) -> Result<Vec<RelanceDto>, ApiError> {
        let chemin = match statut {
            Some(s) => format!("/finances/relances?statut={s}"),
            None => "/finances/relances".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn proposer_relances(&self) -> Result<RapportRelancesDto, ApiError> {
        self.appel(Methode::Post, "/finances/relances/proposer", None)
            .await
    }

    /// Confirmation humaine (`true`) ou annulation d'une relance proposée.
    pub async fn decider_relance(&self, id: Uuid, confirmer: bool) -> Result<RelanceDto, ApiError> {
        let action = if confirmer { "confirmer" } else { "annuler" };
        self.appel(
            Methode::Post,
            &format!("/finances/relances/{id}/{action}"),
            None,
        )
        .await
    }

    /// Propose à la famille de se faire aider (avis sans montant).
    pub async fn orienter_vers_aide(&self, foyer: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/finances/foyers/{foyer}/orientation-sociale"),
            None,
        )
        .await
    }

    pub async fn periodes_comptables(&self) -> Result<PeriodesComptablesDto, ApiError> {
        self.appel(Methode::Get, "/finances/periodes", None).await
    }

    pub async fn clore_periode(&self, mois: chrono::NaiveDate) -> Result<(), ApiError> {
        let b = PeriodeBody {
            mois,
            motif: String::new(),
        };
        self.appel::<()>(Methode::Post, "/finances/periodes/clore", Some(corps(&b)?))
            .await
    }

    pub async fn rouvrir_periode(
        &self,
        mois: chrono::NaiveDate,
        motif: String,
    ) -> Result<(), ApiError> {
        let b = PeriodeBody { mois, motif };
        self.appel::<()>(
            Methode::Post,
            "/finances/periodes/rouvrir",
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn produits_d_avance(
        &self,
        arret: chrono::NaiveDate,
    ) -> Result<ProduitsAvanceDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/finances/produits-d-avance?arret={}",
                arret.format("%Y-%m-%d")
            ),
            None,
        )
        .await
    }

    pub async fn exports_comptables(&self) -> Result<Vec<ExportComptableDto>, ApiError> {
        self.appel(Methode::Get, "/finances/exports-comptables", None)
            .await
    }

    /// `GET /scolarite/eleves/{id}/sortie/apercu?date=` : ce qu'une sortie à cette date proposerait (lecture seule).
    pub async fn apercu_sortie(
        &self,
        eleve: Uuid,
        date: chrono::NaiveDate,
    ) -> Result<ApercuSortieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/scolarite/eleves/{eleve}/sortie/apercu?date={date}"),
            None,
        )
        .await
    }

    /// `POST /scolarite/eleves/{id}/sortie/arret-prelevements?date=` : annule les prélèvements « prévus » des seules factures
    /// de l'élève (jamais un prélèvement déjà remis à la banque).
    pub async fn arreter_prelevements_depart(
        &self,
        eleve: Uuid,
        date: chrono::NaiveDate,
    ) -> Result<ArretPrelevementsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scolarite/eleves/{eleve}/sortie/arret-prelevements?date={date}"),
            None,
        )
        .await
    }

    /// `DELETE /scolarite/eleves/{id}/sortie/arret-prelevements` : lève l'arrêt, les lots reprennent les échéances.
    pub async fn reprendre_prelevements_depart(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/scolarite/eleves/{eleve}/sortie/arret-prelevements"),
            None,
        )
        .await
    }

    /// `POST /finances/consommations` : une consommation ajoutée à la facturation du foyer payeur (clé de source unique).
    /// Sans `confirmer_doublon`, une consommation identique déjà facturée répond en conflit « doublon probable ».
    pub async fn facturer_consommation(
        &self,
        b: &ConsommationBody,
        confirmer_doublon: bool,
    ) -> Result<ResultatSourceDto, ApiError> {
        let chemin = if confirmer_doublon {
            "/finances/consommations?confirmer=true"
        } else {
            "/finances/consommations"
        };
        self.appel(Methode::Post, chemin, Some(corps(b)?)).await
    }

    /// `GET /finances/consommations?eleve=` : ce qui a déjà été facturé à l'élève.
    pub async fn consommations_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ConsommationDejaDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/consommations?eleve={eleve}"),
            None,
        )
        .await
    }

    /// `GET /finances/exports-comptables/{id}/contenu` : le fichier d'un export déjà réalisé (consultation tracée).
    pub async fn export_comptable_contenu(&self, id: Uuid) -> Result<ExportComptableDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/exports-comptables/{id}/contenu"),
            None,
        )
        .await
    }

    /// `POST /finances/exports-comptables/{id}/annuler` : annulation motivée ; les pièces redeviennent exportables.
    pub async fn annuler_export_comptable(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<ExportComptableDto, ApiError> {
        let b = AnnulerExportBody {
            motif: motif.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/finances/exports-comptables/{id}/annuler"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn exporter_comptabilite(
        &self,
        b: &ExportComptableBody,
    ) -> Result<ExportComptableDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/exports-comptables",
            Some(corps(b)?),
        )
        .await
    }

    /// Espace famille : comptes des foyers dont la personne est payeuse.
    pub async fn finances_famille(&self) -> Result<EspaceFamilleFinancesDto, ApiError> {
        self.appel(Methode::Get, "/finances/famille", None).await
    }

    // -- Cohabitation avec la comptabilité externe (F14) ----------------------

    pub async fn exporter_cohabitation(
        &self,
        b: &ExportCohabitationBody,
    ) -> Result<ExportCohabitationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/cohabitation/exports",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn deposer_facture_externe(
        &self,
        b: &DepotFactureExterneBody,
    ) -> Result<DepotFactureExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/cohabitation/factures",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn ecarts_payeur(&self) -> Result<Vec<EcartPayeurDto>, ApiError> {
        self.appel(Methode::Get, "/finances/cohabitation/ecarts", None)
            .await
    }

    pub async fn lever_ecart_payeur(&self, id: Uuid, resolution: &str) -> Result<(), ApiError> {
        let b = LeverEcartBody {
            resolution: resolution.to_string(),
        };
        self.appel::<()>(
            Methode::Post,
            &format!("/finances/cohabitation/ecarts/{id}/lever"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn importer_soldes_externes(
        &self,
        b: &ImportSoldesBody,
    ) -> Result<ImportSoldesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/cohabitation/soldes",
            Some(corps(b)?),
        )
        .await
    }

    // -- Engagements et échantillon avant émission (F4) -----------------------

    pub async fn echantillon_emission(
        &self,
        factures: Vec<Uuid>,
    ) -> Result<EchantillonDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/factures/echantillon",
            Some(corps(&EmissionBody { factures })?),
        )
        .await
    }

    pub async fn engagements_a_verifier(
        &self,
        annee: &str,
    ) -> Result<Vec<EngagementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/engagements?annee={annee}"),
            None,
        )
        .await
    }

    pub async fn engagement(&self, eleve: Uuid, annee: &str) -> Result<EngagementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/eleves/{eleve}/engagement?annee={annee}"),
            None,
        )
        .await
    }

    pub async fn enregistrer_engagement(
        &self,
        eleve: Uuid,
        b: &EnregistrerEngagementBody,
    ) -> Result<EngagementDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/finances/eleves/{eleve}/engagement"),
            Some(corps(b)?),
        )
        .await
    }

    // -- Remises d'ordre et seuil d'émission (F6) -----------------------------

    pub async fn remises_proposees(&self) -> Result<Vec<PropositionRemiseDto>, ApiError> {
        self.appel(Methode::Get, "/finances/remises", None).await
    }

    pub async fn remise_periode(
        &self,
        b: &RemisePeriodeBody,
    ) -> Result<RemisePeriodeDto, ApiError> {
        self.appel(Methode::Post, "/finances/remises", Some(corps(b)?))
            .await
    }

    pub async fn refuser_remise(&self, b: &RefusRemiseBody) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/finances/remises/refus", Some(corps(b)?))
            .await
    }

    pub async fn seuil_emission(&self) -> Result<SeuilEmissionDto, ApiError> {
        self.appel(Methode::Get, "/finances/seuil-emission", None)
            .await
    }

    pub async fn modifier_seuil_emission(
        &self,
        b: &SeuilEmissionDto,
    ) -> Result<SeuilEmissionDto, ApiError> {
        self.appel(Methode::Put, "/finances/seuil-emission", Some(corps(b)?))
            .await
    }

    // -- Détail famille et contestations (F7) ----------------------------------

    pub async fn facture_famille(&self, id: Uuid) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/famille/factures/{id}"),
            None,
        )
        .await
    }

    pub async fn contester(&self, facture: Uuid, b: &ContestationBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/finances/famille/factures/{facture}/contestation"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn mes_contestations(&self) -> Result<Vec<ContestationDto>, ApiError> {
        self.appel(Methode::Get, "/finances/famille/contestations", None)
            .await
    }

    pub async fn contestations(&self) -> Result<Vec<ContestationDto>, ApiError> {
        self.appel(Methode::Get, "/finances/contestations", None)
            .await
    }

    pub async fn repondre_contestation(
        &self,
        id: Uuid,
        b: &ReponseContestationBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/finances/contestations/{id}/reponse"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn retirer_reduction(
        &self,
        reduction: Uuid,
        eleve: Uuid,
        au: Option<chrono::NaiveDate>,
    ) -> Result<(), ApiError> {
        let suite = au.map(|a| format!("?au={a}")).unwrap_or_default();
        self.appel::<()>(
            Methode::Delete,
            &format!("/finances/reductions/{reduction}/eleves/{eleve}{suite}"),
            None,
        )
        .await
    }

    pub async fn aides_excedents(&self, annee: &str) -> Result<Vec<ExcedentAideDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/aides/excedents?annee={annee}"),
            None,
        )
        .await
    }

    pub async fn apercu_avoirs_lot(
        &self,
        c: &CriteresAvoirsLot,
    ) -> Result<ApercuAvoirsLotDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/avoirs-lot/apercu",
            Some(corps(c)?),
        )
        .await
    }

    pub async fn appliquer_avoirs_lot(
        &self,
        b: &AppliquerAvoirsLotBody,
    ) -> Result<ResultatAvoirsLotDto, ApiError> {
        self.appel(Methode::Post, "/finances/avoirs-lot", Some(corps(b)?))
            .await
    }

    pub async fn avoirs_brouillons(&self) -> Result<Vec<AvoirBrouillonDto>, ApiError> {
        self.appel(Methode::Get, "/finances/avoirs-brouillons", None)
            .await
    }

    pub async fn supprimer_avoirs_brouillons(
        &self,
        b: &SupprimerAvoirsBrouillonsBody,
    ) -> Result<ResultatAvoirsLotDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/avoirs-brouillons/supprimer",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn lignes_en_attente(&self) -> Result<Vec<LigneEnAttenteDto>, ApiError> {
        self.appel(Methode::Get, "/finances/lignes-en-attente", None)
            .await
    }

    pub async fn factures_organismes(&self) -> Result<Vec<FactureOrganismeDto>, ApiError> {
        self.appel(Methode::Get, "/finances/organismes/factures", None)
            .await
    }

    pub async fn noter_depot_organisme(
        &self,
        facture: Uuid,
        b: &DepotOrganismeBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/finances/organismes/factures/{facture}/depot"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn balance_agee(&self) -> Result<BalanceAgeeDto, ApiError> {
        self.appel(Methode::Get, "/finances/balance-agee", None)
            .await
    }

    pub async fn reversements_tiers(&self) -> Result<ReversementTiersDto, ApiError> {
        self.appel(Methode::Get, "/finances/reversements-tiers", None)
            .await
    }

    pub async fn reverser_tiers(&self, b: &ReversementTiersBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/reversements-tiers",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn corriger_facture(
        &self,
        facture: Uuid,
        motif: String,
    ) -> Result<FactureDetailDto, ApiError> {
        let b = CorrectionFactureBody { motif };
        self.appel(
            Methode::Post,
            &format!("/finances/factures/{facture}/correction"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn creances_perte(&self) -> Result<Vec<CreancePerteDto>, ApiError> {
        self.appel(Methode::Get, "/finances/creances-perte", None)
            .await
    }

    pub async fn passer_en_perte(&self, b: &CreancePerteBody) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/finances/creances-perte", Some(corps(b)?))
            .await
    }
}
