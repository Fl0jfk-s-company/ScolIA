//! Socle 49 (paie), lots RH7 et RH8 : santé et sécurité au travail (`/rh/sst/*`, sans donnée médicale), entretiens
//! professionnels et formation d'`ent-api`. Aucune règle ici : le serveur décide des droits.

use chrono::NaiveDate;
use ent_types::paie_rh::{
    AttesterObligationBody, DefinirObligationBody, DemanderFormationBody, EntretienDto,
    EntretienListeDto, MonSuiviDto, ObligationDto, PlanFormationDto, ReglagesSuiviDto,
    SituationObligationDto,
};
use ent_types::paie_rh7::{ActionPreventionDto, DuerpVersionDto, EpiDto, SalarieChoixDto};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Adresse de téléchargement du fichier d'une version du DUERP (même origine, cookie joint par le navigateur).
pub fn lien_fichier_duerp(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/rh/sst/duerp/{id}/fichier")
}

impl ApiClient {
    /// Écriture dont la réponse (souvent vide) n'intéresse pas l'écran.
    async fn rh_geste(&self, chemin: &str, corps: Value) -> Result<(), ApiError> {
        let _: Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    // ───── Formations obligatoires (RHP-208) ─────

    pub async fn rh_obligations(&self) -> Result<Vec<ObligationDto>, ApiError> {
        self.appel(Methode::Get, "/rh/obligations", None).await
    }

    pub async fn rh_definir_obligation(&self, c: &DefinirObligationBody) -> Result<(), ApiError> {
        self.rh_geste("/rh/obligations", json!(c)).await
    }

    pub async fn rh_retirer_obligation(&self, id: Uuid) -> Result<(), ApiError> {
        self.rh_geste(&format!("/rh/obligations/{id}/retrait"), json!({}))
            .await
    }

    pub async fn rh_suivi_obligations(&self) -> Result<Vec<SituationObligationDto>, ApiError> {
        self.appel(Methode::Get, "/rh/obligations/suivi", None)
            .await
    }

    pub async fn rh_attester_obligation(&self, c: &AttesterObligationBody) -> Result<(), ApiError> {
        self.rh_geste("/rh/obligations/attestations", json!(c))
            .await
    }

    pub async fn rh_mes_obligations(&self) -> Result<Vec<SituationObligationDto>, ApiError> {
        self.appel(Methode::Get, "/rh/moi/obligations", None).await
    }

    // ───── Santé et sécurité au travail ─────

    pub async fn rh_sst_salaries(&self) -> Result<Vec<SalarieChoixDto>, ApiError> {
        self.appel(Methode::Get, "/rh/sst/salaries", None).await
    }

    pub async fn rh_demander_visite(
        &self,
        salarie: Uuid,
        motif: &str,
        prevue_le: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            "/rh/sst/visites",
            json!({ "salarie_id": salarie, "motif": motif, "prevue_le": prevue_le }),
        )
        .await
    }

    pub async fn rh_visite_demandee(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/sst/visites/{id}/demandee"),
            json!({ "demandee_le": le }),
        )
        .await
    }

    /// Avis d'aptitude : un code (`apte`, `apte_amenagements`, `inapte`), jamais un motif.
    pub async fn rh_enregistrer_avis(
        &self,
        id: Uuid,
        realisee_le: NaiveDate,
        avis: &str,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/sst/visites/{id}/avis"),
            json!({ "realisee_le": realisee_le, "avis": avis }),
        )
        .await
    }

    pub async fn rh_annuler_visite(&self, id: Uuid) -> Result<(), ApiError> {
        self.rh_geste(&format!("/rh/sst/visites/{id}/annulation"), json!({}))
            .await
    }

    pub async fn rh_decrire_amenagement(
        &self,
        salarie: Uuid,
        description: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            "/rh/sst/amenagements",
            json!({ "salarie_id": salarie, "description_fonctionnelle": description, "du": du, "au": au }),
        )
        .await
    }

    pub async fn rh_declarer_accident(
        &self,
        salarie: Uuid,
        survenu_le: NaiveDate,
        lieu: &str,
        benin: bool,
        arret_travail: bool,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            "/rh/sst/accidents",
            json!({ "salarie_id": salarie, "survenu_le": survenu_le, "lieu": lieu, "benin": benin, "arret_travail": arret_travail }),
        )
        .await
    }

    pub async fn rh_televerser_duerp(
        &self,
        date_effet: NaiveDate,
        nom: &str,
        mime_type: &str,
        octets: &[u8],
    ) -> Result<DuerpVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/sst/duerp/fichier",
            Some(json!({
                "date_effet": date_effet,
                "fichier": crate::depot_fichier(nom, mime_type, octets),
            })),
        )
        .await
    }

    pub async fn rh_duerp_cse(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        self.rh_geste(&format!("/rh/sst/duerp/{id}/cse"), json!({ "le": le }))
            .await
    }

    pub async fn rh_actions_prevention(
        &self,
        version: Uuid,
    ) -> Result<Vec<ActionPreventionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/sst/duerp/{version}/actions"),
            None,
        )
        .await
    }

    pub async fn rh_ajouter_action(
        &self,
        version: Uuid,
        libelle: &str,
        echeance_le: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/sst/duerp/{version}/actions"),
            json!({ "libelle": libelle, "echeance_le": echeance_le }),
        )
        .await
    }

    pub async fn rh_etat_action(&self, id: Uuid, etat: &str) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/sst/actions/{id}/etat"),
            json!({ "etat": etat }),
        )
        .await
    }

    pub async fn rh_epi(&self, salarie: Uuid) -> Result<Vec<EpiDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/sst/epi?salarie_id={salarie}"),
            None,
        )
        .await
    }

    pub async fn rh_remettre_epi(
        &self,
        salarie: Uuid,
        designation: &str,
        remis_le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            "/rh/sst/epi",
            json!({ "salarie_id": salarie, "designation": designation, "remis_le": remis_le }),
        )
        .await
    }

    pub async fn rh_restituer_epi(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/sst/epi/{id}/restitution"),
            json!({ "le": le }),
        )
        .await
    }

    // ───── Entretiens et formation ─────

    pub async fn rh_suivi_salaries(&self) -> Result<Vec<SalarieChoixDto>, ApiError> {
        self.appel(Methode::Get, "/rh/suivi/salaries", None).await
    }

    pub async fn rh_mon_suivi(&self) -> Result<MonSuiviDto, ApiError> {
        self.appel(Methode::Get, "/rh/moi/suivi", None).await
    }

    pub async fn rh_reglages_suivi(&self) -> Result<ReglagesSuiviDto, ApiError> {
        self.appel(Methode::Get, "/rh/reglages-suivi", None).await
    }

    pub async fn rh_fixer_reglages_suivi(&self, r: &ReglagesSuiviDto) -> Result<(), ApiError> {
        let _: Value = self
            .appel(Methode::Put, "/rh/reglages-suivi", Some(json!(r)))
            .await?;
        Ok(())
    }

    pub async fn rh_entretiens(&self) -> Result<Vec<EntretienListeDto>, ApiError> {
        self.appel(Methode::Get, "/rh/entretiens", None).await
    }

    pub async fn rh_entretien(&self, id: Uuid) -> Result<EntretienDto, ApiError> {
        self.appel(Methode::Get, &format!("/rh/entretiens/{id}"), None)
            .await
    }

    pub async fn rh_planifier_entretien(
        &self,
        salarie: Uuid,
        type_entretien: &str,
        prevu_le: NaiveDate,
        reprise_le: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/salaries/{salarie}/entretiens"),
            json!({ "type_entretien": type_entretien, "prevu_le": prevu_le, "reprise_le": reprise_le }),
        )
        .await
    }

    pub async fn rh_tenir_entretien(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/entretiens/{id}/tenue?tenu_le={le}"),
            json!({}),
        )
        .await
    }

    pub async fn rh_annuler_entretien(&self, id: Uuid) -> Result<(), ApiError> {
        self.rh_geste(&format!("/rh/entretiens/{id}/annulation"), json!({}))
            .await
    }

    pub async fn rh_ecrire_partie(
        &self,
        id: Uuid,
        partie: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/entretiens/{id}/parties"),
            json!({ "partie": partie, "texte": texte }),
        )
        .await
    }

    pub async fn rh_signer_partie(&self, id: Uuid, partie: &str) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/entretiens/{id}/signatures/{partie}"),
            json!({}),
        )
        .await
    }

    pub async fn rh_demander_formation(
        &self,
        salarie: Uuid,
        d: &DemanderFormationBody,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/salaries/{salarie}/formations"),
            json!({
                "intitule": d.intitule, "organisme": d.organisme, "heures": d.heures,
                "cout_centimes": d.cout_centimes, "souhaitee_du": d.souhaitee_du,
                "annee_plan": d.annee_plan, "entretien_id": d.entretien_id,
            }),
        )
        .await
    }

    pub async fn rh_plan_formation(&self, annee: i32) -> Result<PlanFormationDto, ApiError> {
        self.appel(Methode::Get, &format!("/rh/formations/plan/{annee}"), None)
            .await
    }

    pub async fn rh_decider_formation(
        &self,
        id: Uuid,
        accepter: bool,
        motif_refus: Option<&str>,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/formations/{id}/decision"),
            json!({ "accepter": accepter, "motif_refus": motif_refus }),
        )
        .await
    }

    pub async fn rh_inscrire_formation(
        &self,
        id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/formations/{id}/inscription"),
            json!({ "du": du, "au": au }),
        )
        .await
    }

    pub async fn rh_attester_formation(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/formations/{id}/attestation?attestation_le={le}"),
            json!({}),
        )
        .await
    }

    pub async fn rh_opco_formation(&self, id: Uuid, etat: &str) -> Result<(), ApiError> {
        self.rh_geste(
            &format!("/rh/formations/{id}/opco"),
            json!({ "opco_etat": etat }),
        )
        .await
    }

    pub async fn rh_annuler_formation(&self, id: Uuid) -> Result<(), ApiError> {
        self.rh_geste(&format!("/rh/formations/{id}/annulation"), json!({}))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_fichier_du_duerp_passe_par_le_relais() {
        assert_eq!(
            lien_fichier_duerp(Uuid::nil()),
            "/web/api/rh/sst/duerp/00000000-0000-0000-0000-000000000000/fichier"
        );
    }
}
