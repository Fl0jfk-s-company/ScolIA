//! Évaluations, lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH, conflits d'accompagnement »
//! (socle 21, complément de V4 : EVA-259 à 261, EVA-266 à 268, CE-81, CE-84, CE-85) : types JSON des routes `/eva/v4b/*`.
//! Compile pour `wasm32` (aucune dépendance serveur).
//!
//! Principes (modèle de menace du lot, repris de V4) :
//! * **personnel seulement** : aucun de ces types n'est servi à une famille ni à un élève (403 sur toutes les routes) ;
//!   un sujet adapté n'est **jamais** visible des autres élèves ;
//! * **aucune donnée de santé** : un aménagement est un *code* du catalogue fermé avec son libellé fonctionnel, jamais
//!   le plan (PAP, PPS) ni un diagnostic ; ces lectures exigent le module santé de l'établissement ;
//! * **aucune note** : une séance de rattrapage et le constat du surveillant ne portent ni note ni statut de résultat ;
//!   la note reste écrite par le professeur, par l'écriture commune de V4.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Genres de sujet déposés par le professeur.
/// * `commun` : le sujet de l'évaluation (partageable avec l'AESH, EVA-267) ;
/// * `adapte` : sujet adapté joint pour des élèves désignés (EVA-266, CE-85) ;
/// * `rattrapage` : sujet de rattrapage, visible du surveillant de la séance **le jour même seulement** (EVA-260).
pub const GENRES_SUJET: [&str; 3] = ["commun", "adapte", "rattrapage"];

/// Constats du surveillant sur une inscription à une séance de rattrapage (EVA-261).
pub const CONSTATS_RATTRAPAGE: [&str; 2] = ["compose", "absent"];

/// Codes d'aménagement du catalogue fermé qui appellent un **sujet adapté** (CE-85).
pub const AMENAGEMENTS_SUJET_ADAPTE: [&str; 3] = [
    "agrandissement_sujets",
    "police_adaptee",
    "mise_en_page_aeree",
];

/// Durée maximale d'une fenêtre de lecture des conflits d'accompagnement (jours).
pub const MAX_JOURS_CONFLITS: i64 = 31;

// ───────────────────────────── Séances de rattrapage (EVA-259 à 261) ─────────────────────────────

/// Organiser une séance collective de rattrapage (toutes matières) : vie scolaire (`absences.justifier`) ou direction
/// (`notes.corriger`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerSeanceRattrapageBody {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub lieu: Option<String>,
    /// Membre du personnel qui surveille (il constate les présences et lit le sujet le jour même).
    pub surveillant_user_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerSeanceBody {
    pub version_attendue: i32,
    pub motif: String,
}

/// Inscrire des convocations **en cours** (V4, nature « rattrapage ») à la séance : la convocation prend la date, l'heure
/// et le lieu de la séance (déplacement tracé dans son historique).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscrireBody {
    pub rattrapages: Vec<Uuid>,
}

/// Constat du surveillant : `compose` (« composé, à corriger ») ou `absent` (CE-81).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstaterBody {
    pub constat: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceRattrapageDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub lieu: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    /// `prevue` ou `annulee`.
    pub etat: String,
    pub version: i32,
}

/// Un élève inscrit à la séance, pour une évaluation. Jamais de note ni de statut de résultat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscriptionDto {
    pub id: Uuid,
    pub rattrapage_id: Uuid,
    pub evaluation_id: Uuid,
    pub eleve_id: Uuid,
    pub titre_evaluation: String,
    pub matiere: Option<String>,
    /// `compose`, `absent` ou rien (pas encore constaté).
    pub constat: Option<String>,
    /// Un sujet de rattrapage est déposé pour cette évaluation.
    pub sujet_depose: bool,
    /// Aménagements d'examen de l'élève à la date de la séance (libellés du catalogue) : servis seulement quand le module
    /// santé est actif ; sinon vide et `amenagements_masques` vrai.
    pub amenagements: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceDetailDto {
    pub seance: SeanceRattrapageDto,
    pub inscriptions: Vec<InscriptionDto>,
    pub amenagements_masques: bool,
}

/// Côté professeur : où en sont les convocations de son évaluation inscrites à une séance (CE-81).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscriptionProfesseurDto {
    pub rattrapage_id: Uuid,
    pub eleve_id: Uuid,
    pub seance_id: Uuid,
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub lieu: Option<String>,
    pub constat: Option<String>,
    /// « Composé, à corriger » : le surveillant a constaté la composition, la note n'est pas encore saisie.
    pub a_corriger: bool,
    /// CE-81 : absent aussi au rattrapage ; le professeur constate l'absence (justifiée ou non) et reconvoque.
    pub reconvocation_proposee: bool,
}

// ───────────────────────────── Sujets (EVA-260, EVA-266, EVA-267) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerSujetBody {
    /// `commun`, `adapte` ou `rattrapage`.
    pub genre: String,
    /// Pour `adapte` : les élèves à qui ce sujet est destiné (au moins un, du public de l'évaluation) ; vide sinon.
    pub eleves: Vec<Uuid>,
    pub nom: String,
    pub mime_type: String,
    pub contenu_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SujetDto {
    pub id: Uuid,
    pub evaluation_id: Uuid,
    pub genre: String,
    pub nom: String,
    pub mime_type: String,
    pub taille_octets: i64,
    pub eleves: Vec<Uuid>,
    pub depose_par: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienSujetDto {
    pub url: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartagerSujetBody {
    pub eleve_id: Uuid,
    pub aesh_user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartageDto {
    pub id: Uuid,
    pub sujet_id: Uuid,
    pub eleve_id: Uuid,
    pub aesh_user_id: Uuid,
}

/// Ce que voit l'AESH : les sujets partagés pour ses élèves, tant que dure l'accompagnement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SujetPartageAeshDto {
    pub partage_id: Uuid,
    pub sujet_id: Uuid,
    pub evaluation_id: Uuid,
    pub eleve_id: Uuid,
    pub date_eval: NaiveDate,
    pub titre_evaluation: String,
    pub nom: String,
}

// ───────────────────────────── Préparation et rappel (EVA-266, CE-85) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmenagementCompteDto {
    pub code: String,
    pub libelle: String,
    pub eleves: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SujetAdapteAttenduDto {
    pub eleve_id: Uuid,
    /// Libellés des aménagements qui appellent un sujet adapté (« Sujets agrandis »…).
    pub amenagements: Vec<String>,
    pub sujet_joint: bool,
}

/// Résumé des aménagements du public, à préparer avant l'évaluation : des comptes par aménagement, et les élèves qui
/// attendent un sujet adapté (le professeur doit pouvoir le leur joindre).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparationDto {
    pub evaluation_id: Uuid,
    pub date_eval: NaiveDate,
    pub comptes: Vec<AmenagementCompteDto>,
    pub sujets_adaptes: Vec<SujetAdapteAttenduDto>,
    /// Élèves accompagnés par un AESH à la date de l'évaluation.
    pub eleves_accompagnes: i64,
}

/// CE-85 : la veille, « 1 élève a un sujet agrandi prévu, aucun sujet adapté joint ». Jamais de nom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RappelSujetAdapteDto {
    pub evaluation_id: Uuid,
    pub titre_evaluation: String,
    pub date_eval: NaiveDate,
    pub eleves_sans_sujet: i64,
    pub message: String,
}

// ───────────────────────────── Conflits d'accompagnement (EVA-268, CE-84) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationAccompagneeDto {
    pub evaluation_id: Uuid,
    pub cours_id: Uuid,
    pub eleve_id: Uuid,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

/// Deux évaluations simultanées de deux élèves accompagnés par le même AESH (CE-84).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflitAccompagnementDto {
    pub date: NaiveDate,
    pub aesh_user_id: Uuid,
    pub a: EvaluationAccompagneeDto,
    pub b: EvaluationAccompagneeDto,
    pub message: String,
}

/// Une personne avec qui partager un sujet pour un élève, et le partage déjà fait s'il y en a un.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartagePossibleDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub aesh_user_id: Uuid,
    pub aesh: String,
    pub partage_id: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_genres_et_constats_sont_fermes_et_sans_doublon() {
        for liste in [
            &GENRES_SUJET[..],
            &CONSTATS_RATTRAPAGE[..],
            &AMENAGEMENTS_SUJET_ADAPTE[..],
        ] {
            let mut v = liste.to_vec();
            v.sort_unstable();
            v.dedup();
            assert_eq!(v.len(), liste.len());
        }
    }

    #[test]
    fn un_dto_d_inscription_ne_porte_ni_note_ni_statut_de_resultat() {
        let i = InscriptionDto {
            id: Uuid::nil(),
            rattrapage_id: Uuid::nil(),
            evaluation_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            titre_evaluation: "DS".into(),
            matiere: None,
            constat: Some("compose".into()),
            sujet_depose: true,
            amenagements: vec![],
        };
        let json = serde_json::to_string(&i).unwrap();
        for interdit in ["valeur", "note", "statut", "moyenne"] {
            assert!(!json.contains(interdit), "{interdit} dans {json}");
        }
    }
}
