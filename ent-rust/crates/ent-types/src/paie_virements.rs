//! Socle 49 (paie), lot RH19d : virement des nets, IBAN demandé par le salarié, taux nationaux saisis à l'écran.
//! Montants en centimes. Aucun IBAN en clair ne sort d'ici, sauf la lecture journalisée de la gestionnaire.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::paie_rh::ParametreDto;

/// Un salarié du lot, ou un bulletin écarté (`motif` : `sans_iban`, `iban_invalide`, `net_nul`, `deja_prevu`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneNetDto {
    pub salarie_nom: String,
    pub montant_centimes: i64,
    pub iban_masque: Option<String>,
    pub motif: Option<String>,
    /// Une demande de changement d'IBAN attend : c'est l'IBAN encore validé qui sert.
    pub changement_en_attente: bool,
}

/// Un calcul validé vu avant de préparer son lot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculAPayerDto {
    pub calcul_id: Uuid,
    pub annee: i32,
    pub mois: i32,
    pub employeur: String,
    pub a_payer: Vec<LigneNetDto>,
    pub ecartes: Vec<LigneNetDto>,
    pub total_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotNetsDto {
    pub id: Uuid,
    pub numero: String,
    pub calcul_id: Uuid,
    pub annee: i32,
    pub mois: i32,
    pub employeur: String,
    /// `prepare`, `valide`, `remis` ou `annule`.
    pub etat: String,
    pub date_execution: NaiveDate,
    pub total_centimes: i64,
    pub nb_paiements: i32,
    pub prepare_le: DateTime<Utc>,
    pub valide_le: Option<DateTime<Utc>>,
    pub telecharge_le: Option<DateTime<Utc>>,
    pub remis_le: Option<DateTime<Utc>>,
    pub ecriture_id: Option<Uuid>,
    pub annule_motif: Option<String>,
    /// Ce compte a préparé ce lot : un autre le valide.
    pub prepare_par_moi: bool,
}

/// L'écran des virements : les calculs validés qui restent à payer, et les lots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirementsNetsDto {
    pub calculs: Vec<CalculAPayerDto>,
    pub lots: Vec<LotNetsDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotNetsDetailDto {
    pub lot: LotNetsDto,
    pub lignes: Vec<LigneNetDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerLotNetsBody {
    pub calcul_id: Uuid,
    #[serde(default)]
    pub date_execution: Option<NaiveDate>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValiderLotNetsBody {
    pub mot_de_passe: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnulerLotNetsBody {
    pub motif: String,
    /// Obligatoire si le fichier a été téléchargé : il n'a pas été transmis à la banque.
    #[serde(default)]
    pub confirme_non_transmis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierNetsDto {
    pub nom: String,
    pub sha256: String,
    pub contenu: String,
}

/// « Mon IBAN » : une entrée par fiche de salarié du compte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonIbanDto {
    pub salarie_id: Uuid,
    pub employeur: String,
    pub iban_masque: Option<String>,
    pub en_attente_masque: Option<String>,
    /// Motif codé du dernier refus, si la dernière demande décidée a été refusée.
    pub dernier_refus: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemanderMonIbanBody {
    pub iban: String,
    pub mot_de_passe: String,
}

/// Une demande d'IBAN à décider (`paie.iban.valider`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IbanAValiderDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub salarie_nom: String,
    pub iban_masque: String,
    pub iban_actuel_masque: Option<String>,
    pub demande_le: DateTime<Utc>,
    pub par_le_salarie: bool,
}

/// Un paramètre du catalogue national, pour le formulaire de saisie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogueNationalDto {
    pub code: String,
    pub unite: String,
    pub conventionnel: bool,
    pub cle_requise: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TauxNationauxDto {
    /// Le référentiel est commun à tous les établissements : faux si ce compte ne peut que le lire.
    pub peut_modifier: bool,
    pub catalogue: Vec<CatalogueNationalDto>,
    /// Valeurs saisies à valider et valeurs validées en vigueur.
    pub valeurs: Vec<ParametreDto>,
    /// Saisies de ce compte (il ne les valide pas).
    pub mes_saisies: Vec<Uuid>,
}
