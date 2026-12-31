//! Socle 8 : suivi des envois (N13), familles à prévenir (N8), diffusions (N9) et alertes d'urgence (N10).
//! Routes `/notifications/*` d'`ent-api` ; les droits et les règles sont au serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneEnvoi {
    pub avis_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub libelle: String,
    pub eleve: Option<String>,
    pub eleve_id: Option<Uuid>,
    pub destinataire: String,
    pub personne_id: Option<Uuid>,
    pub remise_id: Option<Uuid>,
    pub canal: Option<String>,
    pub statut: String,
    pub motif: Option<String>,
    pub exclusion: Option<String>,
    pub destination: Option<String>,
    pub planifiee_pour: Option<DateTime<Utc>>,
    pub transmise_le: Option<DateTime<Utc>>,
    pub remise_le: Option<DateTime<Utc>>,
    pub ouvert_le: Option<DateTime<Utc>>,
    pub lu_le: Option<DateTime<Utc>>,
    pub accuse_le: Option<DateTime<Utc>>,
}

/// Registre des traitements d'envoi (N13) : quelles données partent, chez qui, sur quelle base.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RegistreEnvois {
    pub traitements: Vec<TraitementEnvoi>,
    /// (code, titre) de chaque nature d'avis.
    pub natures: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TraitementEnvoi {
    pub traitement: String,
    pub donnees: String,
    pub sous_traitant: String,
    pub base: String,
}

/// Ce sur quoi porte un dossier de preuve : un avis, un élève ou une personne (au moins un), sur une période facultative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PorteeDossier {
    pub avis_id: Option<Uuid>,
    pub eleve_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
}

impl PorteeDossier {
    pub fn requete(&self) -> String {
        let ids = [
            ("avis_id", self.avis_id),
            ("eleve_id", self.eleve_id),
            ("personne_id", self.personne_id),
        ];
        let dates = [("du", self.du), ("au", self.au)];
        ids.iter()
            .filter_map(|(n, v)| v.map(|v| format!("{n}={v}")))
            .chain(
                dates
                    .iter()
                    .filter_map(|(n, v)| v.map(|v| format!("{n}={v}"))),
            )
            .collect::<Vec<_>>()
            .join("&")
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DossierPreuve {
    pub lignes: Vec<LigneEnvoi>,
    pub legende: Vec<(String, String)>,
    pub etabli_le: DateTime<Utc>,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct GelEnvoi {
    pub id: Uuid,
    pub avis_id: Uuid,
    pub libelle: String,
    pub avis_du: DateTime<Utc>,
    pub motif: String,
    pub jusqu_au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BruitNature {
    pub libelle: String,
    pub nature: String,
    pub avis: i64,
    pub destinataires: i64,
    pub lus: i64,
    pub envois_externes: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bruit {
    pub jours: i64,
    pub moyenne_par_semaine: f64,
    pub maximum_par_semaine: f64,
    pub natures: Vec<BruitNature>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ReglageBudget {
    pub sms_mensuel: Option<i32>,
    pub reserve_pct: i16,
    pub alerte_pct: i16,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BudgetEnvois {
    pub reglage: ReglageBudget,
    pub consomme: i64,
    pub alerte: bool,
    pub suspendus: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConservationEnvois {
    pub purge_active: bool,
    pub texte_jours: i32,
    pub preuve_jours: i32,
    pub metadonnees_jours: i32,
    pub sms_entrant_jours: i32,
    pub validee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct APrevenir {
    pub id: Uuid,
    pub libelle: String,
    pub eleve: Option<String>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub destinataire: String,
    pub echeance: DateTime<Utc>,
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BilanMatin {
    pub prevenues: i64,
    pub lues: i64,
    pub a_verifier: i64,
    pub non_jointes: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SmsRecu {
    pub id: Uuid,
    pub recu_le: DateTime<Utc>,
    pub expediteur: String,
    pub personne: Option<String>,
    pub texte: String,
    pub classement: String,
    pub traite: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Diffusion {
    pub id: Uuid,
    pub titre: String,
    pub texte: String,
    pub cible: String,
    pub statut: String,
    pub empreinte: String,
    pub nb_personnes: i32,
    pub nb_exclus: i32,
    pub nb_non_joignables: i32,
    pub nb_sms_segments: i32,
    pub quatre_yeux: bool,
    #[serde(default)]
    pub peut_valider: bool,
    pub annulable_jusqua: Option<DateTime<Utc>>,
    pub texte_externe: String,
    pub bloquants: Vec<String>,
    pub avertissements: Vec<String>,
    pub remise_simulee: bool,
    /// Envoi programmé revenu à confirmer : le nombre de destinataires vu auparavant.
    #[serde(default)]
    pub public_avant: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SuiviDiffusion {
    pub transmis: i64,
    pub lus: i64,
    pub non_lus: i64,
    pub exclus: i64,
    pub non_joignables: i64,
    pub relancable: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RapportEnvoi {
    pub titre: String,
    pub texte: String,
    pub lancee_le: Option<DateTime<Utc>>,
    pub etabli_le: DateTime<Utc>,
    pub lignes: Vec<LigneRapport>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneRapport {
    pub destinataire: String,
    pub role: String,
    pub eleve: Option<String>,
    pub canaux: String,
    pub envoye_le: Option<DateTime<Utc>>,
    pub ouvert_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DiffusionRecue {
    pub diffusion_id: Uuid,
    pub titre: String,
    pub texte: String,
    pub recue_le: Option<DateTime<Utc>>,
    pub lu_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ModeleUrgence {
    pub code: String,
    pub titre: String,
    pub texte: String,
    pub actif: bool,
    pub revision_due: bool,
    pub revu_le: Option<NaiveDate>,
    pub declenchable: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AudienceUrgence {
    pub personnels: i64,
    pub familles: i64,
    pub exclus: i64,
    pub non_joignables: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ApercuUrgence {
    pub preparation_id: Uuid,
    pub texte: String,
    pub exercice: bool,
    pub audience: AudienceUrgence,
    pub remise_simulee: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Urgence {
    pub id: Uuid,
    pub exercice: bool,
    pub texte: String,
    pub statut: String,
    pub declenche_le: DateTime<Utc>,
    pub audience: AudienceUrgence,
    pub remise_simulee: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TauxAccuses {
    pub total: i64,
    pub accuses: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SansAccuse {
    pub nom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SuiviUrgence {
    pub personnels: TauxAccuses,
    pub familles: TauxAccuses,
    pub sans_accuse: Vec<SansAccuse>,
    pub non_joignables: i64,
    pub exclus: i64,
    #[serde(default)]
    pub delai_median_s: Option<i64>,
    #[serde(default)]
    pub delai_dernier_s: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonAlerte {
    pub urgence_id: Uuid,
    pub exercice: bool,
    pub texte: String,
    pub statut: String,
    pub declenche_le: DateTime<Utc>,
    pub accuse_le: Option<DateTime<Utc>>,
}

impl ApiClient {
    pub async fn journal_envois(&self, statut: Option<&str>) -> Result<Vec<LigneEnvoi>, ApiError> {
        let q = statut.map(|s| format!("?statut={s}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("/notifications/journal{q}"), None)
            .await
    }
    pub async fn dossier_preuve(&self, p: PorteeDossier) -> Result<DossierPreuve, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/notifications/preuve?{}", p.requete()),
            None,
        )
        .await
    }
    pub async fn demasquer_envoi(&self, remise_id: Uuid, motif: &str) -> Result<String, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/remises/{remise_id}/demasquer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
    pub async fn gels_envois(&self) -> Result<Vec<GelEnvoi>, ApiError> {
        self.appel(Methode::Get, "/notifications/gels", None).await
    }
    pub async fn geler_envoi(
        &self,
        avis_id: Uuid,
        motif: &str,
        jusqu_au: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/notifications/gels",
            Some(json!({ "avis_id": avis_id, "motif": motif, "jusqu_au": jusqu_au })),
        )
        .await
    }
    pub async fn lever_gel_envoi(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/gels/{id}/lever"),
            None,
        )
        .await
    }
    pub async fn registre_envois(&self) -> Result<RegistreEnvois, ApiError> {
        self.appel(Methode::Get, "/notifications/registre", None)
            .await
    }
    pub async fn bruit_envois(&self) -> Result<Bruit, ApiError> {
        self.appel(Methode::Get, "/notifications/bruit", None).await
    }
    pub async fn budget_envois(&self) -> Result<BudgetEnvois, ApiError> {
        self.appel(Methode::Get, "/notifications/budget", None)
            .await
    }
    pub async fn regler_budget_envois(
        &self,
        sms_mensuel: Option<i32>,
        reserve_pct: i16,
        alerte_pct: i16,
    ) -> Result<BudgetEnvois, ApiError> {
        let corps = json!({ "sms_mensuel": sms_mensuel, "reserve_pct": reserve_pct, "alerte_pct": alerte_pct });
        self.appel(Methode::Put, "/notifications/budget", Some(corps))
            .await
    }
    pub async fn suspendre_canal_envois(
        &self,
        canal: &str,
        suspendu: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/notifications/canaux/{canal}"),
            Some(json!({ "suspendu": suspendu })),
        )
        .await
    }
    pub async fn conservation_envois(&self) -> Result<ConservationEnvois, ApiError> {
        self.appel(Methode::Get, "/notifications/conservation", None)
            .await
    }
    pub async fn regler_conservation_envois(
        &self,
        c: &ConservationEnvois,
    ) -> Result<ConservationEnvois, ApiError> {
        let corps = json!({ "purge_active": c.purge_active, "texte_jours": c.texte_jours, "preuve_jours": c.preuve_jours,
            "metadonnees_jours": c.metadonnees_jours, "sms_entrant_jours": c.sms_entrant_jours });
        self.appel(Methode::Put, "/notifications/conservation", Some(corps))
            .await
    }

    pub async fn familles_a_prevenir(&self) -> Result<Vec<APrevenir>, ApiError> {
        self.appel(Methode::Get, "/notifications/a-prevenir", None)
            .await
    }
    pub async fn resultat_appel_famille(&self, id: Uuid, resultat: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/a-prevenir/{id}/resultat"),
            Some(json!({ "resultat": resultat })),
        )
        .await
    }
    pub async fn bilan_matin_avis(&self) -> Result<BilanMatin, ApiError> {
        self.appel(Methode::Get, "/notifications/bilan", None).await
    }
    pub async fn sms_recus(&self) -> Result<Vec<SmsRecu>, ApiError> {
        self.appel(Methode::Get, "/notifications/sms-recus", None)
            .await
    }
    pub async fn traiter_sms_recu(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/sms-recus/{id}/traiter"),
            None,
        )
        .await
    }

    pub async fn diffusions(&self) -> Result<Vec<Diffusion>, ApiError> {
        self.appel(Methode::Get, "/notifications/diffusions", None)
            .await
    }
    pub async fn apercu_diffusion(
        &self,
        demande: serde_json::Value,
    ) -> Result<Diffusion, ApiError> {
        self.appel(
            Methode::Post,
            "/notifications/diffusions/apercu",
            Some(demande),
        )
        .await
    }
    pub async fn confirmer_diffusion(
        &self,
        id: Uuid,
        empreinte: &str,
        programmee_le: Option<DateTime<Utc>>,
    ) -> Result<Diffusion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/diffusions/{id}/confirmer"),
            Some(json!({ "empreinte": empreinte, "programmee_le": programmee_le })),
        )
        .await
    }
    /// `geste` : `valider`, `annuler`, `arreter` ou `relancer`.
    /// Correctif d'un message parti, aux seules personnes qui l'ont reçu : revient « à confirmer ».
    pub async fn corriger_diffusion(&self, id: Uuid, texte: &str) -> Result<Diffusion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/diffusions/{id}/corriger"),
            Some(json!({ "texte": texte })),
        )
        .await
    }
    pub async fn geste_diffusion(&self, id: Uuid, geste: &str) -> Result<Diffusion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/diffusions/{id}/{geste}"),
            None,
        )
        .await
    }
    pub async fn suivi_diffusion(&self, id: Uuid) -> Result<SuiviDiffusion, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/notifications/diffusions/{id}/suivi"),
            None,
        )
        .await
    }
    pub async fn rapport_diffusion(&self, id: Uuid) -> Result<RapportEnvoi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/notifications/diffusions/{id}/rapport"),
            None,
        )
        .await
    }
    pub async fn diffusions_recues(&self) -> Result<Vec<DiffusionRecue>, ApiError> {
        self.appel(Methode::Get, "/notifications/diffusions/recues", None)
            .await
    }
    pub async fn lire_diffusion(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/diffusions/{id}/lire"),
            None,
        )
        .await
    }

    pub async fn modeles_urgence(&self) -> Result<Vec<ModeleUrgence>, ApiError> {
        self.appel(Methode::Get, "/notifications/urgence/modeles", None)
            .await
    }
    /// `PUT /notifications/urgence/modeles/{code}` : texte adapté par l'établissement et mise en service.
    pub async fn regler_modele_urgence(
        &self,
        code: &str,
        texte: &str,
        actif: bool,
    ) -> Result<ModeleUrgence, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/notifications/urgence/modeles/{code}"),
            Some(serde_json::json!({ "texte": texte, "actif": actif })),
        )
        .await
    }
    pub async fn urgences(&self) -> Result<Vec<Urgence>, ApiError> {
        self.appel(Methode::Get, "/notifications/urgence", None)
            .await
    }
    pub async fn preparer_urgence(
        &self,
        demande: serde_json::Value,
    ) -> Result<ApercuUrgence, ApiError> {
        self.appel(
            Methode::Post,
            "/notifications/urgence/preparer",
            Some(demande),
        )
        .await
    }
    pub async fn declencher_urgence(&self, preparation_id: Uuid) -> Result<Urgence, ApiError> {
        self.appel(
            Methode::Post,
            "/notifications/urgence/declencher",
            Some(json!({ "preparation_id": preparation_id })),
        )
        .await
    }
    pub async fn suivi_urgence(&self, id: Uuid) -> Result<SuiviUrgence, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/notifications/urgence/{id}/suivi"),
            None,
        )
        .await
    }
    pub async fn mes_alertes(&self) -> Result<Vec<MonAlerte>, ApiError> {
        self.appel(Methode::Get, "/notifications/urgence/mes-alertes", None)
            .await
    }
    pub async fn accuser_alerte(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/urgence/{id}/accuser"),
            None,
        )
        .await
    }
}
