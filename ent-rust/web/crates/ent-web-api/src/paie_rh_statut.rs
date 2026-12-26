//! Socle 49 (paie), lots RH9 et RH23 à RH26 : rapports, régimes, états aux payeurs, contrats publics et agents de la
//! collectivité (routes `/rh/*` d'`ent-api`). Les corps de requête reproduisent ceux d'`ent-types::paie_rh`.

use chrono::NaiveDate;
use ent_types::paie_rh::*;
use ent_types::paie_rh_listes::{EleveNommeDto, EngagementNommeDto};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn rhs_post(&self, chemin: String, corps: Value) -> Result<(), ApiError> {
        let _: Value = self.appel(Methode::Post, &chemin, Some(corps)).await?;
        Ok(())
    }

    /// Écriture dont la réponse est vide (204).
    async fn rhs_post_vide(&self, chemin: String, corps: Value) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &chemin, Some(corps)).await
    }

    pub async fn rhs_engagements(&self) -> Result<Vec<EngagementNommeDto>, ApiError> {
        self.appel(Methode::Get, "/rh/engagements-nommes", None)
            .await
    }

    // Rapports (RH9).

    pub async fn rhs_effectifs(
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

    pub async fn rhs_masse_salariale(
        &self,
        mois: NaiveDate,
    ) -> Result<MasseSalarialeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/rapports/masse-salariale?mois={mois}"),
            None,
        )
        .await
    }

    pub async fn rhs_comparaison(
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

    // Régimes et engagements (RH23).

    pub async fn rhs_effectifs_regimes(&self) -> Result<Vec<EffectifRegimeDto>, ApiError> {
        self.appel(Methode::Get, "/rh/regimes/effectifs", None)
            .await
    }

    pub async fn rhs_regimes_a_revoir(&self) -> Result<Vec<EngagementARevoirDto>, ApiError> {
        self.appel(Methode::Get, "/rh/regimes/a-revoir", None).await
    }

    pub async fn rhs_regimes(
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

    /// Sans régime, payeur ni traitement : le serveur les déduit de l'engagement.
    pub async fn rhs_proposer_regime(
        &self,
        engagement: Uuid,
        du: NaiveDate,
        choix: Option<(&str, &str, &str)>,
    ) -> Result<(), ApiError> {
        let corps = match choix {
            Some((r, p, t)) => {
                json!({ "du": du, "regime_juridique": r, "payeur_type": p, "traitement": t })
            }
            None => json!({ "du": du }),
        };
        self.rhs_post(format!("/rh/engagements/{engagement}/regimes"), corps)
            .await
    }

    pub async fn rhs_confirmer_regime(&self, regime: Uuid) -> Result<(), ApiError> {
        self.rhs_post(format!("/rh/regimes/{regime}/confirmation"), json!({}))
            .await
    }

    pub async fn rhs_changer_regime(
        &self,
        regime: Uuid,
        du: NaiveDate,
        r: &str,
        p: &str,
        t: &str,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/regimes/{regime}/changement"),
            json!({ "du": du, "regime_juridique": r, "payeur_type": p, "traitement": t }),
        )
        .await
    }

    pub async fn rhs_mes_engagements(&self) -> Result<Vec<MonEngagementDto>, ApiError> {
        self.appel(Methode::Get, "/rh/moi/engagements", None).await
    }

    // Payeurs et états (RH24).

    pub async fn rhs_mon_etat_service(
        &self,
        mois: NaiveDate,
    ) -> Result<Vec<MonEtatServiceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/moi/etat-service?mois={mois}"),
            None,
        )
        .await
    }

    pub async fn rhs_contester(
        &self,
        etat: Uuid,
        ligne: Option<Uuid>,
        objet: &str,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/etats/{etat}/contestations"),
            json!({ "ligne_id": ligne, "objet": objet }),
        )
        .await
    }

    pub async fn rhs_contestations(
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

    pub async fn rhs_traiter_contestation(&self, id: Uuid, reponse: &str) -> Result<(), ApiError> {
        self.rhs_post_vide(
            format!("/rh/etats/contestations/{id}/traitement"),
            json!({ "reponse": reponse }),
        )
        .await
    }

    pub async fn rhs_payeurs(&self) -> Result<Vec<PayeurExterneDto>, ApiError> {
        self.appel(Methode::Get, "/rh/payeurs", None).await
    }

    pub async fn rhs_declarer_payeur(
        &self,
        libelle: &str,
        nature: &str,
        format_remise: &str,
        jour_limite: i16,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            "/rh/payeurs".to_string(),
            json!({ "libelle": libelle, "nature": nature, "format": format_remise, "jour_limite": jour_limite }),
        )
        .await
    }

    pub async fn rhs_preparer_etat(&self, payeur: Uuid, mois: NaiveDate) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/payeurs/{payeur}/etats"),
            json!({ "mois": mois }),
        )
        .await
    }

    pub async fn rhs_etats_du_mois(&self, mois: NaiveDate) -> Result<Vec<EtatPayeurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/etats/du-mois?mois={mois}"),
            None,
        )
        .await
    }

    pub async fn rhs_etats_en_retard(&self) -> Result<Vec<Uuid>, ApiError> {
        self.appel(Methode::Get, "/rh/etats/en-retard", None).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn rhs_saisir_ligne(
        &self,
        etat: Uuid,
        engagement: Uuid,
        nature: &str,
        du: NaiveDate,
        au: NaiveDate,
        heures_centiemes: Option<i64>,
        quantite: Option<i64>,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/etats/{etat}/lignes"),
            json!({ "engagement_id": engagement, "nature_code": nature, "du": du, "au": au,
                    "heures_centiemes": heures_centiemes, "quantite": quantite }),
        )
        .await
    }

    pub async fn rhs_retirer_ligne(&self, ligne: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/rh/etats/lignes/{ligne}"), None)
            .await
    }

    /// Le contrôle rend les anomalies ; sans anomalie l'état passe à « contrôlé ».
    pub async fn rhs_controler_etat(&self, etat: Uuid) -> Result<Vec<ControleEtatDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{etat}/controle"),
            Some(json!({})),
        )
        .await
    }

    pub async fn rhs_arreter_etat(&self, etat: Uuid) -> Result<(), ApiError> {
        self.rhs_post(format!("/rh/etats/{etat}/arret"), json!({}))
            .await
    }

    pub async fn rhs_remettre_etat(&self, etat: Uuid) -> Result<(), ApiError> {
        self.rhs_post(format!("/rh/etats/{etat}/remise"), json!({}))
            .await
    }

    pub async fn rhs_accuser_etat(&self, etat: Uuid, reference: &str) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/etats/{etat}/accuse"),
            json!({ "accuse_ref": reference }),
        )
        .await
    }

    pub async fn rhs_rectifier_etat(&self, etat: Uuid) -> Result<(), ApiError> {
        self.rhs_post(format!("/rh/etats/{etat}/rectificatif"), json!({}))
            .await
    }

    // Contrats publics (RH25).

    pub async fn rhs_suivis_publics(&self) -> Result<Vec<SuiviPublicDto>, ApiError> {
        self.appel(Methode::Get, "/rh/suivis-publics", None).await
    }

    pub async fn rhs_caps_proches(
        &self,
        horizon_jours: i64,
    ) -> Result<Vec<SuiviPublicDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/suivis-publics/proches?horizon_jours={horizon_jours}"),
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn rhs_declarer_suivi(
        &self,
        engagement: Uuid,
        cadre: &str,
        debut: NaiveDate,
        anterieurs_jours: i32,
        ca: Option<(&str, NaiveDate)>,
        tuteur: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/engagements/{engagement}/suivi-public"),
            json!({ "cadre": cadre, "debut_cumul_le": debut, "anciennete_anterieure_jours": anterieurs_jours,
                    "autorisation_ca_ref": ca.map(|c| c.0), "autorisation_ca_le": ca.map(|c| c.1), "tuteur_agent_id": tuteur }),
        )
        .await
    }

    /// `champ` : `pv_installation_le`, `bilan_sortie_le` ou `cdi_propose_le`.
    pub async fn rhs_dater_suivi(
        &self,
        suivi: Uuid,
        champ: &str,
        le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.rhs_post(format!("/rh/suivis-publics/{suivi}"), json!({ champ: le }))
            .await
    }

    pub async fn rhs_aesh_eleves(&self, suivi: Uuid) -> Result<Vec<AeshEleveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/suivis-publics/{suivi}/aesh"),
            None,
        )
        .await
    }

    pub async fn rhs_aesh_noms(&self, suivi: Uuid) -> Result<Vec<EleveNommeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/suivis-publics/{suivi}/aesh/noms"),
            None,
        )
        .await
    }

    pub async fn rhs_affecter_aesh(
        &self,
        suivi: Uuid,
        eleve: Uuid,
        du: NaiveDate,
        au: Option<NaiveDate>,
        minutes: i32,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/suivis-publics/{suivi}/aesh"),
            json!({ "eleve_id": eleve, "du": du, "au": au, "heures_hebdo_minutes": minutes }),
        )
        .await
    }

    // Agents de la collectivité (RH26).

    pub async fn rhs_habilitations(&self) -> Result<Vec<HabilitationDto>, ApiError> {
        self.appel(Methode::Get, "/rh/habilitations", None).await
    }

    pub async fn rhs_declarer_habilitation(
        &self,
        agent: Uuid,
        genre: &str,
        le: NaiveDate,
        fin: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/agents/{agent}/habilitations"),
            json!({ "type_habilitation": genre, "obtenue_le": le, "valide_jusqu_au": fin }),
        )
        .await
    }

    pub async fn rhs_epi(&self) -> Result<Vec<EpiDto>, ApiError> {
        self.appel(Methode::Get, "/rh/epi-agents", None).await
    }

    pub async fn rhs_remettre_epi(
        &self,
        agent: Uuid,
        categorie: &str,
        le: NaiveDate,
        renouveler: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/agents/{agent}/epi"),
            json!({ "categorie": categorie, "remis_le": le, "a_renouveler_le": renouveler }),
        )
        .await
    }

    pub async fn rhs_accidents_service(&self) -> Result<Vec<AccidentServiceDto>, ApiError> {
        self.appel(Methode::Get, "/rh/accidents-service", None)
            .await
    }

    pub async fn rhs_declarer_accident_service(
        &self,
        agent: Uuid,
        le: NaiveDate,
        lieu: &str,
        categorie: &str,
    ) -> Result<(), ApiError> {
        self.rhs_post(
            format!("/rh/agents/{agent}/accidents-service"),
            json!({ "survenu_le": le, "lieu": lieu, "categorie": categorie }),
        )
        .await
    }

    pub async fn rhs_transmettre_accident(&self, accident: Uuid) -> Result<(), ApiError> {
        self.rhs_post_vide(
            format!("/rh/accidents-service/{accident}/transmission"),
            json!({}),
        )
        .await
    }

    /// Export mensuel des absences des agents de la collectivité (lecture journalisée par le serveur).
    pub async fn rhs_export_collectivite(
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
