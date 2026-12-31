//! Types JSON du socle 48 (comptabilité), lots CG5 à CG7a : fournisseurs, demandes d'achat, commandes, réceptions, factures
//! fournisseurs et lots de paiement.
//!
//! Aucune règle ici : le serveur décide (droits, séparation des tâches, seuils, rapprochement). Montants en centimes (R-CG5), jamais
//! de flottant. **Aucun IBAN en clair** : un IBAN ne sort que masqué (`FR•• •••• •••• 0189`) ; son clair ne sert qu'au fichier de
//! virement. Un fournisseur se désigne par son numéro (`F000012`).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────────────────── CG5 : réglages, catégories, fournisseurs ─────────────────────────

/// Réglages des achats d'une entité (S-4808 à S-4816).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchatParametreDto {
    pub seuil_devis_centimes: i64,
    pub seuil_direction_centimes: i64,
    pub tolerance_ecart_centimes: i64,
    /// Points de base (200 = 2 %).
    pub tolerance_ecart_pct_bp: i32,
    pub carence_iban_jours: i32,
    pub delai_reglement_defaut_jours: i32,
    pub horizon_lot_jours: i32,
    pub seuil_lot_double_centimes: i64,
    /// La fusion de deux fiches fournisseur se propose, puis se confirme par une autre personne.
    pub fusion_deux_personnes: bool,
}

/// Corps de `PUT /comptabilite/achats/parametres` (`comptabilite.parametrer`) : seuls les champs présents changent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierAchatParametreBody {
    #[serde(default)]
    pub seuil_devis_centimes: Option<i64>,
    #[serde(default)]
    pub seuil_direction_centimes: Option<i64>,
    #[serde(default)]
    pub tolerance_ecart_centimes: Option<i64>,
    #[serde(default)]
    pub tolerance_ecart_pct_bp: Option<i32>,
    #[serde(default)]
    pub carence_iban_jours: Option<i32>,
    #[serde(default)]
    pub delai_reglement_defaut_jours: Option<i32>,
    #[serde(default)]
    pub horizon_lot_jours: Option<i32>,
    #[serde(default)]
    pub seuil_lot_double_centimes: Option<i64>,
    #[serde(default)]
    pub fusion_deux_personnes: Option<bool>,
}

/// Catégorie d'achat : un compte de charge (classe 6) ou d'immobilisation (classe 2) par défaut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategorieAchatDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub compte_numero: String,
    pub immobilisation: bool,
    pub actif: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerCategorieAchatBody {
    pub code: String,
    pub libelle: String,
    pub compte_numero: String,
}

/// Fiche d'un fournisseur (sans ses coordonnées bancaires, qui ont leur propre vue).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FournisseurDto {
    pub id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub siret: Option<String>,
    pub tva_intracom: Option<String>,
    pub adresse: Option<String>,
    pub code_postal: Option<String>,
    pub ville: Option<String>,
    pub pays: String,
    pub courriel: Option<String>,
    pub telephone: Option<String>,
    pub delai_reglement_jours: i32,
    pub fin_de_mois: bool,
    pub categorie_id: Option<Uuid>,
    pub categorie_code: Option<String>,
    /// `actif`, `bloque`, `archive` ou `fusionne`.
    pub etat: String,
    pub bloque_motif: Option<String>,
    pub fusionne_dans_id: Option<Uuid>,
    /// IBAN validé, masqué ; `None` tant qu'aucun IBAN n'est validé.
    pub iban_valide_masque: Option<String>,
    /// Fin de la carence de l'IBAN validé : avant ce jour, aucun paiement.
    pub iban_carence_fin: Option<NaiveDate>,
    /// Un IBAN attend sa décision.
    pub iban_en_attente: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerFournisseurBody {
    pub raison_sociale: String,
    #[serde(default)]
    pub siren: Option<String>,
    #[serde(default)]
    pub siret: Option<String>,
    #[serde(default)]
    pub tva_intracom: Option<String>,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub code_postal: Option<String>,
    #[serde(default)]
    pub ville: Option<String>,
    #[serde(default)]
    pub pays: Option<String>,
    #[serde(default)]
    pub courriel: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub delai_reglement_jours: Option<i32>,
    #[serde(default)]
    pub fin_de_mois: bool,
    #[serde(default)]
    pub categorie_code: Option<String>,
    /// Crée malgré un doublon probable (même SIREN ou même nom), après vérification humaine.
    #[serde(default)]
    pub ignorer_doublon: bool,
}

/// Corps de `PUT /comptabilite/fournisseurs/{id}` : seuls les champs présents changent (une chaîne vide efface).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierFournisseurBody {
    #[serde(default)]
    pub raison_sociale: Option<String>,
    #[serde(default)]
    pub siren: Option<String>,
    #[serde(default)]
    pub siret: Option<String>,
    #[serde(default)]
    pub tva_intracom: Option<String>,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub code_postal: Option<String>,
    #[serde(default)]
    pub ville: Option<String>,
    #[serde(default)]
    pub courriel: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub delai_reglement_jours: Option<i32>,
    #[serde(default)]
    pub fin_de_mois: Option<bool>,
    #[serde(default)]
    pub categorie_code: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotifBody {
    pub motif: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreFournisseurs {
    #[serde(default)]
    pub etat: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactFournisseurDto {
    pub id: Uuid,
    pub nom: String,
    pub fonction: Option<String>,
    pub courriel: Option<String>,
    pub telephone: Option<String>,
    pub principal: bool,
    pub actif: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterContactBody {
    pub nom: String,
    #[serde(default)]
    pub fonction: Option<String>,
    #[serde(default)]
    pub courriel: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub principal: bool,
}

/// Une ligne de coordonnées bancaires, IBAN masqué.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanqueFournisseurDto {
    pub id: Uuid,
    pub iban_masque: String,
    /// `en_attente`, `valide`, `refuse` ou `remplace`.
    pub etat: String,
    pub rib_reference: Option<String>,
    pub propose_par_user_id: Uuid,
    pub propose_le: DateTime<Utc>,
    pub contre_appel_le: Option<DateTime<Utc>>,
    pub contre_appel_par_user_id: Option<Uuid>,
    pub contre_appel_note: Option<String>,
    pub decide_par_user_id: Option<Uuid>,
    pub decide_le: Option<DateTime<Utc>>,
    pub motif_decision: Option<String>,
    pub carence_fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposerIbanBody {
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    pub titulaire: String,
    /// Référence du RIB signé joint (pièce du coffre).
    #[serde(default)]
    pub rib_reference: Option<String>,
}

/// Réponse à une proposition d'IBAN : la ligne, et les alertes à lire (IBAN déjà connu chez un autre fournisseur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionIbanDto {
    pub banque: BanqueFournisseurDto,
    pub alertes: Vec<String>,
}

/// Corps de `POST .../iban/{id}/contre-appel` : le numéro appelé doit être celui d'un contact enregistré AVANT la proposition.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContreAppelBody {
    pub numero: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VigilanceDto {
    pub id: Uuid,
    pub fournisseur_id: Uuid,
    pub fournisseur_numero: String,
    /// `urssaf`, `fiscale`, `kbis`, `assurance` ou `autre`.
    pub type_attestation: String,
    pub emise_le: NaiveDate,
    pub echeance: NaiveDate,
    pub reference: Option<String>,
    pub expiree: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirVigilanceBody {
    pub type_attestation: String,
    pub emise_le: NaiveDate,
    pub echeance: NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
}

/// Fournisseur probablement en double d'un autre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoublonFournisseurDto {
    pub fournisseur_id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    /// `siren`, `nom` ou `iban`.
    pub critere: String,
}

/// Fiche complète : fiche, contacts, coordonnées bancaires (masquées), vigilance, doublons probables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FournisseurDetailDto {
    pub fournisseur: FournisseurDto,
    pub contacts: Vec<ContactFournisseurDto>,
    pub banques: Vec<BanqueFournisseurDto>,
    pub vigilances: Vec<VigilanceDto>,
    pub doublons: Vec<DoublonFournisseurDto>,
}

// ───────────────────────── CG3 : catalogue et demandes d'achat ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleCatalogueDto {
    pub id: Uuid,
    pub code: String,
    pub designation: String,
    pub unite: String,
    pub prix_unitaire_ht_centimes: i64,
    pub tva_bp: i32,
    pub categorie_code: Option<String>,
    pub fournisseur_id: Option<Uuid>,
    pub fournisseur_numero: Option<String>,
    pub actif: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerArticleBody {
    pub code: String,
    pub designation: String,
    #[serde(default)]
    pub unite: Option<String>,
    pub prix_unitaire_ht_centimes: i64,
    #[serde(default)]
    pub tva_bp: Option<i32>,
    #[serde(default)]
    pub categorie_code: Option<String>,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
}

/// Corps de `PUT /comptabilite/achats/catalogue/{id}` : seuls les champs présents changent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierArticleBody {
    #[serde(default)]
    pub designation: Option<String>,
    #[serde(default)]
    pub prix_unitaire_ht_centimes: Option<i64>,
    #[serde(default)]
    pub tva_bp: Option<i32>,
    #[serde(default)]
    pub actif: Option<bool>,
}

/// Ligne saisie d'une demande : un article du catalogue pré-remplit ce qui manque.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneDemandeBody {
    #[serde(default)]
    pub designation: Option<String>,
    pub quantite: i32,
    #[serde(default)]
    pub unite: Option<String>,
    #[serde(default)]
    pub pu_ht_centimes: Option<i64>,
    #[serde(default)]
    pub tva_bp: Option<i32>,
    /// Compte d'imputation (charge 6 ou immobilisation 2) ; à défaut, celui de la catégorie.
    #[serde(default)]
    pub compte_numero: Option<String>,
    #[serde(default)]
    pub categorie_code: Option<String>,
    #[serde(default)]
    pub article_code: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerDemandeBody {
    pub objet: String,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
    #[serde(default)]
    pub fournisseur_suggere: Option<String>,
    #[serde(default)]
    pub date_souhaitee: Option<NaiveDate>,
    #[serde(default)]
    pub lieu_livraison: Option<String>,
    #[serde(default)]
    pub justification: Option<String>,
    #[serde(default)]
    pub lignes: Vec<LigneDemandeBody>,
}

/// Corps de `PUT /comptabilite/achats/demandes/{id}` (brouillon ou « à compléter ») : les champs présents changent ; `lignes`
/// présent remplace toutes les lignes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierDemandeBody {
    #[serde(default)]
    pub objet: Option<String>,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
    #[serde(default)]
    pub fournisseur_suggere: Option<String>,
    #[serde(default)]
    pub date_souhaitee: Option<NaiveDate>,
    #[serde(default)]
    pub lieu_livraison: Option<String>,
    #[serde(default)]
    pub justification: Option<String>,
    #[serde(default)]
    pub lignes: Option<Vec<LigneDemandeBody>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterDevisBody {
    pub libelle: String,
    pub montant_ttc_centimes: i64,
    #[serde(default)]
    pub piece_reference: Option<String>,
    #[serde(default)]
    pub retenu: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoumettreDemandeBody {
    /// Motif pour passer outre la règle des deux devis au-delà du seuil.
    #[serde(default)]
    pub derogation_devis_motif: Option<String>,
}

/// Décision sur une demande : le motif est obligatoire pour refuser, renvoyer, annuler, et pour valider un dépassement.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionDemandeBody {
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreDemandes {
    /// `mes` (défaut : les siennes), `a_valider` (à ma validation) ou `toutes` (droit de valider ou de commander).
    #[serde(default)]
    pub portee: Option<String>,
    #[serde(default)]
    pub etat: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeDto {
    pub id: Uuid,
    pub numero: String,
    pub objet: String,
    pub demandeur_user_id: Uuid,
    /// `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `commandee`, `close` ou `annulee`.
    pub etat: String,
    pub fournisseur_id: Option<Uuid>,
    pub fournisseur_numero: Option<String>,
    pub fournisseur_suggere: Option<String>,
    pub date_souhaitee: Option<NaiveDate>,
    pub lieu_livraison: Option<String>,
    pub justification: Option<String>,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub total_ttc_centimes: i64,
    /// `responsable` ou `direction` : qui doit au moins valider (fixé à la soumission).
    pub niveau_requis: Option<String>,
    /// Prochaine étape attendue : `responsable` ou `direction`.
    pub etape_attendue: Option<String>,
    pub depassement: bool,
    pub derogation_devis_motif: Option<String>,
    pub soumise_le: Option<DateTime<Utc>>,
    pub valide_1_par_user_id: Option<Uuid>,
    pub valide_1_le: Option<DateTime<Utc>>,
    pub valide_2_par_user_id: Option<Uuid>,
    pub valide_2_le: Option<DateTime<Utc>>,
    pub motif_decision: Option<String>,
    pub annulee_motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    pub nb_devis: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneDemandeDto {
    pub id: Uuid,
    pub ordre: i16,
    pub designation: String,
    pub quantite: i32,
    pub unite: String,
    pub pu_ht_centimes: i64,
    pub tva_bp: i32,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub compte_numero: String,
    pub categorie_code: Option<String>,
    pub article_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevisDto {
    pub id: Uuid,
    pub libelle: String,
    pub montant_ttc_centimes: i64,
    pub piece_reference: Option<String>,
    pub retenu: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationDemandeDto {
    /// `soumission`, `responsable`, `direction`, `annulation` ou `commande`.
    pub etape: String,
    /// `soumise`, `valide`, `refuse`, `a_completer`, `annulee` ou `commandee`.
    pub decision: String,
    pub par_user_id: Uuid,
    pub le: DateTime<Utc>,
    pub motif: Option<String>,
}

/// Disponible d'un compte pour une demande : voté − réalisé (écritures validées) − réservé (autres demandes soumises ou validées,
/// commandes engagées) − montant de cette demande. Négatif : dépassement, qui se décide (R-CG17) sans s'interdire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisponibleCompteDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    /// Faux pour un compte hors budget (immobilisation) : aucun contrôle de disponible.
    pub budgete: bool,
    pub vote_centimes: i64,
    pub realise_centimes: i64,
    pub reserve_centimes: i64,
    pub demande_centimes: i64,
    pub disponible_apres_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDemandeDto {
    pub disponibles: Vec<DisponibleCompteDto>,
    pub depassement: bool,
    /// Numéro d'une demande récente qui lui ressemble (même objet, même montant, 30 jours).
    pub doublon_probable: Option<String>,
    pub devis_requis: bool,
    pub devis_fournis: i64,
    pub seuil_devis_centimes: i64,
    pub seuil_direction_centimes: i64,
    /// `responsable` ou `direction` : niveau de validation qu'imposeraient ces contrôles.
    pub niveau_requis: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeDetailDto {
    pub demande: DemandeDto,
    pub lignes: Vec<LigneDemandeDto>,
    pub devis: Vec<DevisDto>,
    pub validations: Vec<ValidationDemandeDto>,
    pub controles: ControleDemandeDto,
}

// ───────────────────────── CG4 : commandes, engagements, contrats, réceptions ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandeDto {
    pub id: Uuid,
    pub numero: String,
    pub fournisseur_id: Uuid,
    pub fournisseur_numero: String,
    pub fournisseur_nom: String,
    pub objet: String,
    /// `emise`, `partielle`, `recue`, `close` ou `annulee`.
    pub etat: String,
    pub motif_sans_demande: Option<String>,
    pub contrat_id: Option<Uuid>,
    pub date_livraison_prevue: Option<NaiveDate>,
    pub lieu_livraison: Option<String>,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub total_ttc_centimes: i64,
    /// R-CG17 : la commande a dépassé le disponible budgétaire (décision tracée, pas interdiction).
    pub depassement: bool,
    pub envoyee_le: Option<DateTime<Utc>>,
    pub annulee_motif: Option<String>,
    pub close_motif: Option<String>,
    pub passee_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneCommandeDto {
    pub id: Uuid,
    pub ordre: i32,
    pub designation: String,
    pub quantite: i32,
    pub unite: String,
    pub prix_unitaire_ht_centimes: i64,
    pub tva_bp: i32,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub compte_numero: String,
    pub quantite_conforme: i32,
    pub quantite_ecart: i32,
    /// Quantité restant à recevoir (zéro si tout est reçu ou si la ligne est en surlivraison).
    pub reste_a_recevoir: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngagementDto {
    pub compte_numero: String,
    pub montant_initial_centimes: i64,
    pub montant_courant_centimes: i64,
    pub libere_le: Option<DateTime<Utc>>,
    /// `facture`, `annulation` ou `solde`.
    pub libere_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandeDetailDto {
    pub commande: CommandeDto,
    pub lignes: Vec<LigneCommandeDto>,
    /// Numéros des demandes réunies dans la commande (vide pour une commande d'urgence).
    pub demandes: Vec<String>,
    pub engagements: Vec<EngagementDto>,
    pub receptions: Vec<ReceptionDto>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerCommandeBody {
    /// Demandes validées d'un même fournisseur (vide : commande d'urgence avec `motif_sans_demande`).
    #[serde(default)]
    pub demande_ids: Vec<Uuid>,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
    #[serde(default)]
    pub objet: Option<String>,
    #[serde(default)]
    pub motif_sans_demande: Option<String>,
    /// Lignes de la commande d'urgence (interdites quand des demandes sont données).
    #[serde(default)]
    pub lignes: Vec<LigneDemandeBody>,
    #[serde(default)]
    pub date_livraison_prevue: Option<NaiveDate>,
    #[serde(default)]
    pub lieu_livraison: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreCommandes {
    #[serde(default)]
    pub etat: Option<String>,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjusterEngagementBody {
    pub compte_numero: String,
    pub montant_centimes: i64,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjustementEngagementDto {
    pub engagement: EngagementDto,
    /// Vrai quand l'écart dépasse la tolérance des réglages d'achats (alerte à la direction).
    pub alerte: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContratDto {
    pub id: Uuid,
    pub numero: String,
    pub fournisseur_id: Uuid,
    pub fournisseur_numero: String,
    pub objet: String,
    pub compte_numero: String,
    pub tva_bp: i32,
    /// `mensuelle`, `trimestrielle`, `semestrielle` ou `annuelle`.
    pub periodicite: String,
    pub montant_echeance_ht_centimes: i64,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    pub reconduction_tacite: bool,
    pub preavis_jours: i32,
    /// Dernier jour pour résilier avant la reconduction (fin − préavis).
    pub date_limite_resiliation: NaiveDate,
    /// `actif` ou `resilie`.
    pub etat: String,
    pub resilie_le: Option<DateTime<Utc>>,
    pub resilie_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheanceContratDto {
    pub id: Uuid,
    pub rang: i32,
    pub date_echeance: NaiveDate,
    pub montant_ht_centimes: i64,
    /// `prevue`, `commandee` ou `annulee`.
    pub etat: String,
    pub commande_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContratDetailDto {
    pub contrat: ContratDto,
    pub echeances: Vec<EcheanceContratDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerContratBody {
    pub fournisseur_id: Uuid,
    pub objet: String,
    pub compte_numero: String,
    #[serde(default)]
    pub tva_bp: Option<i32>,
    pub periodicite: String,
    pub montant_echeance_ht_centimes: i64,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    #[serde(default)]
    pub reconduction_tacite: bool,
    #[serde(default)]
    pub preavis_jours: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceptionLigneDto {
    pub commande_ligne_id: Uuid,
    pub designation: String,
    pub quantite_conforme: i32,
    pub quantite_ecart: i32,
    /// `manquant`, `abime` ou `non_conforme`.
    pub ecart_nature: Option<String>,
    pub commentaire: Option<String>,
    /// `surlivraison` quand la quantité reçue dépasse la quantité commandée.
    pub alerte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceptionDto {
    pub id: Uuid,
    pub numero: String,
    pub commande_id: Uuid,
    /// `livraison` ou `service_fait`.
    pub nature: String,
    pub date_reception: NaiveDate,
    pub bon_livraison_reference: Option<String>,
    pub commentaire: Option<String>,
    pub recu_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub lignes: Vec<ReceptionLigneDto>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceptionLigneBody {
    pub commande_ligne_id: Uuid,
    pub quantite_conforme: i32,
    #[serde(default)]
    pub quantite_ecart: i32,
    #[serde(default)]
    pub ecart_nature: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnregistrerReceptionBody {
    /// `livraison` (défaut) ou `service_fait` (sans ligne : tout le reste à recevoir est constaté fait).
    #[serde(default)]
    pub nature: Option<String>,
    pub date_reception: NaiveDate,
    #[serde(default)]
    pub bon_livraison_reference: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
    #[serde(default)]
    pub lignes: Vec<ReceptionLigneBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceptionResultatDto {
    pub reception: ReceptionDto,
    pub commande_etat: String,
    /// Alertes levées (surlivraison, écarts).
    pub alertes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReliquatDto {
    pub commande_id: Uuid,
    pub commande_numero: String,
    pub fournisseur_numero: String,
    pub designation: String,
    pub reste_a_recevoir: i32,
    pub date_livraison_prevue: Option<NaiveDate>,
    pub en_retard: bool,
    /// Une relance au fournisseur est proposée (livraison prévue dépassée).
    pub relance_proposee: bool,
}

// ───────────────────────── CG6 : factures fournisseurs ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureFournisseurDto {
    pub id: Uuid,
    pub numero: String,
    /// `facture` ou `avoir`.
    pub nature: String,
    pub facture_origine_id: Option<Uuid>,
    pub fournisseur_id: Uuid,
    pub fournisseur_numero: String,
    pub fournisseur_nom: String,
    pub commande_id: Option<Uuid>,
    pub contrat_id: Option<Uuid>,
    pub reference_fournisseur: String,
    pub date_facture: NaiveDate,
    pub date_echeance: NaiveDate,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub total_ttc_centimes: i64,
    /// Masque de l'IBAN imprimé sur le document (jamais utilisé pour payer, R-CG26).
    pub iban_imprime_masque: Option<String>,
    pub piece_reference: Option<String>,
    /// `a_rapprocher`, `rapprochee`, `bloquee`, `litige`, `bon_a_payer_1`, `bon_a_payer`, `payee` ou `annulee`.
    pub etat: String,
    /// `doublon` ou `iban_different` quand la facture est bloquée.
    pub blocage_motif: Option<String>,
    pub blocage_detail: Option<String>,
    /// `comptable` ou `direction` (au-delà du seuil de direction).
    pub niveau_bap: String,
    pub depose_par_user_id: Uuid,
    pub depose_le: DateTime<Utc>,
    pub bap_1_par_user_id: Option<Uuid>,
    pub bap_1_le: Option<DateTime<Utc>>,
    pub bap_2_par_user_id: Option<Uuid>,
    pub bap_2_le: Option<DateTime<Utc>>,
    pub ecriture_id: Option<Uuid>,
    pub annulee_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneFactureDto {
    pub id: Uuid,
    pub ordre: i32,
    pub designation: String,
    pub quantite: i32,
    pub prix_unitaire_ht_centimes: i64,
    pub tva_bp: i32,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub compte_numero: String,
    pub commande_ligne_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapprochementDto {
    /// `conforme`, `ecart` ou `sans_commande`.
    pub resultat: String,
    pub ecart_prix_centimes: i64,
    pub lignes_hors_commande: i32,
    /// Lignes facturées au-delà de ce qui a été réceptionné.
    pub lignes_non_recues: i32,
    pub tolerance_centimes: i64,
    pub dans_tolerance: bool,
    pub accepte_par_user_id: Option<Uuid>,
    pub accepte_le: Option<DateTime<Utc>>,
    pub accepte_motif: Option<String>,
    pub calcule_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchangeLitigeDto {
    pub auteur_user_id: Uuid,
    pub le: DateTime<Utc>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LitigeDto {
    pub id: Uuid,
    pub motif: String,
    pub avoir_attendu_centimes: Option<i64>,
    pub ouvert_par_user_id: Uuid,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    /// `avoir`, `accord` ou `maintenue`.
    pub resolution: Option<String>,
    pub echanges: Vec<EchangeLitigeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionFactureDto {
    pub etape: String,
    pub par_user_id: Uuid,
    pub le: DateTime<Utc>,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureDetailDto {
    pub facture: FactureFournisseurDto,
    pub lignes: Vec<LigneFactureDto>,
    pub rapprochement: Option<RapprochementDto>,
    pub litiges: Vec<LitigeDto>,
    pub decisions: Vec<DecisionFactureDto>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneFactureBody {
    pub designation: String,
    pub quantite: i32,
    pub prix_unitaire_ht_centimes: i64,
    #[serde(default)]
    pub tva_bp: Option<i32>,
    /// Obligatoire hors commande ; sinon le compte de la ligne de commande.
    #[serde(default)]
    pub compte_numero: Option<String>,
    #[serde(default)]
    pub commande_ligne_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposerFactureBody {
    pub fournisseur_id: Uuid,
    /// `facture` (défaut) ou `avoir`.
    #[serde(default)]
    pub nature: Option<String>,
    /// Facture d'origine d'un avoir.
    #[serde(default)]
    pub facture_origine_id: Option<Uuid>,
    #[serde(default)]
    pub commande_id: Option<Uuid>,
    #[serde(default)]
    pub contrat_id: Option<Uuid>,
    pub reference_fournisseur: String,
    pub date_facture: NaiveDate,
    /// Défaut : conditions de règlement du fournisseur.
    #[serde(default)]
    pub date_echeance: Option<NaiveDate>,
    /// IBAN imprimé sur la facture : comparé à l'IBAN validé, jamais utilisé pour payer.
    #[serde(default)]
    pub iban_imprime: Option<String>,
    #[serde(default)]
    pub piece_reference: Option<String>,
    pub lignes: Vec<LigneFactureBody>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreFactures {
    #[serde(default)]
    pub etat: Option<String>,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuvrirLitigeBody {
    pub motif: String,
    #[serde(default)]
    pub avoir_attendu_centimes: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EchangeLitigeBody {
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClorreLitigeBody {
    /// `avoir` (l'avoir attendu est arrivé), `accord` ou `maintenue` (facture maintenue telle quelle).
    pub resolution: String,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FusionnerFournisseursBody {
    /// Fournisseur qui absorbe la fiche.
    pub cible_id: Uuid,
    pub motif: String,
}

/// Proposition de fusion de deux fiches fournisseur : une autre personne la confirme ou la refuse en voyant les deux IBAN.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionFusionDto {
    pub id: Uuid,
    /// Fiche qui disparaît.
    pub source_id: Uuid,
    pub source_numero: String,
    pub source_raison_sociale: String,
    /// IBAN validé (masque) vu à la proposition ; `None` : aucun.
    pub source_iban_masque: Option<String>,
    /// Fiche qui absorbe l'autre.
    pub cible_id: Uuid,
    pub cible_numero: String,
    pub cible_raison_sociale: String,
    pub cible_iban_masque: Option<String>,
    /// Factures non réglées qui seraient payées sur l'IBAN de la fiche qui absorbe.
    pub factures_a_regler: i64,
    pub motif: String,
    /// `proposee`, `confirmee`, `refusee` ou `annulee`.
    pub etat: String,
    pub propose_par_user_id: Uuid,
    pub propose_le: DateTime<Utc>,
    /// Proposée par la personne qui lit : elle ne peut pas la confirmer.
    pub proposee_par_moi: bool,
    pub decide_par_user_id: Option<Uuid>,
    pub decide_le: Option<DateTime<Utc>>,
    pub motif_decision: Option<String>,
    /// Ce que la fusion a rattaché ; présent quand elle vient d'être faite.
    pub bilan: Option<FusionFournisseursDto>,
}

/// Lignes rattachées à la fiche qui absorbe l'autre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusionFournisseursDto {
    pub demandes: i64,
    pub commandes: i64,
    pub contrats: i64,
    pub factures: i64,
    pub articles: i64,
}

// ───────────────────────── CG7a : lots de paiement ─────────────────────────

/// Compte bancaire de l'établissement qui émet les virements (IBAN scellé, seul le masque sort).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmetteurVirementDto {
    pub id: Uuid,
    pub libelle: String,
    pub iban_masque: String,
    pub actif: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirEmetteurBody {
    pub libelle: String,
    pub iban: String,
    pub bic: Option<String>,
    pub titulaire: String,
}

/// Facture à payer proposée pour un lot (échéance dans l'horizon), avec la raison d'une éventuelle exclusion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacturePayableDto {
    pub facture_id: Uuid,
    pub numero: String,
    pub fournisseur_id: Uuid,
    pub fournisseur_nom: String,
    pub date_echeance: NaiveDate,
    pub montant_centimes: i64,
    pub payable: bool,
    /// `aucun_iban_valide` (absent, en carence ou fournisseur inactif) ou `deja_en_lot`.
    pub exclusion: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotPaiementDto {
    pub id: Uuid,
    pub numero: String,
    /// `brouillon`, `a_valider`, `valide`, `genere`, `remis` ou `annule`.
    pub etat: String,
    pub date_execution: NaiveDate,
    pub total_centimes: i64,
    pub nb_paiements: i32,
    pub double_validation: bool,
    pub emetteur_libelle: String,
    pub emetteur_iban_masque: String,
    pub prepare_par_user_id: Uuid,
    pub prepare_le: DateTime<Utc>,
    pub soumis_le: Option<DateTime<Utc>>,
    pub valide_1_par_user_id: Option<Uuid>,
    pub valide_1_le: Option<DateTime<Utc>>,
    pub valide_2_par_user_id: Option<Uuid>,
    pub valide_2_le: Option<DateTime<Utc>>,
    pub genere_le: Option<DateTime<Utc>>,
    pub fichier_sha256: Option<String>,
    pub message_id: Option<String>,
    pub remis_le: Option<DateTime<Utc>>,
    pub reference_remise: Option<String>,
    pub annule_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneLotDto {
    pub rang: i32,
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub fournisseur_id: Uuid,
    pub fournisseur_nom: String,
    pub montant_centimes: i64,
    pub iban_masque: String,
    pub end_to_end_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotDetailDto {
    pub lot: LotPaiementDto,
    pub lignes: Vec<LigneLotDto>,
    /// Écritures de paiement passées à la remise.
    pub nb_paiements_comptabilises: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreLots {
    pub etat: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerLotBody {
    /// Jour d'exécution demandé (jour ouvré ; défaut : le prochain jour ouvré).
    pub date_execution: Option<NaiveDate>,
    /// Factures retenues (défaut : toutes les factures payables dans l'horizon).
    pub facture_ids: Option<Vec<Uuid>>,
    /// Horizon en jours (défaut : paramètre de l'établissement).
    pub horizon_jours: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValiderLotBody {
    /// Mot de passe actuel : le validateur se réauthentifie (R-CG23).
    pub mot_de_passe: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemettreLotBody {
    pub reference: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnulerLotBody {
    pub motif: Option<String>,
}

/// Fichier de virement SEPA (pain.001.001.03) : toujours le même octet pour un lot donné.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierVirementDto {
    pub nom: String,
    pub sha256: String,
    pub contenu: String,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(module: &str, nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/{module}/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {module}/{nom}");
    }

    fn demande(etat: &str) -> DemandeDto {
        DemandeDto {
            id: Uuid::from_u128(1),
            numero: "DA-2027-0012".into(),
            objet: "Ramettes de papier A4".into(),
            demandeur_user_id: Uuid::from_u128(2),
            etat: etat.into(),
            fournisseur_id: None,
            fournisseur_numero: None,
            fournisseur_suggere: Some("Bureau Vallée".into()),
            date_souhaitee: NaiveDate::from_ymd_opt(2027, 3, 20),
            lieu_livraison: Some("Secrétariat".into()),
            justification: Some("Stock épuisé".into()),
            total_ht_centimes: 10000,
            total_tva_centimes: 2000,
            total_ttc_centimes: 12000,
            niveau_requis: Some("responsable".into()),
            etape_attendue: Some("responsable".into()),
            depassement: false,
            derogation_devis_motif: None,
            soumise_le: Some(Utc.with_ymd_and_hms(2027, 3, 8, 9, 0, 0).unwrap()),
            valide_1_par_user_id: None,
            valide_1_le: None,
            valide_2_par_user_id: None,
            valide_2_le: None,
            motif_decision: None,
            annulee_motif: None,
            cree_le: Utc.with_ymd_and_hms(2027, 3, 8, 8, 45, 0).unwrap(),
            nb_devis: 0,
        }
    }

    fn detail(etat: &str) -> DemandeDetailDto {
        DemandeDetailDto {
            demande: demande(etat),
            lignes: vec![LigneDemandeDto {
                id: Uuid::from_u128(10),
                ordre: 1,
                designation: "Ramette A4 80 g".into(),
                quantite: 20,
                unite: "ramette".into(),
                pu_ht_centimes: 500,
                tva_bp: 2000,
                total_ht_centimes: 10000,
                total_tva_centimes: 2000,
                compte_numero: "606400".into(),
                categorie_code: Some("fournitures".into()),
                article_code: None,
            }],
            devis: vec![],
            validations: vec![ValidationDemandeDto {
                etape: "soumission".into(),
                decision: "soumise".into(),
                par_user_id: Uuid::from_u128(2),
                le: Utc.with_ymd_and_hms(2027, 3, 8, 9, 0, 0).unwrap(),
                motif: None,
            }],
            controles: ControleDemandeDto {
                disponibles: vec![DisponibleCompteDto {
                    compte_numero: "606400".into(),
                    compte_libelle: "Fournitures administratives".into(),
                    budgete: true,
                    vote_centimes: 200000,
                    realise_centimes: 50000,
                    reserve_centimes: 20000,
                    demande_centimes: 10000,
                    disponible_apres_centimes: 120000,
                }],
                depassement: false,
                doublon_probable: None,
                devis_requis: false,
                devis_fournis: 0,
                seuil_devis_centimes: 150000,
                seuil_direction_centimes: 500000,
                niveau_requis: "responsable".into(),
            },
        }
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        verifier(
            "demandes_achat",
            "mes_demandes",
            "GET /comptabilite/achats/demandes",
            200,
            serde_json::to_value(vec![demande("soumise"), demande("brouillon")]).unwrap(),
        );
        verifier(
            "demandes_achat",
            "detail",
            "GET /comptabilite/achats/demandes/{id}",
            200,
            serde_json::to_value(detail("soumise")).unwrap(),
        );
        verifier(
            "demandes_achat",
            "categories",
            "GET /comptabilite/achats/categories",
            200,
            serde_json::to_value(vec![CategorieAchatDto {
                id: Uuid::from_u128(20),
                code: "FOURNITURES".into(),
                libelle: "Fournitures administratives".into(),
                compte_numero: "606400".into(),
                immobilisation: false,
                actif: true,
            }])
            .unwrap(),
        );
        verifier(
            "demandes_achat",
            "creer",
            "POST /comptabilite/achats/demandes",
            201,
            serde_json::to_value(detail("brouillon")).unwrap(),
        );
        verifier(
            "demandes_achat",
            "valider",
            "POST /comptabilite/achats/demandes/{id}/valider",
            200,
            serde_json::to_value(detail("validee")).unwrap(),
        );
    }
}

/// Choix d'un fournisseur (lecture limitée pour qui passe des commandes ou des contrats) : ni coordonnées, ni banque, ni montants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FournisseurChoixDto {
    pub id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
}

// --- CG4 : colis, factures attendues et marché de denrées -----------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecevoirColisBody {
    pub description: String,
    #[serde(default)]
    pub transporteur: Option<String>,
    /// Commande reconnue à l'accueil ; absente : colis à identifier.
    #[serde(default)]
    pub commande_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraiterColisBody {
    /// Rattache le colis à cette commande ; absente : le colis est retourné à l'expéditeur.
    #[serde(default)]
    pub commande_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColisDto {
    pub id: Uuid,
    pub description: String,
    pub transporteur: Option<String>,
    pub commande_id: Option<Uuid>,
    pub commande_numero: Option<String>,
    /// `a_identifier` ou `a_controler`.
    pub etat: String,
    pub recu_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureAttendueDto {
    pub contrat_numero: String,
    pub objet: String,
    pub fournisseur: String,
    pub date_echeance: NaiveDate,
    pub montant_ht_centimes: i64,
}

/// Livré et pas encore facturé, par fournisseur : le contrôle d'une facture récapitulative.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AFacturerDto {
    pub fournisseur_id: Uuid,
    pub fournisseur: String,
    pub nb_commandes: i64,
    pub montant_ttc_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviReceptionsDto {
    pub colis: Vec<ColisDto>,
    pub factures_attendues: Vec<FactureAttendueDto>,
    pub a_facturer: Vec<AFacturerDto>,
    pub facture_attendue_jours: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerReceptionsBody {
    pub facture_attendue_jours: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerDenreeBody {
    pub fournisseur_id: Uuid,
    pub libelle: String,
    pub unite: String,
    pub compte_numero: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrixDenreeBody {
    pub du: NaiveDate,
    pub pu_ht_centimes: i64,
    pub tva_bp: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DenreeDto {
    pub id: Uuid,
    pub fournisseur_id: Uuid,
    pub fournisseur: String,
    pub libelle: String,
    pub unite: String,
    pub compte_numero: String,
    /// Prix en vigueur aujourd'hui ; absent : aucun prix applicable.
    pub pu_ht_centimes: Option<i64>,
    pub tva_bp: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneCommandeDenreeBody {
    pub produit_id: Uuid,
    pub quantite: i32,
}

/// La commande du jour : prix de la mercuriale à la date de livraison.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommanderDenreesBody {
    pub fournisseur_id: Uuid,
    pub date_livraison: NaiveDate,
    pub lignes: Vec<LigneCommandeDenreeBody>,
}
