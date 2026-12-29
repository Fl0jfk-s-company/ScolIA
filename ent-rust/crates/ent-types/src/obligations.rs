//! Obligations légales : honorabilité, listes aux mairies, compte de résultat, registre d'accessibilité, profession des
//! responsables et constat d'effectifs.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReglageHonorabiliteDto {
    /// Durée de validité d'un contrôle, en mois (1 à 12 : la loi impose au moins un contrôle par an).
    pub validite_mois: i16,
    /// Alerte avant l'échéance, en jours.
    pub preavis_jours: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdulteHonorabiliteDto {
    /// Compte de l'établissement, ou `None` pour un adulte saisi à la main.
    pub user_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub nom: String,
    /// Rôle du compte ou catégorie de l'adulte saisi.
    pub categorie: String,
    /// `a_verifier`, `valide`, `bientot_echue`, `echue` ou `non_valide`.
    pub etat: String,
    pub verifie_le: Option<NaiveDate>,
    pub echeance: Option<NaiveDate>,
    /// `attestation` ou `rectorat`.
    pub origine: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerificationHonorabiliteBody {
    pub user_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub statut: String,
    pub origine: String,
    pub verifie_le: NaiveDate,
    /// Absente : date de vérification + la durée réglée. Ne peut qu'être plus courte.
    pub echeance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NouvelAdulteBody {
    pub nom: String,
    pub prenom: String,
    pub categorie: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResponsableMairieDto {
    pub nom: String,
    pub prenom: String,
    pub adresse: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnfantMairieDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: NaiveDate,
    pub lieu_naissance: String,
    pub adresse: String,
    pub responsables: Vec<ResponsableMairieDto>,
    /// Mutations seulement : `arrivee` ou `depart`, et sa date.
    pub mouvement: Option<String>,
    pub date_mouvement: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommuneMairieDto {
    pub commune_cog: String,
    pub commune: String,
    pub enfants: Vec<EnfantMairieDto>,
    pub envoye_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListeMairieDto {
    pub nature: String,
    pub periode: NaiveDate,
    /// Date limite légale (rentrée + 8 jours, ou fin du mois).
    pub echeance: Option<NaiveDate>,
    pub communes: Vec<CommuneMairieDto>,
    /// Enfants qu'aucune liste ne porte encore : à compléter avant l'envoi.
    pub sans_commune: Vec<String>,
    pub sans_naissance: Vec<String>,
    /// Adresses protégées ou dossiers confidentiels, jamais écrits dans une liste : à traiter par la direction.
    pub a_traiter_a_part: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvoiMairieBody {
    pub nature: String,
    pub periode: NaiveDate,
    pub commune_cog: String,
    pub envoye_le: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvoiDdfipDto {
    /// Établissement privé sous contrat : l'obligation le concerne (régime de l'entité comptable).
    pub concerne: bool,
    /// Clôture de l'exercice.
    pub cloture: NaiveDate,
    /// Trois mois après la clôture.
    pub echeance: NaiveDate,
    pub envoye_le: Option<NaiveDate>,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoterEnvoiDdfipBody {
    pub envoye_le: NaiveDate,
    pub reference: Option<String>,
}

// ── Registre public d'accessibilité ──────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RubriqueAccessibiliteDto {
    pub code: String,
    pub libelle: String,
    /// `fourni`, `sans_objet` ou `a_completer`.
    pub statut: String,
    pub texte: String,
    pub date_piece: Option<NaiveDate>,
    /// La pièce a plus d'un an alors qu'elle se renouvelle chaque année.
    pub a_actualiser: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistreAccessibiliteDto {
    pub id: Uuid,
    pub site: String,
    /// Catégorie de l'établissement recevant du public, de 1 à 5.
    pub categorie: i16,
    pub rubriques: Vec<RubriqueAccessibiliteDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauRegistreBody {
    pub site: String,
    pub categorie: i16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RubriqueAccessibiliteBody {
    pub code: String,
    pub statut: String,
    pub texte: String,
    pub date_piece: Option<NaiveDate>,
}

// ── Profession des responsables ──────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResponsablePcsDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub eleves: String,
    pub code: Option<i16>,
    pub profession: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListePcsDto {
    pub total: i64,
    pub renseignes: i64,
    /// Au plus 200 responsables : ceux à compléter d'abord, ou ceux qui correspondent à la recherche.
    pub responsables: Vec<ResponsablePcsDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaisiePcsBody {
    pub personne_id: Uuid,
    /// Absent : on efface la saisie.
    pub code: Option<i16>,
    pub profession: Option<String>,
}

// ── Constat d'effectifs figé ─────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstatResumeDto {
    pub id: Uuid,
    pub arrete_au: NaiveDate,
    pub fige_le: DateTime<Utc>,
    pub effectif: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EleveConstatDto {
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub niveau: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommuneConstatDto {
    pub commune_cog: String,
    pub commune: String,
    /// Niveau et nombre d'élèves, dans l'ordre des niveaux.
    pub niveaux: Vec<(String, i64)>,
    pub eleves: Vec<EleveConstatDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstatDto {
    pub resume: ConstatResumeDto,
    pub communes: Vec<CommuneConstatDto>,
    /// Résidence alternée sur deux communes : à répartir avec les mairies.
    pub alternance: Vec<EleveConstatDto>,
    pub sans_commune: Vec<EleveConstatDto>,
    pub a_traiter_a_part: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauConstatBody {
    pub arrete_au: NaiveDate,
}

/// Catégories socioprofessionnelles des responsables : codes de la fiche de renseignements de l'Éducation nationale.
pub const CODES_PCS: [(i16, &str); 37] = [
    (10, "Agriculteur exploitant"),
    (21, "Artisan"),
    (22, "Commerçant et assimilé"),
    (23, "Chef d'entreprise de 10 salariés ou plus"),
    (31, "Profession libérale"),
    (33, "Cadre de la fonction publique"),
    (34, "Professeur, profession scientifique"),
    (
        35,
        "Profession de l'information, des arts et des spectacles",
    ),
    (37, "Cadre administratif ou commercial d'entreprise"),
    (38, "Ingénieur ou cadre technique d'entreprise"),
    (42, "Professeur des écoles, instituteur et assimilé"),
    (
        43,
        "Profession intermédiaire de la santé et du travail social",
    ),
    (44, "Clergé, religieux"),
    (
        45,
        "Profession intermédiaire administrative de la fonction publique",
    ),
    (
        46,
        "Profession intermédiaire administrative ou commerciale en entreprise",
    ),
    (47, "Technicien"),
    (48, "Contremaître, agent de maîtrise"),
    (
        52,
        "Employé civil ou agent de service de la fonction publique",
    ),
    (53, "Policier ou militaire"),
    (54, "Employé administratif d'entreprise"),
    (55, "Employé de commerce"),
    (56, "Personnel des services directs aux particuliers"),
    (62, "Ouvrier qualifié de type industriel"),
    (63, "Ouvrier qualifié de type artisanal"),
    (64, "Chauffeur"),
    (
        65,
        "Ouvrier qualifié de la manutention, du magasinage ou du transport",
    ),
    (67, "Ouvrier non qualifié de type industriel"),
    (68, "Ouvrier non qualifié de type artisanal"),
    (69, "Ouvrier agricole"),
    (71, "Retraité agriculteur exploitant"),
    (72, "Retraité artisan, commerçant ou chef d'entreprise"),
    (74, "Ancien cadre"),
    (75, "Ancienne profession intermédiaire"),
    (77, "Ancien employé"),
    (78, "Ancien ouvrier"),
    (81, "Chômeur n'ayant jamais travaillé"),
    (85, "Personne sans activité professionnelle"),
];

/// Fichier préparé par le serveur (registre à afficher, export), en base64.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FichierObligationDto {
    pub nom: String,
    pub mime: String,
    pub contenu_base64: String,
}
