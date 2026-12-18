//! Socle 49 (paie), lots RH9, RH23, RH24, RH25 et RH26 : lectures et gestes des routes `/rh/rapports/*`, `/rh/regimes/*`,
//! `/rh/payeurs`, `/rh/etats/*`, `/rh/suivis-publics/*` et `/rh/collectivite/*` d'`ent-api`, inchangés. Types d'`ent-types::paie_rh`.
//! Aucune règle de rôle ici : le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_types::paie_rh::{
    AccidentServiceDto, AeshEleveDto, ComparaisonRemunerationDto, ContestationEtatDto,
    ControleEtatDto, EffectifRegimeDto, EngagementARevoirDto, EngagementAgentDto, EntretienDto, EpiDto, EtatPayeurDto, EtatPayeurLigneDto,
    ExportCollectiviteDto, HabilitationDto, MasseSalarialeDto, MonEngagementDto, MonEtatServiceDto,
    PayeurExterneDto, PlanFormationDto, FormationDto, SalarieNomDto, RapportEffectifsDto, RegimeEngagementDto, SuiviPublicDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    // ───────────── RH9 : rapports collectifs sous secret statistique ─────────────

    /// `GET /rh/rapports/effectifs?au=&depuis=` : effectifs par type de contrat, seuils d'obligation, entrées et sorties.
    pub async fn rh_rapport_effectifs(
        &self,
        au: NaiveDate,
        depuis: NaiveDate,
    ) -> Result<RapportEffectifsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/rapports/effectifs?au={au}&depuis={depuis}"),
            None,
        )
        .await
    }

    /// `GET /rh/rapports/masse-salariale?mois=` : masse salariale prévue par catégorie (premier jour du mois).
    pub async fn rh_masse_salariale(&self, mois: NaiveDate) -> Result<MasseSalarialeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/rapports/masse-salariale?mois={mois}"),
            None,
        )
        .await
    }

    /// `GET /rh/rapports/comparaison-remunerations?au=` : minimum, médiane et maximum par catégorie (lecture journalisée).
    pub async fn rh_comparaison_remunerations(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<ComparaisonRemunerationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/rapports/comparaison-remunerations?au={au}"),
            None,
        )
        .await
    }

    // ───────────── RH23 : régimes d'engagement ─────────────

    /// `GET /rh/regimes/a-revoir?au=` : engagements sans régime ou à confirmer.
    pub async fn rh_regimes_a_revoir(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<EngagementARevoirDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/regimes/a-revoir?au={au}"), None)
            .await
    }

    /// `GET /rh/regimes/effectifs?au=` : effectif par régime, masqué sous le seuil de diffusion.
    pub async fn rh_effectifs_par_regime(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<EffectifRegimeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/regimes/effectifs?au={au}"),
            None,
        )
        .await
    }

    /// `GET /rh/engagements/{id}/regimes` : historique des régimes d'un engagement.
    pub async fn rh_regimes_engagement(
        &self,
        engagement: Uuid,
    ) -> Result<Vec<RegimeEngagementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/engagements/{engagement}/regimes"),
            None,
        )
        .await
    }

    /// `POST /rh/engagements/{id}/regimes` : propose le régime, **déduit par le serveur** (aucun champ juridique envoyé).
    pub async fn rh_proposer_regime(
        &self,
        engagement: Uuid,
        du: NaiveDate,
    ) -> Result<RegimeEngagementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/engagements/{engagement}/regimes"),
            Some(json!({ "du": du })),
        )
        .await
    }

    /// `POST /rh/regimes/{id}/confirmation` : confirme un régime proposé.
    pub async fn rh_confirmer_regime(&self, regime: Uuid) -> Result<RegimeEngagementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/regimes/{regime}/confirmation"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /rh/moi/engagements?au=` : mes engagements et qui me paie (jamais de montant).
    pub async fn rh_mes_engagements(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<MonEngagementDto>, ApiError> {
        // Le serveur répond 404 quand le salarié n'a aucun engagement : c'est une liste vide.
        match self
            .appel(Methode::Get, &format!("/rh/moi/engagements?au={au}"), None)
            .await
        {
            Err(ApiError::Introuvable(_)) => Ok(Vec::new()),
            autre => autre,
        }
    }

    // ───────────── RH24 : états vers les payeurs externes ─────────────

    /// `GET /rh/payeurs` : les payeurs externes déclarés.
    pub async fn rh_payeurs(&self) -> Result<Vec<PayeurExterneDto>, ApiError> {
        self.appel(Methode::Get, "/rh/payeurs", None).await
    }

    /// `POST /rh/payeurs` : déclare un payeur externe.
    pub async fn rh_declarer_payeur(
        &self,
        libelle: &str,
        nature: &str,
        format: &str,
        jour_limite: i16,
    ) -> Result<PayeurExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/payeurs",
            Some(json!({ "libelle": libelle, "nature": nature, "format": format, "jour_limite": jour_limite })),
        )
        .await
    }

    /// `POST /rh/payeurs/{id}/etats` : prépare l'état d'un mois (premier jour du mois).
    pub async fn rh_preparer_etat(
        &self,
        payeur: Uuid,
        mois: NaiveDate,
    ) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/payeurs/{payeur}/etats"),
            Some(json!({ "mois": mois })),
        )
        .await
    }

    /// `GET /rh/etats/du-mois?mois=` : les états d'un mois.
    pub async fn rh_etats_du_mois(&self, mois: NaiveDate) -> Result<Vec<EtatPayeurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/etats/du-mois?mois={mois}"),
            None,
        )
        .await
    }

    /// `GET /rh/etats/en-retard` : identifiants des états remis trop tard ou pas encore remis.
    pub async fn rh_etats_en_retard(&self) -> Result<Vec<Uuid>, ApiError> {
        self.appel(Methode::Get, "/rh/etats/en-retard", None).await
    }

    /// `GET /rh/etats/{id}/controle` : anomalies relevées avant l'arrêté.
    pub async fn rh_controler_etat(&self, etat: Uuid) -> Result<Vec<ControleEtatDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/etats/{etat}/controle"), None)
            .await
    }

    /// `POST /rh/etats/{id}/arret` : arrête l'état (plus de modification ensuite).
    pub async fn rh_arreter_etat(&self, etat: Uuid) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/arret"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /rh/etats/{id}/remise` : marque l'état remis au payeur, avec l'accusé s'il existe déjà.
    pub async fn rh_remettre_etat(
        &self,
        etat: Uuid,
        accuse_ref: Option<&str>,
    ) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/remise"),
            Some(json!({ "accuse_ref": accuse_ref })),
        )
        .await
    }

    /// `POST /rh/etats/{id}/accuse` : enregistre l'accusé de réception du payeur.
    pub async fn rh_accuser_etat(
        &self,
        etat: Uuid,
        accuse_ref: &str,
    ) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/accuse"),
            Some(json!({ "accuse_ref": accuse_ref })),
        )
        .await
    }

    /// `POST /rh/etats/{id}/rectificatif` : ouvre un état rectificatif d'un état remis.
    pub async fn rh_rectifier_etat(&self, etat: Uuid) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/rectificatif"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /rh/etats/{id}/contestations` : contestations d'un état.
    pub async fn rh_contestations_etat(
        &self,
        etat: Uuid,
    ) -> Result<Vec<ContestationEtatDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/etats/{etat}/contestations"),
            None,
        )
        .await
    }

    /// `POST /rh/etats/contestations/{id}/traitement` : répond à une contestation.
    pub async fn rh_traiter_contestation(
        &self,
        contestation: Uuid,
        reponse: &str,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/etats/contestations/{contestation}/traitement"),
                Some(json!({ "reponse": reponse })),
            )
            .await?;
        Ok(())
    }

    /// `GET /rh/moi/etat-service?mois=` : mon état de service du mois, avant arrêté.
    pub async fn rh_mon_etat_service(
        &self,
        mois: NaiveDate,
    ) -> Result<Vec<MonEtatServiceDto>, ApiError> {
        // 404 du serveur = aucun état préparé ce mois-ci : une liste vide.
        match self
            .appel(
                Methode::Get,
                &format!("/rh/moi/etat-service?mois={mois}"),
                None,
            )
            .await
        {
            Err(ApiError::Introuvable(_)) => Ok(Vec::new()),
            autre => autre,
        }
    }

    /// `POST /rh/etats/{id}/contestations` : je conteste une ligne (ou l'état) qui me concerne.
    pub async fn rh_contester_etat(
        &self,
        etat: Uuid,
        ligne: Option<Uuid>,
        objet: &str,
    ) -> Result<ContestationEtatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/contestations"),
            Some(json!({ "ligne_id": ligne, "objet": objet })),
        )
        .await
    }

    // ───────────── RH25 : contrats de l'EPLE ─────────────

    /// `GET /rh/suivis-publics?cadre=` : suivis des contrats publics, filtrés ou non par cadre.
    pub async fn rh_suivis_publics(
        &self,
        cadre: Option<&str>,
    ) -> Result<Vec<SuiviPublicDto>, ApiError> {
        let chemin = match cadre {
            Some(c) => format!("/rh/suivis-publics?cadre={c}"),
            None => "/rh/suivis-publics".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /rh/suivis-publics/proches?au=&horizon_jours=` : caps des six ans proches.
    pub async fn rh_caps_proches(
        &self,
        au: NaiveDate,
        horizon_jours: u32,
    ) -> Result<Vec<SuiviPublicDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/suivis-publics/proches?au={au}&horizon_jours={horizon_jours}"),
            None,
        )
        .await
    }

    /// `POST /rh/suivis-publics/{id}` : renseigne le bilan de sortie, la proposition de CDI ou le crédit de formation.
    pub async fn rh_maj_suivi_public(
        &self,
        suivi: Uuid,
        bilan_sortie_le: Option<NaiveDate>,
        cdi_propose_le: Option<NaiveDate>,
    ) -> Result<SuiviPublicDto, ApiError> {
        let mut corps = serde_json::Map::new();
        if let Some(d) = bilan_sortie_le {
            corps.insert("bilan_sortie_le".into(), json!(d));
        }
        if let Some(d) = cdi_propose_le {
            corps.insert("cdi_propose_le".into(), json!(d));
        }
        self.appel(
            Methode::Post,
            &format!("/rh/suivis-publics/{suivi}"),
            Some(Value::Object(corps)),
        )
        .await
    }

    /// `GET /rh/suivis-publics/{id}/aesh` : élèves accompagnés par un AESH (aucune donnée médicale).
    pub async fn rh_aesh_eleves(&self, suivi: Uuid) -> Result<Vec<AeshEleveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/suivis-publics/{suivi}/aesh"),
            None,
        )
        .await
    }

    /// `GET /rh/agents/{id}/engagements?au=` : les engagements d'un agent, à choisir dans un formulaire.
    pub async fn rh_engagements_agent(
        &self,
        agent: Uuid,
        au: NaiveDate,
    ) -> Result<Vec<EngagementAgentDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/agents/{agent}/engagements?au={au}"),
            None,
        )
        .await
    }

    /// `POST /rh/engagements/{id}/suivi-public` : ouvre le suivi d'un contrat de l'EPLE (AED, AESH, PEC, vacation).
    pub async fn rh_declarer_suivi_public(
        &self,
        engagement: Uuid,
        cadre: &str,
        debut_cumul_le: NaiveDate,
        anciennete_anterieure_jours: i32,
        heures_annuelles_ref: Option<i32>,
    ) -> Result<SuiviPublicDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/engagements/{engagement}/suivi-public"),
            Some(json!({
                "cadre": cadre,
                "debut_cumul_le": debut_cumul_le,
                "anciennete_anterieure_jours": anciennete_anterieure_jours,
                "heures_annuelles_ref": heures_annuelles_ref,
            })),
        )
        .await
    }

    /// `POST /rh/suivis-publics/{id}/aesh` : affecte un élève à un AESH.
    pub async fn rh_affecter_aesh(
        &self,
        suivi: Uuid,
        eleve: Uuid,
        du: NaiveDate,
        au: Option<NaiveDate>,
        heures_hebdo_minutes: i32,
    ) -> Result<AeshEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/suivis-publics/{suivi}/aesh"),
            Some(json!({
                "eleve_id": eleve,
                "du": du,
                "au": au,
                "heures_hebdo_minutes": heures_hebdo_minutes,
            })),
        )
        .await
    }

    /// `POST /rh/etats/{id}/lignes` : ajoute à la main une ligne (service fait, absence…) à un état non arrêté.
    pub async fn rh_saisir_ligne_etat(
        &self,
        etat: Uuid,
        engagement: Uuid,
        nature_code: &str,
        du: NaiveDate,
        au: NaiveDate,
        heures_centiemes: Option<i64>,
    ) -> Result<EtatPayeurLigneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/lignes"),
            Some(json!({
                "engagement_id": engagement,
                "nature_code": nature_code,
                "du": du,
                "au": au,
                "heures_centiemes": heures_centiemes,
            })),
        )
        .await
    }

    // ───────────── RH8 : entretiens ─────────────

    /// `POST /rh/salaries/{id}/entretiens` : planifie un entretien.
    pub async fn rh_planifier_entretien(
        &self,
        salarie: Uuid,
        type_entretien: &str,
        prevu_le: NaiveDate,
        reprise_le: Option<NaiveDate>,
    ) -> Result<EntretienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/entretiens"),
            Some(json!({
                "type_entretien": type_entretien,
                "prevu_le": prevu_le,
                "reprise_le": reprise_le,
            })),
        )
        .await
    }

    /// `GET /rh/salaries/{id}/entretiens` : les entretiens d'une personne.
    pub async fn rh_entretiens_du_salarie(&self, salarie: Uuid) -> Result<Vec<EntretienDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/salaries/{salarie}/entretiens"), None)
            .await
    }

    /// `POST /rh/entretiens/{id}/tenue?tenu_le=` : l'entretien a eu lieu.
    pub async fn rh_tenir_entretien(&self, entretien: Uuid, le: NaiveDate) -> Result<EntretienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/entretiens/{entretien}/tenue?tenu_le={le}"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /rh/entretiens/{id}/annulation` : annule un entretien planifié.
    pub async fn rh_annuler_entretien(&self, entretien: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/entretiens/{entretien}/annulation"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    /// `POST /rh/entretiens/{id}/parties` : écrit la partie de l'employeur du compte rendu.
    pub async fn rh_ecrire_partie_entretien(
        &self,
        entretien: Uuid,
        partie: &str,
        texte: &str,
    ) -> Result<EntretienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/entretiens/{entretien}/parties"),
            Some(json!({ "partie": partie, "texte": texte })),
        )
        .await
    }

    /// `POST /rh/entretiens/{id}/signatures/{partie}` : signe une partie du compte rendu.
    pub async fn rh_signer_partie_entretien(
        &self,
        entretien: Uuid,
        partie: &str,
    ) -> Result<EntretienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/entretiens/{entretien}/signatures/{partie}"),
            Some(json!({})),
        )
        .await
    }

    // ───────────── RH8 : formations ─────────────

    /// `GET /rh/salaries/noms` : les salariés avec leur nom, pour les choisir dans un formulaire.
    pub async fn rh_salaries_noms(&self) -> Result<Vec<SalarieNomDto>, ApiError> {
        self.appel(Methode::Get, "/rh/salaries/noms", None).await
    }

    /// `GET /rh/formations/plan/{annee}` : le plan de développement des compétences d'une année.
    pub async fn rh_plan_formation(&self, annee: i32) -> Result<PlanFormationDto, ApiError> {
        self.appel(Methode::Get, &format!("/rh/formations/plan/{annee}"), None)
            .await
    }

    /// `POST /rh/salaries/{id}/formations` : enregistre une demande de formation.
    pub async fn rh_demander_formation(
        &self,
        salarie: Uuid,
        intitule: &str,
        organisme: Option<&str>,
        heures: i32,
        cout_centimes: i64,
        annee_plan: i32,
    ) -> Result<FormationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/formations"),
            Some(json!({
                "intitule": intitule,
                "organisme": organisme,
                "heures": heures,
                "cout_centimes": cout_centimes,
                "annee_plan": annee_plan,
            })),
        )
        .await
    }

    /// `POST /rh/formations/{id}/decision` : accepte ou refuse (le motif est obligatoire en cas de refus).
    pub async fn rh_decider_formation(
        &self,
        formation: Uuid,
        accepter: bool,
        motif_refus: Option<&str>,
    ) -> Result<FormationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/formations/{formation}/decision"),
            Some(json!({ "accepter": accepter, "motif_refus": motif_refus })),
        )
        .await
    }

    /// `POST /rh/formations/{id}/inscription` : inscrit à une session.
    pub async fn rh_inscrire_formation(
        &self,
        formation: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<FormationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/formations/{formation}/inscription"),
            Some(json!({ "du": du, "au": au })),
        )
        .await
    }

    /// `POST /rh/formations/{id}/attestation?attestation_le=` : la formation est réalisée.
    pub async fn rh_attester_formation(
        &self,
        formation: Uuid,
        le: NaiveDate,
    ) -> Result<FormationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/formations/{formation}/attestation?attestation_le={le}"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /rh/formations/{id}/annulation` : annule la demande.
    pub async fn rh_annuler_formation(&self, formation: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/formations/{formation}/annulation"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    // ───────────── RH26 : agents de la collectivité ─────────────

    /// `GET /rh/habilitations?expirent_avant=&au=` : habilitations, toutes ou seulement celles qui expirent bientôt.
    pub async fn rh_habilitations(
        &self,
        au: NaiveDate,
        expirent_avant: Option<NaiveDate>,
    ) -> Result<Vec<HabilitationDto>, ApiError> {
        let chemin = match expirent_avant {
            Some(d) => format!("/rh/habilitations?au={au}&expirent_avant={d}"),
            None => format!("/rh/habilitations?au={au}"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /rh/epi-agents?seulement_a_renouveler=&au=` : équipements de protection remis.
    pub async fn rh_epi_agents(
        &self,
        au: NaiveDate,
        seulement_a_renouveler: bool,
    ) -> Result<Vec<EpiDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/epi-agents?au={au}&seulement_a_renouveler={seulement_a_renouveler}"),
            None,
        )
        .await
    }

    /// `GET /rh/accidents-service?seulement_non_transmis=` : accidents de service déclarés.
    pub async fn rh_accidents_service(
        &self,
        seulement_non_transmis: bool,
    ) -> Result<Vec<AccidentServiceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/accidents-service?seulement_non_transmis={seulement_non_transmis}"),
            None,
        )
        .await
    }

    /// `POST /rh/accidents-service/{id}/transmission?le=` : marque l'accident transmis à la collectivité.
    pub async fn rh_transmettre_accident(
        &self,
        accident: Uuid,
        le: NaiveDate,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/rh/accidents-service/{accident}/transmission?le={le}"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    /// `POST /rh/agents/{id}/habilitations` : déclare une habilitation d'un agent de la collectivité.
    pub async fn rh_declarer_habilitation(
        &self,
        agent: Uuid,
        type_habilitation: &str,
        obtenue_le: NaiveDate,
        valide_jusqu_au: Option<NaiveDate>,
    ) -> Result<HabilitationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/agents/{agent}/habilitations"),
            Some(json!({
                "type_habilitation": type_habilitation,
                "obtenue_le": obtenue_le,
                "valide_jusqu_au": valide_jusqu_au,
            })),
        )
        .await
    }

    /// `POST /rh/agents/{id}/epi` : consigne la remise d'un équipement de protection.
    pub async fn rh_remettre_epi_agent(
        &self,
        agent: Uuid,
        categorie: &str,
        remis_le: NaiveDate,
        a_renouveler_le: Option<NaiveDate>,
    ) -> Result<EpiDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/agents/{agent}/epi"),
            Some(json!({
                "categorie": categorie,
                "remis_le": remis_le,
                "a_renouveler_le": a_renouveler_le,
            })),
        )
        .await
    }

    /// `POST /rh/agents/{id}/accidents-service` : déclare le fait d'un accident de service (aucune lésion, R-RH6).
    pub async fn rh_declarer_accident_service(
        &self,
        agent: Uuid,
        survenu_le: NaiveDate,
        lieu: &str,
        categorie: &str,
    ) -> Result<AccidentServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/agents/{agent}/accidents-service"),
            Some(json!({ "survenu_le": survenu_le, "lieu": lieu, "categorie": categorie })),
        )
        .await
    }

    /// `GET /rh/collectivite/export?mois=` : export mensuel des absences transmises à la collectivité.
    pub async fn rh_export_collectivite(
        &self,
        mois: NaiveDate,
    ) -> Result<ExportCollectiviteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/collectivite/export?mois={mois}"),
            None,
        )
        .await
    }
}
