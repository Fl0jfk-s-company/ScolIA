//! Restauration (socle 40) : écrans restants de R1 et lots R6, R7, R8. Routes d'`ent-api` (`repas_gestion.rs`) ; le
//! serveur juge les droits, les délais et la visibilité des fiches.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InscriptionRepasDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub activite_id: Uuid,
    pub service: String,
    pub jours: [bool; 7],
    pub debut: NaiveDate,
    #[serde(default)]
    pub fin: Option<NaiveDate>,
    pub sans_payeur: bool,
    pub parti: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EleveProposeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub ecarte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LotInscriptionDto {
    pub apercu: bool,
    pub eleves: Vec<EleveProposeDto>,
    pub inscrits: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NonRepasVueDto {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub service: String,
    pub jour: NaiveDate,
    pub cause: String,
    pub annulable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneMoisDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub activite_id: Uuid,
    pub service: String,
    pub dus: i32,
    pub reserves: i32,
    pub servis: i32,
    pub non_comptes: i32,
    pub hors_droit: i32,
    pub remises: i32,
    pub causes: Vec<(String, i32)>,
    #[serde(default)]
    pub dus_valides: Option<i32>,
    #[serde(default)]
    pub dus_mois_precedent: Option<i32>,
    #[serde(default)]
    pub repas_officiel: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MoisRestaurationDto {
    pub mois: NaiveDate,
    #[serde(default)]
    pub version: Option<i32>,
    pub lignes: Vec<LigneMoisDto>,
    pub terminee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeRemiseDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub motif: String,
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PreferencesEleveDto {
    pub actives: bool,
    pub codes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PreferenceEleveLigneDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub codes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PreferencesVueDto {
    pub actives: bool,
    pub totaux: Vec<(String, i64)>,
    pub eleves: Vec<PreferenceEleveLigneDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommensalSaisieDto {
    pub nom: String,
    pub prenom: String,
    pub qualite: String,
    pub qualite_employeur: Option<String>,
    pub categorie_tarif: Option<String>,
    pub service_invitant: Option<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommensalDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub qualite: String,
    pub qualite_employeur: String,
    #[serde(default)]
    pub categorie_tarif: Option<String>,
    #[serde(default)]
    pub service_invitant: Option<String>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RepasCommensalDto {
    pub id: Uuid,
    pub commensal_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub activite_id: Uuid,
    pub service: String,
    pub jour: NaiveDate,
    pub servi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonRepasDto {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    #[serde(default)]
    pub reservation_id: Option<Uuid>,
    pub servi: bool,
    pub peut_reserver: bool,
    pub peut_annuler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PanierAttenduDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub remis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PaniersDuJourDto {
    pub sante_desactivee: bool,
    pub attendus: Vec<PanierAttenduDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommandeGroupeSaisieDto {
    pub jour: NaiveDate,
    pub nature: String,
    pub motif: String,
    pub libelle: String,
    pub nombre: i32,
    pub nb_vegetarien: i32,
    pub nb_sans_porc: i32,
    pub centre_cout: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommandeGroupeDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub motif: String,
    pub libelle: String,
    pub nombre: i32,
    pub nb_vegetarien: i32,
    pub nb_sans_porc: i32,
    #[serde(default)]
    pub centre_cout: Option<String>,
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneSortieDto {
    pub jour: NaiveDate,
    pub categorie: String,
    pub variante: String,
    pub quantite: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommandeSortieRecueDto {
    pub commande_id: Uuid,
    pub sortie: String,
    #[serde(default)]
    pub livraison_heure: Option<NaiveTime>,
    #[serde(default)]
    pub livraison_lieu: Option<String>,
    pub numero_avis: i32,
    pub modification_en_cours: bool,
    pub annulee: bool,
    pub confirmee: bool,
    pub lignes: Vec<LigneSortieDto>,
}

impl ApiClient {
    // ── R1 ──
    pub async fn repas_inscriptions(
        &self,
        date: NaiveDate,
        classe: &str,
    ) -> Result<Vec<InscriptionRepasDto>, ApiError> {
        let classe = crate::voyages::encoder(classe);
        self.appel(
            Methode::Get,
            &format!("/repas/inscriptions?date={date}&classe={classe}"),
            None,
        )
        .await
    }

    pub async fn repas_inscrire_classe(
        &self,
        classe: &str,
        activite_id: Uuid,
        jours: [bool; 7],
        debut: NaiveDate,
        apercu: bool,
    ) -> Result<LotInscriptionDto, ApiError> {
        let corps = json!({ "classe": classe, "activite_id": activite_id, "jours": jours, "debut": debut, "apercu": apercu });
        self.appel(Methode::Post, "/repas/inscriptions/classe", Some(corps))
            .await
    }

    pub async fn repas_reconduire(
        &self,
        du: NaiveDate,
        au: NaiveDate,
        debut: NaiveDate,
        apercu: bool,
    ) -> Result<LotInscriptionDto, ApiError> {
        let corps = json!({ "du": du, "au": au, "debut": debut, "apercu": apercu });
        self.appel(
            Methode::Post,
            "/repas/inscriptions/reconduction",
            Some(corps),
        )
        .await
    }

    pub async fn repas_non_repas_eleve(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<NonRepasVueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/non-repas?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /repas/non-repas/{id}/annuler` (lot R1).
    pub async fn repas_non_repas_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/non-repas/{id}/annuler"),
            None,
        )
        .await
    }

    // ── R6 ──
    pub async fn repas_mois(&self, mois: NaiveDate) -> Result<MoisRestaurationDto, ApiError> {
        self.appel(Methode::Get, &format!("/repas/mois?mois={mois}"), None)
            .await
    }

    pub async fn repas_mois_valider(&self, mois: NaiveDate) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Post, "/repas/mois", Some(json!({ "mois": mois })))
            .await?;
        Ok(())
    }

    pub async fn repas_mois_csv(&self, mois: NaiveDate) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/repas/mois/export?mois={mois}"))
            .await
    }

    pub async fn repas_mois_officiel(&self, mois: NaiveDate, csv: &str) -> Result<u64, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                "/repas/mois/officiel",
                Some(json!({ "mois": mois, "csv": csv })),
            )
            .await?;
        Ok(v["lignes"].as_u64().unwrap_or(0))
    }

    pub async fn repas_passages_csv(&self, jour: NaiveDate) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/repas/passages/export?jour={jour}"))
            .await
    }

    pub async fn repas_remises_a_decider(&self) -> Result<Vec<DemandeRemiseDto>, ApiError> {
        self.appel(Methode::Get, "/repas/remises", None).await
    }

    pub async fn repas_remises_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DemandeRemiseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/remises"),
            None,
        )
        .await
    }

    pub async fn repas_remise_demander(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        let corps = json!({ "du": du, "au": au, "motif": motif });
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/remises"),
            Some(corps),
        )
        .await
    }

    pub async fn repas_remise_decider(&self, id: Uuid, accordee: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/remises/{id}/decision"),
            Some(json!({ "accordee": accordee })),
        )
        .await
    }

    pub async fn repas_fin_inscription(
        &self,
        eleve: Uuid,
        date_fin: NaiveDate,
        contact_le: NaiveDate,
        aide_proposee: bool,
    ) -> Result<(), ApiError> {
        let corps = json!({ "eleve_id": eleve, "date_fin": date_fin, "contact_le": contact_le, "aide_proposee": aide_proposee });
        self.appel::<()>(Methode::Post, "/repas/fin-inscription", Some(corps))
            .await
    }

    // ── R7 ──
    pub async fn repas_preferences_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<PreferencesEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/preferences"),
            None,
        )
        .await
    }

    pub async fn repas_preferences_poser(
        &self,
        eleve: Uuid,
        codes: &[String],
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            &format!("/eleves/{eleve}/repas/preferences"),
            Some(json!({ "codes": codes })),
        )
        .await
    }

    pub async fn repas_preferences(&self) -> Result<PreferencesVueDto, ApiError> {
        self.appel(Methode::Get, "/repas/preferences", None).await
    }

    pub async fn repas_preferences_reglage(&self, actives: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            "/repas/preferences",
            Some(json!({ "actives": actives })),
        )
        .await
    }

    pub async fn repas_commensaux(&self) -> Result<Vec<CommensalDto>, ApiError> {
        self.appel(Methode::Get, "/repas/commensaux", None).await
    }

    pub async fn repas_commensal_creer(&self, c: &CommensalSaisieDto) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Post, "/repas/commensaux", Some(json!(c)))
            .await?;
        Ok(())
    }

    pub async fn repas_commensal_actif(&self, id: Uuid, actif: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/commensaux/{id}/actif"),
            Some(json!({ "actif": actif })),
        )
        .await
    }

    pub async fn repas_commensal_reserver(
        &self,
        id: Uuid,
        activite_id: Uuid,
        jours: &[NaiveDate],
    ) -> Result<u64, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/repas/commensaux/{id}/repas"),
                Some(json!({ "activite_id": activite_id, "jours": jours })),
            )
            .await?;
        Ok(v["poses"].as_u64().unwrap_or(0))
    }

    pub async fn repas_commensaux_repas(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<RepasCommensalDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/commensaux/repas?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn repas_commensaux_csv(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/repas/commensaux/repas/export?du={du}&au={au}"))
            .await
    }

    pub async fn repas_commensal_servir(&self, repas: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/commensaux/repas/{repas}/servi"),
            None,
        )
        .await
    }

    pub async fn repas_commensal_annuler(&self, repas: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/commensaux/repas/{repas}/annuler"),
            None,
        )
        .await
    }

    pub async fn repas_mon_repas(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<MonRepasDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/mon-repas?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn repas_mon_repas_reserver(
        &self,
        activite_id: Uuid,
        jour: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/repas/mon-repas",
            Some(json!({ "activite_id": activite_id, "jour": jour })),
        )
        .await
    }

    pub async fn repas_mon_repas_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/mon-repas/{id}/annuler"),
            None,
        )
        .await
    }

    // ── R8 ──
    pub async fn repas_paniers(&self) -> Result<PaniersDuJourDto, ApiError> {
        self.appel(Methode::Get, "/repas/paniers", None).await
    }

    pub async fn repas_panier_remettre(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/repas/paniers",
            Some(json!({ "eleve_id": eleve, "activite_id": activite_id })),
        )
        .await
    }

    pub async fn repas_commandes_groupe(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CommandeGroupeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/commandes?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn repas_commande_groupe_creer(
        &self,
        c: &CommandeGroupeSaisieDto,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Post, "/repas/commandes", Some(json!(c)))
            .await?;
        Ok(())
    }

    pub async fn repas_commande_groupe_statut(
        &self,
        id: Uuid,
        confirmer: bool,
    ) -> Result<(), ApiError> {
        let geste = if confirmer { "confirmer" } else { "annuler" };
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/commandes/{id}/{geste}"),
            None,
        )
        .await
    }

    pub async fn repas_commandes_sorties(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CommandeSortieRecueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/commandes-sorties?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn repas_commande_sortie_confirmer(
        &self,
        id: Uuid,
        numero_avis: i32,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/commandes-sorties/{id}/confirmer"),
            Some(json!({ "numero_avis": numero_avis })),
        )
        .await
    }
}
