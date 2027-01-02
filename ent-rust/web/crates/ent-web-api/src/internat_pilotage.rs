//! Internat (socle 41, lots I1, I6, I7a, I8, I9a, I12) : plan des lits et affectations, encadrement de nuit, bilans
//! côté personnel, campagne d'installation, nuits du mois, registre des internes et indicateurs. Le serveur décide de
//! tout (droits, règles) ; ce client ne fait que transporter.

use chrono::NaiveDate;
use ent_types::internat::{
    AffectationHebergementDto, AffectationSaisieDto, ChangementChambreDto, DerogationDto,
    DerogationSaisieDto, InterdictionContactDto, InterdictionContactSaisieDto, PlanDto,
    RythmeSaisieDto, SejourDto,
};
use ent_types::internat_argent::{NuitsMoisCalculerDto, NuitsMoisDto, NuitsMoisResultatDto};
use ent_types::internat_bilan::{
    BilanDto, BilanFaitAjoutDto, BilanGenererDto, BilanLigneTexteDto, BilanPublieDto,
    BilanSemaineGenererDto, BilanSemaineResultatDto,
};
use ent_types::internat_nuit::LectureSensibleDto;
use ent_types::internat_pilotage::*;
use ent_types::internat_rentree::{CampagneDto, CampagneSaisieDto, CreneauxDto, ReservationDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    // ───── I1 : plan, affectations, rythmes, dérogations, interdictions de contact ─────

    pub async fn internat_plan(&self, jour: Option<NaiveDate>) -> Result<PlanDto, ApiError> {
        let q = jour.map(|j| format!("?jour={j}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("/internat/plan{q}"), None)
            .await
    }

    pub async fn internat_sejours(&self, eleve: Uuid) -> Result<Vec<SejourDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/sejours"),
            None,
        )
        .await
    }

    pub async fn internat_synchroniser_sejours(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<SejourDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/eleves/{eleve}/sejours/synchroniser"),
            None,
        )
        .await
    }

    pub async fn internat_definir_rythme(
        &self,
        sejour: Uuid,
        s: &RythmeSaisieDto,
    ) -> Result<SejourDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sejours/{sejour}/rythmes"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn internat_affecter(
        &self,
        s: &AffectationSaisieDto,
    ) -> Result<AffectationHebergementDto, ApiError> {
        self.appel(Methode::Post, "/internat/affectations", Some(corps(s)?))
            .await
    }

    pub async fn internat_changer_chambre(
        &self,
        eleve: Uuid,
        s: &ChangementChambreDto,
    ) -> Result<AffectationHebergementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/eleves/{eleve}/changement-chambre"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn internat_derogation(
        &self,
        s: &DerogationSaisieDto,
    ) -> Result<DerogationDto, ApiError> {
        self.appel(Methode::Post, "/internat/derogations", Some(corps(s)?))
            .await
    }

    pub async fn internat_interdiction_contact(
        &self,
        s: &InterdictionContactSaisieDto,
    ) -> Result<InterdictionContactDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/interdictions-contact",
            Some(corps(s)?),
        )
        .await
    }

    // ───── I6 : encadrement de nuit ─────

    pub async fn internat_besoins(&self) -> Result<Vec<BesoinEncadrementDto>, ApiError> {
        self.appel(Methode::Get, "/internat/encadrement/besoins", None)
            .await
    }

    pub async fn internat_declarer_besoin(
        &self,
        s: &BesoinEncadrementSaisieDto,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/internat/encadrement/besoins",
                Some(corps(s)?),
            )
            .await?;
        Ok(())
    }

    pub async fn internat_astreinte(&self) -> Result<Vec<AstreinteNiveauDto>, ApiError> {
        self.appel(Methode::Get, "/internat/encadrement/astreinte", None)
            .await
    }

    pub async fn internat_declarer_astreinte(
        &self,
        s: &AstreinteDeclarationDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/internat/encadrement/astreinte",
            Some(corps(s)?),
        )
        .await
    }

    /// `GET /internat/bilans/famille` : les bilans de la semaine publiés, pour sa famille ou l'élève.
    pub async fn internat_bilans_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<BilanPublieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/bilans/famille?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// Études, activités et sorties de groupe prévues pour un interne (sa famille, lui-même ou le personnel).
    pub async fn internat_planning_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<ent_types::internat_vie::PlanningEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/planning"),
            None,
        )
        .await
    }

    /// INT-251 : alertes adressées à l'astreinte (les miennes, ou toutes pour un responsable).
    pub async fn internat_astreinte_alertes(&self) -> Result<Vec<AstreinteAlerteDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/internat/encadrement/astreinte/alertes",
            None,
        )
        .await
    }

    pub async fn internat_astreinte_accuser(&self, source: uuid::Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/encadrement/astreinte/alertes/{source}/accuser"),
            None,
        )
        .await
    }

    pub async fn internat_planning_nuit(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<ServiceNuitDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/encadrement/planning?nuit={nuit}"),
            None,
        )
        .await
    }

    pub async fn internat_planifier_service(
        &self,
        s: &ServiceNuitSaisieDto,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/internat/encadrement/planning",
                Some(corps(s)?),
            )
            .await?;
        Ok(())
    }

    pub async fn internat_retirer_service(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/internat/encadrement/planning/{id}"),
            None,
        )
        .await
    }

    /// Ce que chaque purge détruirait aujourd'hui (rien n'est modifié).
    pub async fn internat_purges(&self) -> Result<Vec<PurgeInternatDto>, ApiError> {
        self.appel(Methode::Get, "/internat/purges", None).await
    }

    pub async fn internat_purger(&self, categorie: &str) -> Result<PurgeInternatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/purges/{categorie}"),
            None,
        )
        .await
    }

    /// Vérifications d'honorabilité en vigueur (lecture journalisée par le serveur).
    pub async fn internat_honorabilite(&self) -> Result<Vec<HonorabiliteDto>, ApiError> {
        self.appel(Methode::Get, "/internat/encadrement/honorabilite", None)
            .await
    }

    pub async fn internat_enregistrer_honorabilite(
        &self,
        s: &HonorabiliteSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/internat/encadrement/honorabilite",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn internat_etat_encadrement(
        &self,
        nuit: NaiveDate,
    ) -> Result<EtatEncadrementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/encadrement/etat?nuit={nuit}"),
            None,
        )
        .await
    }

    /// `geste` : `prise`, `fin` ou `transmission`.
    pub async fn internat_geste_service(
        &self,
        geste: &str,
        batiment: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/encadrement/service/{geste}"),
            Some(serde_json::json!({ "batiment_id": batiment })),
        )
        .await
    }

    // ───── I7a : bilans (personnel) ─────

    pub async fn internat_bilans_semaine(
        &self,
        semaine_du: NaiveDate,
    ) -> Result<Vec<BilanDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/bilans?semaine_du={semaine_du}"),
            None,
        )
        .await
    }

    pub async fn internat_generer_bilan(&self, s: &BilanGenererDto) -> Result<BilanDto, ApiError> {
        self.appel(Methode::Post, "/internat/bilans", Some(corps(s)?))
            .await
    }

    pub async fn internat_generer_bilans(
        &self,
        s: &BilanSemaineGenererDto,
    ) -> Result<BilanSemaineResultatDto, ApiError> {
        self.appel(Methode::Post, "/internat/bilans/semaine", Some(corps(s)?))
            .await
    }

    pub async fn internat_bilan(&self, id: Uuid) -> Result<BilanDto, ApiError> {
        self.appel(Methode::Get, &format!("/internat/bilans/{id}"), None)
            .await
    }

    pub async fn internat_bilan_ajouter_fait(
        &self,
        id: Uuid,
        s: &BilanFaitAjoutDto,
    ) -> Result<BilanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/bilans/{id}/faits"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn internat_bilan_modifier_ligne(
        &self,
        id: Uuid,
        ligne: Uuid,
        s: &BilanLigneTexteDto,
    ) -> Result<BilanDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/internat/bilans/{id}/lignes/{ligne}"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn internat_bilan_retirer_ligne(
        &self,
        id: Uuid,
        ligne: Uuid,
    ) -> Result<BilanDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/internat/bilans/{id}/lignes/{ligne}"),
            None,
        )
        .await
    }

    pub async fn internat_bilan_publier(&self, id: Uuid) -> Result<BilanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/bilans/{id}/publier"),
            None,
        )
        .await
    }

    // ───── I8 : campagne d'installation ─────

    pub async fn internat_campagne(&self, annee: Uuid) -> Result<Option<CampagneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/installation/campagnes?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn internat_configurer_campagne(
        &self,
        s: &CampagneSaisieDto,
    ) -> Result<CampagneDto, ApiError> {
        self.appel(
            Methode::Put,
            "/internat/installation/campagnes",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn internat_creneaux_campagne(&self, id: Uuid) -> Result<CreneauxDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/installation/campagnes/{id}/creneaux"),
            None,
        )
        .await
    }

    pub async fn internat_reservations_campagne(
        &self,
        id: Uuid,
    ) -> Result<Vec<ReservationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/installation/campagnes/{id}/reservations"),
            None,
        )
        .await
    }

    pub async fn internat_annuler_reservation_installation(
        &self,
        id: Uuid,
    ) -> Result<ReservationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/installation/reservations/{id}/annuler"),
            None,
        )
        .await
    }

    // ───── I9a : nuits du mois ─────

    pub async fn internat_nuits_mois(
        &self,
        mois: NaiveDate,
    ) -> Result<Vec<NuitsMoisDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits-mois?mois={mois}"),
            None,
        )
        .await
    }

    pub async fn internat_calculer_nuits_mois(
        &self,
        mois: NaiveDate,
    ) -> Result<NuitsMoisResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/nuits-mois/calculer",
            Some(corps(&NuitsMoisCalculerDto { mois })?),
        )
        .await
    }

    // ───── I12 : registre, indicateurs, journal des lectures ─────

    pub async fn internat_registres(&self) -> Result<Vec<RegistreInternesDto>, ApiError> {
        self.appel(Methode::Get, "/internat/registre", None).await
    }

    pub async fn internat_produire_registre(
        &self,
        au_date: Option<NaiveDate>,
    ) -> Result<RegistreDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/registre",
            Some(corps(&RegistreProduireDto { au_date })?),
        )
        .await
    }

    pub async fn internat_registre(&self, id: Uuid) -> Result<RegistreDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/internat/registre/{id}"), None)
            .await
    }

    pub async fn internat_indicateurs(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<IndicateursInternatDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/indicateurs?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn internat_lectures_sensibles(&self) -> Result<Vec<LectureSensibleDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/internat/lectures-sensibles?limite=500",
            None,
        )
        .await
    }
}
