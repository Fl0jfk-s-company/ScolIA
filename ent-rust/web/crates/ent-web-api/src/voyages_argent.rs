//! Argent d'un voyage (socle 42, V2a) : routes `/voyages/{id}/argent/*` d'`ent-api`, inchangées. Les types du serveur
//! vivent dans `ent-db` (que le web n'importe pas) : on en lit ici le strict nécessaire pour l'écran ; tout champ
//! inconnu est ignoré, tout champ absent a une valeur neutre. Droits, doubles validations et seuils : le serveur décide.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Nombres agrégés vus par l'organisateur (jamais un nom).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct EtatArgentVoyage {
    #[serde(default)]
    pub participants_payants: i64,
    #[serde(default)]
    pub soldes: i64,
    #[serde(default)]
    pub a_jour: i64,
    #[serde(default)]
    pub plans_en_cours: i64,
    #[serde(default)]
    pub en_retard: i64,
    #[serde(default)]
    pub a_definir: i64,
    #[serde(default)]
    pub du_total_centimes: i64,
    #[serde(default)]
    pub verse_total_centimes: i64,
    #[serde(default)]
    pub reste_total_centimes: i64,
    #[serde(default)]
    pub gratuite: bool,
    #[serde(default)]
    pub masque: bool,
}

/// Une part d'un payeur pour un participant (vue nominative ; le responsable désigné reçoit moins de champs).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LignePaiementVoyage {
    pub participant_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub compte_id: Uuid,
    pub payeur: String,
    pub part_centimes: i64,
    pub verse_centimes: i64,
    #[serde(default)]
    pub aides_centimes: i64,
    pub reste_centimes: i64,
    #[serde(default)]
    pub retard_centimes: i64,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VersementVoyage {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub compte_id: Uuid,
    /// `versement` ou `annulation`.
    pub sens: String,
    pub moyen: String,
    pub montant_centimes: i64,
    pub date_valeur: chrono::NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub annule_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AideVoyage {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub sens: String,
    pub source: String,
    pub montant_centimes: i64,
    #[serde(default)]
    pub annule_id: Option<Uuid>,
    pub motif: String,
    #[serde(default)]
    pub a_restituer: bool,
}

/// Réponse à une demande d'aide : appliquée, ou en attente d'une seconde validation (seuil dépassé).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DecisionAideVoyage {
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AvoirVoyage {
    pub id: Uuid,
    pub participant_id: Uuid,
    #[serde(default)]
    pub motif_code: String,
    #[serde(default)]
    pub paye_net_centimes: i64,
    #[serde(default)]
    pub frais_retenus_centimes: i64,
    pub montant_propose_centimes: i64,
    /// `propose`, `a_revoir`, `retenu` ou `ecarte`.
    pub statut: String,
    #[serde(default)]
    pub montant_retenu_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReportVoyage {
    pub id: Uuid,
    pub de_participant_id: Uuid,
    pub vers_participant_id: Uuid,
    pub sens: String,
    pub montant_centimes: i64,
    #[serde(default)]
    pub annule_id: Option<Uuid>,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AcompteVoyage {
    pub id: Uuid,
    pub raison_sociale: String,
    pub libelle: String,
    pub montant_centimes: i64,
    pub echeance: chrono::NaiveDate,
    pub statut: String,
    #[serde(default)]
    pub paye_le: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub paye_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneBordereauVoyage {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub numero_cheque: String,
    pub montant_centimes: i64,
    #[serde(default)]
    pub pointee: bool,
    #[serde(default)]
    pub recue: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RemiseBordereauVoyage {
    pub nb_recus: i32,
    pub total_recu_centimes: i64,
    #[serde(default)]
    pub ecart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BordereauVoyage {
    pub id: Uuid,
    pub jour_collecte: chrono::NaiveDate,
    pub nb_cheques: i32,
    pub total_centimes: i64,
    #[serde(default)]
    pub remise: Option<RemiseBordereauVoyage>,
    #[serde(default)]
    pub en_attente: bool,
    #[serde(default)]
    pub lignes: Vec<LigneBordereauVoyage>,
}

/// Demande d'aide ou de report ; au-delà du seuil, elle attend une seconde personne.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeArgentVoyage {
    pub id: Uuid,
    /// `aide` ou `report`.
    pub nature: String,
    pub participant_id: Uuid,
    #[serde(default)]
    pub vers_participant_id: Option<Uuid>,
    #[serde(default)]
    pub source: Option<String>,
    pub montant_centimes: i64,
    pub motif: String,
    pub demande_par_user_id: Uuid,
    /// `en_attente`, `expiree`, `appliquee`, `refusee` ou `retiree`.
    pub statut: String,
}

impl ApiClient {
    /// `GET /voyages/{id}/argent/demandes`.
    pub async fn voyage_argent_demandes(
        &self,
        id: Uuid,
    ) -> Result<Vec<DemandeArgentVoyage>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/argent/demandes"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/argent/demandes/{did}/validation` : par une **autre** personne que le demandeur.
    pub async fn voyage_argent_valider_demande(
        &self,
        id: Uuid,
        demande: Uuid,
    ) -> Result<DecisionAideVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/demandes/{demande}/validation"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/argent/demandes/{did}/refus` : refus, ou retrait par le demandeur. Rend le statut.
    pub async fn voyage_argent_refuser_demande(
        &self,
        id: Uuid,
        demande: Uuid,
        motif: &str,
    ) -> Result<String, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/demandes/{demande}/refus"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /voyages/{id}/argent/avoirs` : avoirs proposés par le calcul (annulation, désistement).
    pub async fn voyage_argent_avoirs(&self, id: Uuid) -> Result<Vec<AvoirVoyage>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/argent/avoirs"), None)
            .await
    }

    /// `POST /voyages/{id}/argent/avoirs/{aid}/decision` ; `decision` : `retenu` ou `ecarte`.
    pub async fn voyage_argent_decider_avoir(
        &self,
        id: Uuid,
        avoir: Uuid,
        decision: &str,
        montant_retenu: Option<String>,
        motif_code: Option<String>,
        motif: &str,
    ) -> Result<AvoirVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/avoirs/{avoir}/decision"),
            Some(json!({
                "decision": decision,
                "montant_retenu": montant_retenu,
                "motif_code": motif_code,
                "motif": motif,
            })),
        )
        .await
    }

    /// `GET /voyages/{id}/argent/reports`.
    pub async fn voyage_argent_reports(&self, id: Uuid) -> Result<Vec<ReportVoyage>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/argent/reports"), None)
            .await
    }

    /// `POST /voyages/{id}/argent/reports` : reporte un versement d'un enfant à un autre du même payeur.
    #[allow(clippy::too_many_arguments)]
    pub async fn voyage_argent_reporter(
        &self,
        id: Uuid,
        de: Uuid,
        vers: Uuid,
        compte_id: Uuid,
        montant: &str,
        motif: &str,
        cle: &str,
    ) -> Result<DecisionAideVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/reports"),
            Some(json!({
                "de_participant_id": de,
                "vers_participant_id": vers,
                "compte_id": compte_id,
                "montant": montant,
                "motif": motif,
                "cle": cle,
            })),
        )
        .await
    }

    /// `POST /voyages/{id}/argent/reports/{rid}/annulation`.
    pub async fn voyage_argent_annuler_report(
        &self,
        id: Uuid,
        report: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/voyages/{id}/argent/reports/{report}/annulation"),
            Some(json!({ "motif": motif })),
        )
        .await
        .map(|_| ())
    }

    /// `GET /voyages/{id}/argent/acomptes` : acomptes à verser aux prestataires.
    pub async fn voyage_argent_acomptes(&self, id: Uuid) -> Result<Vec<AcompteVoyage>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/argent/acomptes"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/argent/acomptes` (201).
    pub async fn voyage_argent_creer_acompte(
        &self,
        id: Uuid,
        prestataire_id: Uuid,
        libelle: &str,
        montant: &str,
        echeance: chrono::NaiveDate,
    ) -> Result<AcompteVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/acomptes"),
            Some(json!({
                "prestataire_id": prestataire_id,
                "libelle": libelle,
                "montant": montant,
                "echeance": echeance,
            })),
        )
        .await
    }

    /// `POST /voyages/{id}/argent/acomptes/{aid}/paiement` : constate le paiement (montant et date par défaut : ceux de l'acompte).
    pub async fn voyage_argent_payer_acompte(
        &self,
        id: Uuid,
        acompte: Uuid,
        reference: Option<String>,
    ) -> Result<AcompteVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/acomptes/{acompte}/paiement"),
            Some(json!({ "reference": reference })),
        )
        .await
    }

    /// `POST /voyages/{id}/argent/acomptes/{aid}/annulation` (204).
    pub async fn voyage_argent_annuler_acompte(
        &self,
        id: Uuid,
        acompte: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/voyages/{id}/argent/acomptes/{acompte}/annulation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /voyages/{id}/argent/bordereaux` : chèques collectés par l'organisateur et leur remise à l'établissement.
    pub async fn voyage_argent_bordereaux(
        &self,
        id: Uuid,
    ) -> Result<Vec<BordereauVoyage>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/argent/bordereaux"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/argent/bordereaux/lignes/{lid}/pointage` : le chèque reçu devient un versement du payeur choisi.
    pub async fn voyage_argent_pointer_cheque(
        &self,
        id: Uuid,
        ligne: Uuid,
        compte_id: Uuid,
    ) -> Result<VersementVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/bordereaux/lignes/{ligne}/pointage"),
            Some(json!({ "compte_id": compte_id })),
        )
        .await
    }

    /// `POST /voyages/{id}/argent/bordereaux` (201) : l'organisateur saisit les chèques collectés. `total` : texte
    /// français (`125,50`) ; le serveur vérifie que le nombre et le total correspondent aux lignes.
    pub async fn voyage_argent_saisir_bordereau(
        &self,
        id: Uuid,
        nb_cheques: i32,
        total: &str,
        lignes: &[(Uuid, String, String)],
    ) -> Result<(), ApiError> {
        let lignes: Vec<serde_json::Value> = lignes
            .iter()
            .map(|(p, n, m)| json!({ "participant_id": p, "numero_cheque": n, "montant": m }))
            .collect();
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/voyages/{id}/argent/bordereaux"),
            Some(json!({ "nb_cheques": nb_cheques, "total": total, "lignes": lignes })),
        )
        .await
        .map(|_| ())
    }

    /// `POST /voyages/{id}/argent/bordereaux/{bid}/remise` : les lignes `recues` ; les autres sont « manquantes ».
    pub async fn voyage_argent_remettre_bordereau(
        &self,
        id: Uuid,
        bordereau: Uuid,
        recues: &[Uuid],
        note: Option<String>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/voyages/{id}/argent/bordereaux/{bordereau}/remise"),
            Some(json!({ "recues": recues, "note": note })),
        )
        .await
        .map(|_| ())
    }

    /// `GET /voyages/{id}/argent`.
    pub async fn voyage_argent_etat(&self, id: Uuid) -> Result<EtatArgentVoyage, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/argent"), None)
            .await
    }

    /// `GET /voyages/{id}/argent/paiements`.
    pub async fn voyage_argent_paiements(
        &self,
        id: Uuid,
    ) -> Result<Vec<LignePaiementVoyage>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/argent/paiements"),
            None,
        )
        .await
    }

    /// `GET /voyages/{id}/argent/versements`.
    pub async fn voyage_argent_versements(
        &self,
        id: Uuid,
    ) -> Result<Vec<VersementVoyage>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/argent/versements"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/argent/versements` (201). `montant` : texte français (`125,50`), jamais un nombre.
    pub async fn voyage_argent_verser(
        &self,
        id: Uuid,
        participant_id: Uuid,
        compte_id: Uuid,
        moyen: &str,
        montant: &str,
        reference: Option<String>,
    ) -> Result<VersementVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/versements"),
            Some(json!({
                "participant_id": participant_id,
                "compte_id": compte_id,
                "moyen": moyen,
                "montant": montant,
                "reference": reference,
            })),
        )
        .await
    }

    /// `POST /voyages/{id}/argent/versements/{vid}/annulation` (contre-passation motivée).
    pub async fn voyage_argent_annuler_versement(
        &self,
        id: Uuid,
        versement: Uuid,
        motif: &str,
    ) -> Result<VersementVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/versements/{versement}/annulation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /voyages/{id}/argent/aides`.
    pub async fn voyage_argent_aides(&self, id: Uuid) -> Result<Vec<AideVoyage>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/argent/aides"), None)
            .await
    }

    /// `POST /voyages/{id}/argent/aides` (201 appliquée, 202 en attente d'une seconde validation).
    #[allow(clippy::too_many_arguments)]
    pub async fn voyage_argent_accorder_aide(
        &self,
        id: Uuid,
        participant_id: Uuid,
        compte_id: Uuid,
        source: &str,
        montant: &str,
        motif: &str,
        cle: &str,
    ) -> Result<DecisionAideVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/aides"),
            Some(json!({
                "participant_id": participant_id,
                "compte_id": compte_id,
                "source": source,
                "montant": montant,
                "motif": motif,
                "cle": cle,
            })),
        )
        .await
    }

    /// `POST /voyages/{id}/argent/aides/{aid}/annulation`.
    pub async fn voyage_argent_annuler_aide(
        &self,
        id: Uuid,
        aide: Uuid,
        motif: &str,
    ) -> Result<AideVoyage, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/argent/aides/{aide}/annulation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
}
