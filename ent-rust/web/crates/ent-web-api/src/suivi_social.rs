//! Socle 36 : gestes du psychologue (accords, oppositions, envoi), fonds social (dépôt, instruction, commission, urgence),
//! suite de la cellule de veille et agrégats. Le serveur juge chaque droit.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConsentementDto {
    pub id: Uuid,
    pub objet: String,
    pub titulaire_user_id: Uuid,
    pub donne_le: DateTime<Utc>,
    pub retire_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OppositionDto {
    pub id: Uuid,
    pub le: DateTime<Utc>,
    pub leve_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeAideDto {
    pub id: Uuid,
    pub numero_anonyme: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub deposee_le: DateTime<Utc>,
    pub instruite: bool,
    pub montant_accorde_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommissionDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub annee: i32,
    pub tenue_le: NaiveDate,
    pub dossiers: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LignePvDto {
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierAnonymeDto {
    pub demande_id: Uuid,
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub tranche_ressources_code: String,
    pub composition_code: String,
    pub avis_ass: String,
    pub decide: bool,
}

/// Dossier instruit et non décidé, sans identité ; l'avis n'est rendu qu'au chef qui peut décider en urgence.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierEnAttenteDto {
    pub demande_id: Uuid,
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub avis_ass: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct UrgenceDto {
    pub decision_id: Uuid,
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_accorde_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActionVeilleDto {
    pub id: Uuid,
    pub action_code: String,
    pub responsable_user_id: Uuid,
    pub echeance: NaiveDate,
    pub faite_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReunionVeilleDto {
    pub id: Uuid,
    pub prevue_le: NaiveDate,
    pub tenue_le: Option<DateTime<Utc>>,
    pub points: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StatistiquesSuiviDto {
    pub annee: i32,
    pub entretiens: Option<i64>,
    pub demandes_eleves: Option<i64>,
    pub situations_veille: Option<i64>,
    pub aides_demandees: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TitulaireDto {
    pub user_id: Uuid,
    pub nom: String,
}

/// Pastille « un suivi existe » : au plus la fonction du professionnel.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "reponse", content = "fonction", rename_all = "snake_case")]
pub enum PastilleDto {
    Oui(String),
    Inconnu,
}

#[derive(Deserialize)]
struct Cree {
    id: Uuid,
}

impl ApiClient {
    async fn poster(&self, chemin: &str, corps: Value) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Post, chemin, Some(corps))
            .await
            .map(|_| ())
    }

    // ── Psychologue ──

    pub async fn suivi_psy_consentements(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ConsentementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/psy/consentements/eleve/{eleve}"),
            None,
        )
        .await
    }

    pub async fn suivi_psy_consentir(
        &self,
        eleve: Uuid,
        objet: &str,
        titulaire: Uuid,
    ) -> Result<(), ApiError> {
        self.poster(
            "/suivi/psy/consentements",
            json!({ "eleve_id": eleve, "objet": objet, "titulaire_user_id": titulaire }),
        )
        .await
    }

    pub async fn suivi_psy_retirer_consentement(&self, id: Uuid) -> Result<(), ApiError> {
        self.poster(&format!("/suivi/psy/consentements/{id}/retrait"), json!({}))
            .await
    }

    pub async fn suivi_psy_oppositions(&self, eleve: Uuid) -> Result<Vec<OppositionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/psy/oppositions/eleve/{eleve}"),
            None,
        )
        .await
    }

    pub async fn suivi_psy_opposition(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.poster("/suivi/psy/oppositions", json!({ "eleve_id": eleve }))
            .await
    }

    pub async fn suivi_psy_lever_opposition(&self, id: Uuid) -> Result<(), ApiError> {
        self.poster(&format!("/suivi/psy/oppositions/{id}/levee"), json!({}))
            .await
    }

    pub async fn suivi_psy_communiquer(
        &self,
        eleve: Uuid,
        destinataire: Uuid,
        texte: &str,
        malgre_opposition: bool,
    ) -> Result<(), ApiError> {
        self.poster(
            "/suivi/psy/communications",
            json!({ "eleve_id": eleve, "destinataire_user_id": destinataire, "texte": texte, "malgre_opposition": malgre_opposition }),
        )
        .await
    }

    pub async fn suivi_psy_titulaires(&self, eleve: Uuid) -> Result<Vec<TitulaireDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/psy/titulaires/{eleve}"),
            None,
        )
        .await
    }

    // ── Fonds social ──

    pub async fn suivi_fonds_ouvrir_exercice(
        &self,
        annee: i32,
        cantine: i64,
        general: i64,
    ) -> Result<(), ApiError> {
        self.poster(
            "/suivi/fonds-social/exercices",
            json!({ "annee": annee, "credit_cantine_centimes": cantine, "credit_general_centimes": general }),
        )
        .await
    }

    /// Rend le numéro anonyme de la demande déposée.
    pub async fn suivi_fonds_deposer(
        &self,
        eleve: Uuid,
        nature: &str,
        montant: i64,
    ) -> Result<String, ApiError> {
        #[derive(Deserialize)]
        struct Depose {
            numero_anonyme: String,
        }
        let r: Depose = self
            .appel(
                Methode::Post,
                "/suivi/fonds-social/demandes",
                Some(json!({ "eleve_id": eleve, "nature_code": nature, "montant_centimes": montant })),
            )
            .await?;
        Ok(r.numero_anonyme)
    }

    pub async fn suivi_fonds_demandes(&self) -> Result<Vec<DemandeAideDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/fonds-social/demandes", None)
            .await
    }

    pub async fn suivi_fonds_en_attente(&self) -> Result<Vec<DossierEnAttenteDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/suivi/fonds-social/dossiers-en-attente",
            None,
        )
        .await
    }

    pub async fn suivi_fonds_instruire(
        &self,
        id: Uuid,
        tranche: &str,
        composition: &str,
        avis: &str,
    ) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/fonds-social/demandes/{id}/instruction"),
            json!({ "tranche_ressources_code": tranche, "composition_code": composition, "avis_ass": avis }),
        )
        .await
    }

    pub async fn suivi_fonds_commissions(&self) -> Result<Vec<CommissionDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/fonds-social/commissions", None)
            .await
    }

    pub async fn suivi_fonds_creer_commission(
        &self,
        exercice: Uuid,
        tenue_le: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let r: Cree = self
            .appel(
                Methode::Post,
                "/suivi/fonds-social/commissions",
                Some(json!({ "exercice_id": exercice, "tenue_le": tenue_le })),
            )
            .await?;
        Ok(r.id)
    }

    pub async fn suivi_fonds_inscrire(
        &self,
        commission: Uuid,
        demande: Uuid,
    ) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/fonds-social/commissions/{commission}/inscription"),
            json!({ "demande_id": demande }),
        )
        .await
    }

    /// Retrait d'un commissaire qui reconnaît la famille (définitif).
    pub async fn suivi_fonds_retirer(&self, demande: Uuid) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/fonds-social/dossiers/{demande}/retrait"),
            json!({}),
        )
        .await
    }

    pub async fn suivi_fonds_proces_verbal(
        &self,
        commission: Uuid,
    ) -> Result<Vec<LignePvDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/fonds-social/commissions/{commission}/proces-verbal"),
            None,
        )
        .await
    }

    pub async fn suivi_fonds_dossiers(
        &self,
        commission: Uuid,
    ) -> Result<Vec<DossierAnonymeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/fonds-social/commissions/{commission}/dossiers"),
            None,
        )
        .await
    }

    pub async fn suivi_fonds_decider(
        &self,
        commission: Uuid,
        demande: Uuid,
        montant: i64,
        nature: &str,
    ) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/fonds-social/commissions/{commission}/decision"),
            json!({ "demande_id": demande, "montant_accorde_centimes": montant, "nature_code": nature }),
        )
        .await
    }

    pub async fn suivi_fonds_urgence(
        &self,
        demande: Uuid,
        montant: i64,
        nature: &str,
    ) -> Result<(), ApiError> {
        self.poster(
            "/suivi/fonds-social/urgence",
            json!({ "demande_id": demande, "montant_accorde_centimes": montant, "nature_code": nature }),
        )
        .await
    }

    pub async fn suivi_fonds_urgences_a_ratifier(&self) -> Result<Vec<UrgenceDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/suivi/fonds-social/urgences-a-ratifier",
            None,
        )
        .await
    }

    pub async fn suivi_fonds_ratifier(&self, decision: Uuid) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/fonds-social/decisions/{decision}/ratification"),
            json!({}),
        )
        .await
    }

    // ── Cellule de veille ──

    pub async fn suivi_veille_actions(
        &self,
        situation: Uuid,
    ) -> Result<Vec<ActionVeilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/veille/situations/{situation}/actions"),
            None,
        )
        .await
    }

    pub async fn suivi_veille_ajouter_action(
        &self,
        situation: Uuid,
        action: &str,
        responsable: Uuid,
        echeance: NaiveDate,
    ) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/veille/situations/{situation}/actions"),
            json!({ "action_code": action, "responsable_user_id": responsable, "echeance": echeance }),
        )
        .await
    }

    pub async fn suivi_veille_action_faite(&self, action: Uuid) -> Result<(), ApiError> {
        self.poster(&format!("/suivi/veille/actions/{action}/faite"), json!({}))
            .await
    }

    pub async fn suivi_veille_referent(
        &self,
        situation: Uuid,
        referent: Uuid,
    ) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/veille/situations/{situation}/referent"),
            json!({ "referent_user_id": referent }),
        )
        .await
    }

    /// Rend l'identifiant de l'information, sur laquelle une opposition peut se poser.
    pub async fn suivi_veille_informer_famille(
        &self,
        situation: Uuid,
        titulaire: Uuid,
    ) -> Result<Uuid, ApiError> {
        let r: Cree = self
            .appel(
                Methode::Post,
                &format!("/suivi/veille/situations/{situation}/famille"),
                Some(json!({ "titulaire_user_id": titulaire })),
            )
            .await?;
        Ok(r.id)
    }

    pub async fn suivi_veille_opposition_famille(&self, information: Uuid) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/veille/famille/{information}/opposition"),
            json!({}),
        )
        .await
    }

    pub async fn suivi_veille_reunions(&self) -> Result<Vec<ReunionVeilleDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/veille/reunions", None)
            .await
    }

    pub async fn suivi_veille_preparer_reunion(
        &self,
        prevue_le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.poster("/suivi/veille/reunions", json!({ "prevue_le": prevue_le }))
            .await
    }

    pub async fn suivi_veille_point(
        &self,
        reunion: Uuid,
        situation: Uuid,
        decision: &str,
    ) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/veille/reunions/{reunion}/points"),
            json!({ "situation_id": situation, "decision_code": decision }),
        )
        .await
    }

    pub async fn suivi_veille_tenir(&self, reunion: Uuid) -> Result<(), ApiError> {
        self.poster(
            &format!("/suivi/veille/reunions/{reunion}/tenue"),
            json!({}),
        )
        .await
    }

    pub async fn suivi_veille_titulaires(
        &self,
        situation: Uuid,
    ) -> Result<Vec<TitulaireDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/veille/situations/{situation}/famille"),
            None,
        )
        .await
    }

    // ── Agrégats ──

    pub async fn suivi_pastille(&self, eleve: Uuid) -> Result<PastilleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/liaisons/pastille/{eleve}"),
            None,
        )
        .await
    }

    pub async fn suivi_statistiques(&self) -> Result<StatistiquesSuiviDto, ApiError> {
        self.appel(Methode::Get, "/suivi/liaisons/statistiques", None)
            .await
    }
}
