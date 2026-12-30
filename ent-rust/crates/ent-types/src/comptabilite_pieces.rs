//! Types JSON du socle 48 (comptabilité), lots CG20 et CG21 (réduit, sans OCR) : pièces entrantes et lecture par règles.
//!
//! Aucune règle ici : le serveur décide. Une pièce se désigne par son numéro (`PE-2026-00012`) ; son nom de fichier d'origine n'est
//! qu'un libellé assaini. Le fichier n'est jamais renvoyé : on ne sert qu'un lien pré-signé court vers sa **copie d'affichage
//! désarmée**. Aucun IBAN en clair : le champ `iban` de la lecture est masqué dans les réponses (`FR•• •••• •••• 0189`).

use crate::comptabilite_achats::DeposerFactureBody;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Dépôt d'une pièce (web ou photo mobile). Le type réel est déduit du contenu ; ce que déclare le client n'est jamais cru.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposerPieceBody {
    pub nom: String,
    pub contenu_base64: String,
    /// `web` (défaut) ou `mobile`.
    #[serde(default)]
    pub canal: Option<String>,
    /// `facture` (défaut), `releve` ou `autre` : une pièce qui n'est pas une facture est classée sans écriture.
    #[serde(default)]
    pub type_piece: Option<String>,
    /// Fournisseur indiqué par la personne qui dépose (facultatif : la lecture le propose d'après le SIREN ou l'IBAN).
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceEntranteDto {
    pub id: Uuid,
    pub numero: String,
    pub canal: String,
    pub type_piece: String,
    /// `quarantaine`, `a_lire`, `a_valider`, `validee`, `classee`, `rejetee`.
    pub etat: String,
    pub nom_affiche: String,
    pub mime: String,
    pub taille_octets: i64,
    pub nb_pages: i32,
    /// Empreinte SHA-256 de l'original (hexadécimal).
    pub sha256: String,
    /// Noms actifs neutralisés dans la copie d'affichage (JavaScript, lancement…).
    pub neutralises: Option<String>,
    pub quarantaine_motif: Option<String>,
    /// Le PDF portait du texte lisible (sinon la pièce se saisit à la main : pas d'OCR).
    pub texte_natif: bool,
    /// Le texte vient de la lecture d'un scan (reconnaissance de caractères) : chaque champ est à vérifier.
    #[serde(default)]
    pub texte_ocr: bool,
    pub fournisseur_id: Option<Uuid>,
    pub fournisseur_numero: Option<String>,
    pub fournisseur_nom: Option<String>,
    pub facture_id: Option<Uuid>,
    pub facture_numero: Option<String>,
    pub motif_rejet: Option<String>,
    /// Nombre de contrôles en alerte ou en fraude de la dernière lecture.
    pub alertes: i32,
    pub depose_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltrePieces {
    #[serde(default)]
    pub etat: Option<String>,
    #[serde(default)]
    pub type_piece: Option<String>,
    /// Recherche dans le texte natif (accents et casse ignorés).
    #[serde(default)]
    pub q: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageTexteDto {
    pub page: i32,
    pub texte: String,
}

/// Un champ proposé par la machine, avec sa source, sa confiance (0 à 1000) et sa zone (page et intervalle de caractères du texte).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChampLuDto {
    /// `reference`, `date_facture`, `date_echeance`, `total_ht`, `total_tva`, `total_ttc`, `taux_tva`, `siren`, `tva_intracom`,
    /// `iban` (masqué), `numero_commande`.
    pub champ: String,
    /// Dates `AAAA-MM-JJ`, montants en centimes, taux en points de base.
    pub valeur: String,
    /// `texte_natif`, `ocr_regle` (scan), `structure` ou `modele_fournisseur` (`ia` est réservé).
    pub source: String,
    pub confiance: i32,
    pub page: Option<i32>,
    pub debut: Option<i32>,
    pub fin: Option<i32>,
    pub moteur: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleLectureDto {
    pub code: String,
    /// `info`, `alerte` ou `fraude`.
    pub gravite: String,
    pub message: String,
}

/// Valeur validée par un humain : une autre ligne que la valeur machine, qui reste.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChampValideDto {
    pub champ: String,
    pub valeur: String,
    pub propose_par_machine: bool,
    pub identique_machine: bool,
    pub valide_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceDetailDto {
    pub piece: PieceEntranteDto,
    pub pages: Vec<PageTexteDto>,
    pub passe: i32,
    pub champs: Vec<ChampLuDto>,
    pub controles: Vec<ControleLectureDto>,
    pub validees: Vec<ChampValideDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienAffichageDto {
    pub url: String,
    pub expires_at: i64,
}

/// Relecture d'une pièce (nouvelle passe), par exemple après le choix du fournisseur : ses ancres s'appliquent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelirePieceBody {
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
}

/// Champ confirmé ou corrigé par la personne qui valide.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChampValideBody {
    pub champ: String,
    pub valeur: String,
}

/// Validation humaine : la facture saisie (comme au dépôt manuel) et la liste des champs confirmés. Aucun champ n'est validé sans ce
/// geste.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValiderPieceBody {
    pub facture: DeposerFactureBody,
    #[serde(default)]
    pub champs: Vec<ChampValideBody>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClasserPieceBody {
    /// `releve` ou `autre`.
    pub type_piece: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejeterPieceBody {
    pub motif: String,
}

/// Exactitude de la lecture par fournisseur et par champ (sur les validations humaines).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExactitudeFournisseurDto {
    pub fournisseur_id: Uuid,
    pub fournisseur_numero: String,
    pub fournisseur_nom: String,
    pub champ: String,
    pub validations: i64,
    /// Validations dont la valeur humaine était celle de la machine.
    pub identiques: i64,
    /// Ancres connues pour ce champ chez ce fournisseur.
    pub ancres: i64,
}

// ───────────────────────── Réception par courriel (CG20, CGA-372 et CGA-373) ─────────────────────────

/// Réglage de la réception et de la lecture des scans, par établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglageReception {
    /// Adresse choisie par l'établissement à la place de l'adresse attribuée (unique entre établissements).
    pub adresse: Option<String>,
    pub actif: bool,
    /// Les adresses des contacts des fournisseurs actifs sont acceptées sans autre geste.
    pub contacts_fournisseurs: bool,
    /// Un message en quarantaine non traité est rejeté après ce délai (1 à 180 jours).
    pub jours_quarantaine: i32,
    /// Lire automatiquement les images et les PDF sans texte.
    pub lecture_scans: bool,
    /// Vrai si le serveur dispose du lecteur de scans (ignoré à l'enregistrement).
    #[serde(default)]
    pub lecteur_disponible: bool,
    /// Le fichier d'un message rejeté est détruit après ce délai (0 à 180 jours).
    #[serde(default = "conservation_rejetes_par_defaut")]
    pub jours_conservation_rejetes: i32,
    /// Adresse propre à l'établissement, attribuée d'office (ignorée à l'enregistrement).
    #[serde(default)]
    pub adresse_attribuee: String,
    /// Vrai tant qu'aucun domaine de réception n'est relié (ignoré à l'enregistrement).
    #[serde(default)]
    pub adresse_provisoire: bool,
}

fn conservation_rejetes_par_defaut() -> i32 {
    30
}

impl Default for ReglageReception {
    fn default() -> Self {
        Self {
            adresse: None,
            actif: true,
            contacts_fournisseurs: true,
            jours_quarantaine: 30,
            lecture_scans: true,
            lecteur_disponible: false,
            jours_conservation_rejetes: conservation_rejetes_par_defaut(),
            adresse_attribuee: String::new(),
            adresse_provisoire: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpediteurDto {
    pub id: Uuid,
    /// Une adresse (`compta@fournisseur.fr`) ou un domaine (`@fournisseur.fr`).
    pub motif: String,
    pub fournisseur_id: Option<Uuid>,
    pub fournisseur_nom: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterExpediteurBody {
    pub motif: String,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourrielPieceDto {
    pub nom: String,
    pub piece_id: Option<Uuid>,
    pub piece_numero: Option<String>,
    pub refus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourrielRecuDto {
    pub id: Uuid,
    pub expediteur: String,
    pub objet: String,
    pub recu_le: DateTime<Utc>,
    /// `quarantaine`, `a_traiter`, `traite` ou `rejete`.
    pub etat: String,
    pub motif: Option<String>,
    pub nb_pieces: i32,
    pub pieces: Vec<CourrielPieceDto>,
}

/// Simulation d'un message reçu : soit un fichier `.eml` complet (`eml_base64`), soit expéditeur, objet et une pièce jointe.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulerCourrielBody {
    #[serde(default)]
    pub eml_base64: Option<String>,
    #[serde(default)]
    pub expediteur: Option<String>,
    #[serde(default)]
    pub objet: Option<String>,
    #[serde(default)]
    pub nom_piece: Option<String>,
    #[serde(default)]
    pub contenu_base64: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccepterCourrielBody {
    /// Ajouter l'expéditeur aux adresses acceptées.
    #[serde(default)]
    pub retenir_expediteur: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejeterCourrielBody {
    pub motif: String,
}
