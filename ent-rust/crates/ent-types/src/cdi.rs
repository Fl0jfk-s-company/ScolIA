//! Socle 45 (CDI), écrans web : formes des échanges `/cdi/*` (`ent-api/src/cdi.rs`).
//!
//! Le JSON est celui d'`ent-db::cdi`, `cdi_pret`, `cdi_reservation` et `cdi_serie` ; un test du serveur web
//! (`ent-db/tests/cdi_contrat.rs`) garde l'identité des deux côtés. Les codes (nature, état, statut…) sont des
//! chaînes à liste fermée dont le serveur est juge ; les listes ci-dessous ne servent qu'à proposer des choix.
//! **Le jeton d'une carte** n'est jamais affiché par `Debug` (R-CDI : rendu une seule fois, jamais journalisé).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------------------------
// Réglages et référentiels
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametresCdiDto {
    pub actif: bool,
    pub catalogue_public: bool,
    pub delai_deliement_jours: i32,
    /// `sigb` ou `passerelle`.
    pub mode: String,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglerParametresCdiDto {
    pub actif: bool,
    pub catalogue_public: bool,
    pub delai_deliement_jours: i32,
    pub mode: String,
    /// Version lue ; absente à la première écriture.
    pub version: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalisationDto {
    pub id: Uuid,
    pub libelle: String,
    pub site_id: Option<Uuid>,
    pub salle_id: Option<Uuid>,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoserLocalisationDto {
    /// Absent : création.
    pub id: Option<Uuid>,
    pub libelle: String,
    pub site_id: Option<Uuid>,
    pub salle_id: Option<Uuid>,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoriteDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerAutoriteDto {
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SujetDto {
    pub id: Uuid,
    pub libelle: String,
    pub parent_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieEditorialeDto {
    pub id: Uuid,
    pub titre: String,
}

// ---------------------------------------------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuteurSaisiDto {
    pub autorite_id: Uuid,
    pub role: String,
}

/// Saisie d'une notice (création, ou modification avec la version lue).
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NoticeSaisieDto {
    pub nature: String,
    pub titre: String,
    pub sous_titre: Option<String>,
    pub serie_id: Option<Uuid>,
    pub rang_serie: Option<i32>,
    pub editeur: Option<String>,
    pub collection: Option<String>,
    pub annee: Option<i32>,
    pub isbn: Option<String>,
    pub issn: Option<String>,
    pub langue: Option<String>,
    pub pages: Option<i32>,
    pub niveau: Option<String>,
    pub genre_code: Option<String>,
    pub resume: Option<String>,
    pub cote: Option<String>,
    pub adaptation: Option<String>,
    pub avertissement: Option<String>,
    pub lien_ressource: Option<String>,
    pub origine: Option<String>,
    pub date_parution: Option<NaiveDate>,
    #[serde(default)]
    pub auteurs: Vec<AuteurSaisiDto>,
    #[serde(default)]
    pub sujets: Vec<Uuid>,
    /// Le documentaliste a vu le doublon probable et crée quand même.
    #[serde(default)]
    pub confirmer_doublon: bool,
    pub version: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuteurNoticeDto {
    pub autorite_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeDto {
    pub id: Uuid,
    pub nature: String,
    pub titre: String,
    pub sous_titre: Option<String>,
    pub serie_id: Option<Uuid>,
    pub rang_serie: Option<i32>,
    pub editeur: Option<String>,
    pub collection: Option<String>,
    pub annee: Option<i32>,
    pub isbn13: Option<String>,
    pub issn: Option<String>,
    pub langue: String,
    pub pages: Option<i32>,
    pub niveau: String,
    pub genre_code: Option<String>,
    pub resume: Option<String>,
    pub cote: Option<String>,
    pub adaptation: String,
    pub avertissement: Option<String>,
    pub lien_ressource: Option<String>,
    pub origine: String,
    pub date_parution: Option<NaiveDate>,
    pub etat: String,
    pub version: i32,
    pub auteurs: Vec<AuteurNoticeDto>,
    pub sujets: Vec<SujetDto>,
    /// Exemplaires en inventaire (hors retirés) et exemplaires disponibles.
    pub exemplaires: i64,
    pub disponibles: i64,
}

// ---------------------------------------------------------------------------------------------------------------
// Exemplaires
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerExemplairesDto {
    pub notice_id: Uuid,
    /// 1 à 200.
    pub nombre: i32,
    pub localisation_id: Uuid,
    pub etat: Option<String>,
    pub acquisition_mode: Option<String>,
    pub acquis_le: Option<NaiveDate>,
    pub prix_centimes: Option<i64>,
    pub cote: Option<String>,
    /// Code-barres saisi (un seul exemplaire), sans préfixe `CDI`.
    pub code_barres: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExemplaireDto {
    pub id: Uuid,
    pub notice_id: Option<Uuid>,
    pub titre: Option<String>,
    pub domaine: String,
    pub code_barres: String,
    pub cote: Option<String>,
    pub localisation_id: Uuid,
    pub localisation: String,
    pub etat: String,
    pub statut: String,
    pub acquisition_mode: String,
    pub acquis_le: Option<NaiveDate>,
    pub prix_centimes: Option<i64>,
    pub retire_le: Option<DateTime<Utc>>,
    pub retrait_devenir: Option<String>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierExemplaireDto {
    pub localisation_id: Option<Uuid>,
    pub etat: Option<String>,
    pub cote: Option<String>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangerStatutDto {
    pub statut: String,
    pub motif: Option<String>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetirerExemplaireDto {
    pub devenir: String,
    /// Motif du désherbage : obligatoire, décision humaine document par document.
    pub motif: String,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitExemplaireDto {
    pub a: DateTime<Utc>,
    pub type_: String,
    pub avant: Option<String>,
    pub apres: Option<String>,
    pub acteur_user_id: Option<Uuid>,
    pub motif: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Emprunteurs, prêts, retours
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategorieDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub max_documents: i32,
    pub duree_jours: i32,
    pub prolongations: i32,
    pub reservation: bool,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglerCategorieDto {
    pub max_documents: i32,
    pub duree_jours: i32,
    pub prolongations: i32,
    pub reservation: bool,
    pub version: i32,
}

/// Une personne à qui émettre une carte : identité minimale et présence d'une carte active.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneCarteDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub a_carte: bool,
}

/// Carte émise : le jeton est à imprimer, il n'est **rendu qu'une fois**.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarteEmiseDto {
    pub carte_id: Uuid,
    pub jeton: String,
    pub categorie: String,
}

impl fmt::Debug for CarteEmiseDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CarteEmiseDto")
            .field("carte_id", &self.carte_id)
            .field("jeton", &"***")
            .field("categorie", &self.categorie)
            .finish()
    }
}

/// Identité minimale d'un emprunteur au comptoir : nom, prénom, catégorie, comptes. Rien d'autre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmprunteurDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub categorie: String,
    pub max_documents: i32,
    pub en_cours: i64,
    pub en_retard: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PretDto {
    pub id: Uuid,
    pub exemplaire_id: Uuid,
    pub code_barres: String,
    pub titre: Option<String>,
    pub ouvert_le: DateTime<Utc>,
    pub echeance: NaiveDate,
    pub prolongations: i32,
    pub en_retard: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirPretDto {
    pub jeton: String,
    /// Emprunteur retrouvé par son nom (le jeton est alors vide).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personne_id: Option<Uuid>,
    pub code_barres: String,
    /// Dérogation (retard, maximum atteint) : motif obligatoire.
    pub derogation_motif: Option<String>,
}

impl fmt::Debug for OuvrirPretDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OuvrirPretDto")
            .field("jeton", &"***")
            .field("code_barres", &self.code_barres)
            .field("derogation_motif", &self.derogation_motif)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnregistrerRetourDto {
    pub code_barres: String,
    /// État constaté au retour ; absent : inchangé.
    pub etat: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatRetourDto {
    /// `rendu` ou `anomalie` (retour d'un exemplaire qui n'était pas prêté : consigné, jamais bloquant).
    pub resultat: String,
    pub exemplaire_id: Uuid,
    pub pret_id: Option<Uuid>,
    pub en_retard: bool,
}

// ---------------------------------------------------------------------------------------------------------------
// Réservations, « mes prêts », famille
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationDto {
    pub id: Uuid,
    pub notice_id: Uuid,
    pub titre: Option<String>,
    /// `en_attente` ou `disponible`.
    pub etat: String,
    /// Rang dans la file (1 = prochain), pour une réservation en attente.
    pub rang: Option<i64>,
    /// Fin de la mise de côté, pour une réservation disponible.
    pub expire_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesPretsDto {
    pub prets: Vec<PretDto>,
    pub reservations: Vec<ReservationDto>,
}

/// Un élève parti ou sur le départ qui a encore des documents (CDI-242).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DepartPretDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub date_sortie: chrono::NaiveDate,
    pub en_cours: i64,
}

/// Vue d'une famille : des nombres et une échéance, aucun titre (R-CDI3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PretsEnfantDto {
    pub en_cours: i64,
    pub en_retard: i64,
    pub prochaine_echeance: Option<NaiveDate>,
}

// ---------------------------------------------------------------------------------------------------------------
// Séries de classe
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreterSerieDto {
    /// Jeton de la carte du professeur.
    pub jeton: String,
    /// Codes-barres des exemplaires remis (tous de la même notice).
    pub codes_barres: Vec<String>,
    pub derogation_motif: Option<String>,
}

impl fmt::Debug for PreterSerieDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreterSerieDto")
            .field("jeton", &"***")
            .field("codes_barres", &self.codes_barres.len())
            .field("derogation_motif", &self.derogation_motif)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttribuerExemplaireDto {
    pub code_barres: String,
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieClasseDto {
    pub id: Uuid,
    pub notice_id: Uuid,
    pub titre: Option<String>,
    pub professeur_nom: String,
    pub ouverte_le: DateTime<Utc>,
    pub close_le: Option<DateTime<Utc>>,
    pub total: i64,
    pub rendus: i64,
    pub a_rendre: i64,
    pub attribues: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManquantDto {
    pub exemplaire_id: Uuid,
    pub code_barres: String,
    pub eleve_id: Option<Uuid>,
    pub eleve_nom: Option<String>,
    pub eleve_prenom: Option<String>,
    /// L'élève attributaire n'est plus dans le cours du professeur (CDI-280).
    #[serde(default)]
    pub hors_cours: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieBilanDto {
    pub serie: SerieClasseDto,
    pub manquants: Vec<ManquantDto>,
}

// ---------------------------------------------------------------------------------------------------------------
// Listes fermées proposées à l'écran (code, libellé). Le serveur reste juge ; un test les compare à `domain-eleve`.
// ---------------------------------------------------------------------------------------------------------------

pub const NATURES: &[(&str, &str)] = &[
    ("livre", "Livre"),
    ("bd", "Bande dessinée"),
    ("manga", "Manga"),
    ("album", "Album"),
    ("livre_audio", "Livre audio"),
    ("gros_caracteres", "Gros caractères"),
    ("falc", "Facile à lire et à comprendre"),
    ("periodique", "Périodique"),
    ("numero", "Numéro de périodique"),
    ("article", "Article"),
    ("dvd", "DVD"),
    ("cd", "CD"),
    ("ressource_numerique", "Ressource numérique"),
    ("exposition", "Exposition"),
    ("jeu", "Jeu"),
    ("kit", "Kit"),
    ("manuel", "Manuel"),
    ("document_orientation", "Document d'orientation"),
    ("travail_eleve", "Travail d'élève"),
];

pub const ROLES_AUTEUR: &[(&str, &str)] = &[
    ("auteur", "Auteur"),
    ("illustrateur", "Illustrateur"),
    ("traducteur", "Traducteur"),
    ("scenariste", "Scénariste"),
    ("dessinateur", "Dessinateur"),
    ("preface", "Préfacier"),
    ("directeur", "Directeur de publication"),
    ("interprete", "Interprète"),
];

pub const NIVEAUX_LECTURE: &[(&str, &str)] = &[
    ("tous", "Tous niveaux"),
    ("cycle3", "Cycle 3"),
    ("cycle4", "Cycle 4"),
    ("lycee", "Lycée"),
    ("adulte", "Adulte"),
];

pub const ADAPTATIONS: &[(&str, &str)] = &[
    ("aucune", "Aucune"),
    ("gros_caracteres", "Gros caractères"),
    ("audio", "Audio"),
    ("falc", "Facile à lire et à comprendre"),
    ("daisy", "DAISY"),
];

pub const ETATS_EXEMPLAIRE: &[(&str, &str)] = &[
    ("neuf", "Neuf"),
    ("bon", "Bon état"),
    ("use", "Usé"),
    ("abime", "Abîmé"),
    ("hors_service", "Hors service"),
];

pub const STATUTS_EXEMPLAIRE: &[(&str, &str)] = &[
    ("disponible", "Disponible"),
    ("en_pret", "En prêt"),
    ("reserve", "Mis de côté"),
    ("exclu_pret", "Exclu du prêt"),
    ("en_reparation", "En réparation"),
    ("perdu", "Perdu"),
    ("retire", "Retiré"),
];

pub const MODES_ACQUISITION: &[(&str, &str)] = &[
    ("achat", "Achat"),
    ("don", "Don"),
    ("specimen", "Spécimen"),
    ("abonnement", "Abonnement"),
    ("transfert", "Transfert"),
];

pub const DEVENIRS_RETRAIT: &[(&str, &str)] = &[
    ("pilon", "Mis au pilon"),
    ("don", "Donné"),
    ("vente", "Vendu"),
    ("transfert", "Transféré"),
    ("archive", "Archivé"),
];

/// Libellé d'un code dans une liste fermée ; le code lui-même s'il est inconnu (jamais de panne d'affichage).
pub fn libelle_de<'a>(liste: &'a [(&'a str, &'a str)], code: &'a str) -> &'a str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_jeton_n_apparait_jamais_dans_debug() {
        let c = CarteEmiseDto {
            carte_id: Uuid::nil(),
            jeton: "SECRET-CARTE".into(),
            categorie: "personnel".into(),
        };
        let o = OuvrirPretDto {
            jeton: "SECRET-CARTE".into(),
            code_barres: "CDI00000012".into(),
            personne_id: None,
            derogation_motif: None,
        };
        let p = PreterSerieDto {
            jeton: "SECRET-CARTE".into(),
            codes_barres: vec!["A".into()],
            derogation_motif: None,
        };
        for d in [format!("{c:?}"), format!("{o:?}"), format!("{p:?}")] {
            assert!(!d.contains("SECRET-CARTE"), "{d}");
        }
    }

    #[test]
    fn libelle_inconnu_repris_tel_quel() {
        assert_eq!(libelle_de(NATURES, "bd"), "Bande dessinée");
        assert_eq!(libelle_de(NATURES, "inconnu"), "inconnu");
    }
}
