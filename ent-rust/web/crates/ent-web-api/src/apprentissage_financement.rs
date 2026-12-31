//! Financement OPCO du CFA, récapitulatif d'assiduité à l'employeur, apprentis sans employeur, réclamations et exports
//! (socle 51). Le serveur juge les droits et toutes les règles ; ce client ne fait que transporter. Montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReglageFinancementApi {
    pub minutes_par_jour: i32,
    pub pourcentages: [i16; 4],
    pub mois: [i16; 2],
    pub delai_recap_heures: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BaremeNpecApi {
    pub id: Uuid,
    pub diplome_code: String,
    pub branche_code: String,
    pub montant_annuel_centimes: i64,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceCfaApi {
    pub id: Uuid,
    pub annee: i16,
    pub rang: i16,
    pub montant_centimes: i64,
    pub exigible_le: NaiveDate,
    pub annulee: bool,
    pub facture_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierFinancementApi {
    pub montant_annuel_centimes: i64,
    pub total_du_centimes: i64,
    pub a_recalculer: bool,
    #[serde(default)]
    pub maintien: Option<MaintienCfaApi>,
    pub echeances: Vec<EcheanceCfaApi>,
}

/// Maintien en formation après une rupture ; `jusqu_au` absent quand le départ est immédiat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct MaintienCfaApi {
    pub jusqu_au: Option<NaiveDate>,
    pub date_examen: Option<NaiveDate>,
    pub fin_constatee: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AFacturerApi {
    pub id: Uuid,
    pub apprenti: String,
    pub montant_centimes: i64,
    pub exigible_le: NaiveDate,
    /// Solde à demander avant cette date, sinon il n'est plus dû.
    #[serde(default)]
    pub limite_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FacturationGroupeeApi {
    pub emises: usize,
    pub retenues: Vec<RetenueApi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RetenueApi {
    pub echeance_id: Uuid,
    pub raison: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FactureCfaApi {
    pub id: Uuid,
    pub numero: String,
    pub apprenti: String,
    pub destinataire: String,
    pub montant_centimes: i64,
    pub emise_le: NaiveDate,
    pub encaisse_centimes: i64,
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CertificatRealisationApi {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub minutes_prevues: i64,
    pub minutes_realisees: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneRecapApi {
    pub jour: NaiveDate,
    pub periode: String,
    pub minutes_manquees: i32,
    pub justifiee: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct ReglageEmployeurApi {
    pub informer_titulaires: bool,
    pub motif_exclusion: bool,
    pub heures_distance: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttestationEmployeurApi {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub texte: String,
    pub vue: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HeuresDistanceApi {
    pub jour: NaiveDate,
    pub minutes: i32,
    pub preuve: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviEmployeurApi {
    pub infos: Vec<crate::InfoEmployeurApi>,
    pub attestations: Vec<AttestationEmployeurApi>,
    pub heures: Vec<HeuresDistanceApi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RecapEmployeurApi {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub valide_le: Option<DateTime<Utc>>,
    pub validable_le: DateTime<Utc>,
    pub signalement: Option<String>,
    pub lignes: Vec<LigneRecapApi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SansEmployeurApi {
    pub nom: String,
    pub prenom: String,
    pub depuis: NaiveDate,
    #[serde(default)]
    pub maintien_jusqu_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReclamationCfaApi {
    pub id: Uuid,
    pub recue_le: NaiveDate,
    pub origine: String,
    pub objet: String,
    pub traitement: Option<String>,
    pub close_le: Option<NaiveDate>,
}

impl ApiClient {
    async fn cfa_octets(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn cfa_reglage(&self) -> Result<ReglageFinancementApi, ApiError> {
        self.appel(Methode::Get, "/apprentissage/financement/reglage", None)
            .await
    }

    pub async fn cfa_reglage_enregistrer(&self, r: &ReglageFinancementApi) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/financement/reglage",
            Some(serde_json::json!({ "minutes_par_jour": r.minutes_par_jour, "pourcentages": r.pourcentages, "mois": r.mois,
                "delai_recap_heures": r.delai_recap_heures })),
        )
        .await
    }

    pub async fn cfa_baremes(&self) -> Result<Vec<BaremeNpecApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/financement/baremes", None)
            .await
    }

    pub async fn cfa_bareme_enregistrer(
        &self,
        diplome: &str,
        branche: &str,
        centimes: i64,
        du: NaiveDate,
        reference: &str,
    ) -> Result<Uuid, ApiError> {
        let reference = (!reference.trim().is_empty()).then_some(reference.trim());
        self.appel(
            Methode::Post,
            "/apprentissage/financement/baremes",
            Some(serde_json::json!({ "diplome_code": diplome, "branche_code": branche, "montant_annuel_centimes": centimes, "du": du,
                "reference": reference })),
        )
        .await
    }

    pub async fn cfa_dossier(&self, contrat: Uuid) -> Result<DossierFinancementApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/financement/contrats/{contrat}"),
            None,
        )
        .await
    }

    pub async fn cfa_prendre_en_charge(
        &self,
        contrat: Uuid,
        branche: &str,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/contrats/{contrat}"),
            Some(serde_json::json!({ "branche_code": branche })),
        )
        .await
    }

    pub async fn cfa_recalculer(&self, contrat: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/contrats/{contrat}/recalculer"),
            None,
        )
        .await
    }

    pub async fn cfa_participation(&self, contrat: Uuid, centimes: i64) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/contrats/{contrat}/participation"),
            Some(serde_json::json!({ "montant_centimes": centimes })),
        )
        .await
    }

    pub async fn cfa_a_facturer(&self) -> Result<Vec<AFacturerApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/financement/a-facturer", None)
            .await
    }

    pub async fn cfa_facturer(&self, echeance: Uuid) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/echeances/{echeance}/facturer"),
            None,
        )
        .await
    }

    pub async fn cfa_facturer_tout(&self) -> Result<FacturationGroupeeApi, ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/financement/facturer-tout",
            None,
        )
        .await
    }

    pub async fn cfa_factures(&self) -> Result<Vec<FactureCfaApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/financement/factures", None)
            .await
    }

    pub async fn cfa_facture_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.cfa_octets(&format!("/apprentissage/financement/factures/{id}/pdf"))
            .await
    }

    pub async fn cfa_suivi(
        &self,
        facture: Uuid,
        nature: &str,
        le: NaiveDate,
        centimes: Option<i64>,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/factures/{facture}/suivi"),
            Some(serde_json::json!({ "nature": nature, "le": le, "montant_centimes": centimes, "motif": motif })),
        )
        .await
    }

    pub async fn cfa_maintien(
        &self,
        contrat: Uuid,
        date_examen: Option<NaiveDate>,
        fin_constatee: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/contrats/{contrat}/maintien"),
            Some(serde_json::json!({ "date_examen": date_examen, "fin_constatee": fin_constatee })),
        )
        .await
    }

    pub async fn cfa_attestation_presence(&self, contrat: Uuid) -> Result<Vec<u8>, ApiError> {
        self.cfa_octets(&format!(
            "/apprentissage/contrats/{contrat}/attestation-presence"
        ))
        .await
    }

    pub async fn cfa_certificats(
        &self,
        contrat: Uuid,
    ) -> Result<Vec<CertificatRealisationApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/financement/contrats/{contrat}/certificats"),
            None,
        )
        .await
    }

    pub async fn cfa_certifier(
        &self,
        contrat: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/financement/contrats/{contrat}/certificats"),
            Some(serde_json::json!({ "du": du, "au": au })),
        )
        .await
    }

    pub async fn cfa_certificat_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.cfa_octets(&format!("/apprentissage/financement/certificats/{id}/pdf"))
            .await
    }

    pub async fn cfa_recaps(&self, contrat: Uuid) -> Result<Vec<RecapEmployeurApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/contrats/{contrat}/recaps"),
            None,
        )
        .await
    }

    pub async fn cfa_recap_preparer(
        &self,
        contrat: Uuid,
        lundi: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/recaps"),
            Some(serde_json::json!({ "lundi": lundi })),
        )
        .await
    }

    pub async fn cfa_recap_valider(&self, recap: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/recaps/{recap}/valider"),
            None,
        )
        .await
    }

    pub async fn cfa_suivi_employeur(&self, contrat: Uuid) -> Result<SuiviEmployeurApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/contrats/{contrat}/employeur"),
            None,
        )
        .await
    }

    pub async fn cfa_exclusion(
        &self,
        contrat: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/exclusions"),
            Some(serde_json::json!({ "du": du, "au": au, "motif": motif })),
        )
        .await
    }

    pub async fn cfa_heures_distance(
        &self,
        contrat: Uuid,
        jour: NaiveDate,
        minutes: i32,
        preuve: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/heures-distance"),
            Some(serde_json::json!({ "jour": jour, "minutes": minutes, "preuve": preuve })),
        )
        .await
    }

    pub async fn cfa_attestation_vue(&self, attestation: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/employeur/attestations/{attestation}/vue"),
            None,
        )
        .await
    }

    pub async fn cfa_reglage_employeur(&self) -> Result<ReglageEmployeurApi, ApiError> {
        self.appel(Methode::Get, "/apprentissage/employeur/reglage", None)
            .await
    }

    pub async fn cfa_reglage_employeur_enregistrer(
        &self,
        r: &ReglageEmployeurApi,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/employeur/reglage",
            Some(
                serde_json::json!({ "informer_titulaires": r.informer_titulaires,
                "motif_exclusion": r.motif_exclusion, "heures_distance": r.heures_distance }),
            ),
        )
        .await
    }

    pub async fn cfa_fermeture(&self, du: NaiveDate, au: NaiveDate) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/apprentissage/employeur/fermetures",
                Some(serde_json::json!({ "du": du, "au": au })),
            )
            .await?;
        Ok(())
    }

    pub async fn cfa_sans_employeur(&self) -> Result<Vec<SansEmployeurApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/sans-employeur", None)
            .await
    }

    pub async fn cfa_reclamations(&self) -> Result<Vec<ReclamationCfaApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/reclamations", None)
            .await
    }

    pub async fn cfa_reclamation_creer(
        &self,
        recue_le: NaiveDate,
        origine: &str,
        objet: &str,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/reclamations",
            Some(serde_json::json!({ "recue_le": recue_le, "origine": origine, "objet": objet })),
        )
        .await
    }

    pub async fn cfa_reclamation_traiter(
        &self,
        id: Uuid,
        traitement: &str,
        close_le: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/reclamations/{id}/traiter"),
            Some(serde_json::json!({ "traitement": traitement, "close_le": close_le })),
        )
        .await
    }

    /// `genre` : `sifa` ou `bpf`.
    pub async fn cfa_export(&self, genre: &str, annee: i32) -> Result<Vec<u8>, ApiError> {
        self.cfa_octets(&format!("/apprentissage/exports/{genre}/{annee}"))
            .await
    }
}
