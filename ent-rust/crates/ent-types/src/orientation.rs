//! Types JSON du socle 23, lot B8a « orientation : destinations et campagnes ».
//!
//! Aucune règle ici : le serveur décide (droits, machine d'états, cohérence des étapes). Aucune donnée d'élève.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DestinationSaisieDto {
    pub code: String,
    pub libelle: String,
    /// `niveau`, `voie`, `serie`, `formation`, `maintien` ou `autre`.
    pub nature: String,
    #[serde(default = "vrai")]
    pub interne: bool,
    #[serde(default)]
    pub niveau_cible_id: Option<Uuid>,
    #[serde(default)]
    pub ordre: i16,
}

fn vrai() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DestinationMajDto {
    pub libelle: String,
    /// Absent : l'ordre ne change pas.
    #[serde(default)]
    pub ordre: Option<i16>,
    /// Absent : l'archivage ne change pas ; `true` archive, `false` rétablit.
    #[serde(default)]
    pub archivee: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DestinationDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub interne: bool,
    pub niveau_cible_id: Option<Uuid>,
    pub ordre: i16,
    pub archivee: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneDestinationDto {
    pub destination_id: Uuid,
    #[serde(default)]
    pub par_defaut: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtapeSaisieDto {
    /// `demande_provisoire`, `avis_provisoire`, `demande_definitive`, `proposition`, `decision`, `acceptation`, `appel`.
    pub nature: String,
    pub ouvre_le: DateTime<Utc>,
    pub ferme_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub id: Uuid,
    pub nature: String,
    pub ordre: i16,
    pub ouvre_le: DateTime<Utc>,
    pub ferme_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneSaisieDto {
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub libelle: String,
    pub gabarit_code: String,
    /// `famille_dabord` ou `conseil_dabord`.
    pub mode: String,
    pub destinations: Vec<CampagneDestinationDto>,
    pub etapes: Vec<EtapeSaisieDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub libelle: String,
    pub gabarit_code: String,
    pub mode: String,
    pub etat: String,
    pub version: i32,
    pub destinations: Vec<CampagneDestinationDto>,
    pub etapes: Vec<EtapeDto>,
}

/// Copie d'une campagne d'une année à l'autre : les dates se décalent de l'écart entre les deux années.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneCopieDto {
    pub annee_cible_id: Uuid,
    #[serde(default)]
    pub libelle: Option<String>,
}

// ───────────────────────── Fiches de dialogue (lots B8b, B8c, B9) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestionSaisieDto {
    /// Absente : la question est toujours posée ; sinon seulement pour cette destination.
    #[serde(default)]
    pub destination_id: Option<Uuid>,
    /// `option`, `langue`, `specialite` ou `texte`.
    pub nature: String,
    pub libelle: String,
    #[serde(default)]
    pub min_choix: i16,
    #[serde(default = "un")]
    pub max_choix: i16,
    /// Libellés proposés (vide pour une question `texte`).
    #[serde(default)]
    pub choix: Vec<String>,
}

fn un() -> i16 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestionDto {
    pub id: Uuid,
    pub destination_id: Option<Uuid>,
    pub nature: String,
    pub libelle: String,
    pub min_choix: i16,
    pub max_choix: i16,
    pub choix: Vec<ChoixDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglagesCampagneDto {
    pub delai_tacite_jours: i16,
    pub delai_reponse_jours_ouvres: i16,
    pub procedure_appel: String,
    /// Accepter, faire appel ou retirer un appel exige une connexion par passkey de moins de cinq minutes (R-B27).
    #[serde(default = "oui")]
    pub passkey_exigee: bool,
    /// Envoyer aux responsables sans compte un lien personnel pour lire la fiche.
    #[serde(default = "oui")]
    pub lien_sans_compte: bool,
    /// Joindre le PDF (avis, décision, appel) au courriel des responsables, donc en clair. Décoché par défaut ;
    /// la pièce est rangée au dossier dans tous les cas.
    #[serde(default)]
    pub pdf_courriel: bool,
}

fn oui() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GenerationDto {
    pub creees: i64,
    pub deja: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvoiDto {
    pub envoyes: i64,
    /// Élèves pour lesquels aucun compte n'a pu être prévenu (à saisir sur papier).
    pub sans_destinataire: Vec<String>,
    /// Fiches pour lesquelles au moins un lien personnel est parti (responsable sans compte).
    #[serde(default)]
    pub liens: i64,
}

// ───────────── Lien personnel d'un responsable sans compte : lecture seule, aucune session ─────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JetonLienBody {
    pub jeton: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CodeLienBody {
    pub jeton: String,
    pub code: String,
}

/// Ce qu'un lien dit **avant** le code : rien qui désigne l'enfant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LienPublicDto {
    pub etablissement: String,
    pub campagne: String,
    /// `demande_provisoire`, `demande_definitive` ou `decision`.
    pub etape: String,
    pub expire_le: DateTime<Utc>,
}

/// Une ligne du tableau de la campagne.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheLigneDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    /// Code stable : `attente_famille`, `attente_second`, `conflit`, `attente_conseil`, `attente_decision`,
    /// `attente_reponse`, `refusee`, `appel`, `definitive`, `retiree`.
    pub statut: String,
    pub prochaine_action: String,
    pub voeu: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReponseQuestionSaisieDto {
    pub question_id: Uuid,
    #[serde(default)]
    pub choix: Vec<Uuid>,
    #[serde(default)]
    pub texte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuSaisieDto {
    pub destination_id: Uuid,
    #[serde(default)]
    pub etablissement_souhaite: Option<String>,
    #[serde(default)]
    pub reponses: Vec<ReponseQuestionSaisieDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DepotSaisieDto {
    /// `demande_provisoire` ou `demande_definitive`.
    pub etape: String,
    /// Du préféré au moins préféré.
    pub voeux: Vec<VoeuSaisieDto>,
    #[serde(default)]
    pub commentaire: Option<String>,
    /// Saisie papier seulement : le nom porté sur le formulaire. En ligne, le serveur signe avec l'identité du compte.
    pub signature: String,
    /// Saisie papier : le formulaire signé, PDF en base64 (obligatoire).
    #[serde(default)]
    pub piece: Option<String>,
    /// Saisie papier : remplacer des vœux déposés en ligne, après vérification.
    #[serde(default)]
    pub remplace_en_ligne: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuDto {
    pub rang: i16,
    pub destination_id: Uuid,
    pub destination: String,
    pub etablissement_souhaite: Option<String>,
    /// « Question : réponses ».
    pub reponses: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DepotDto {
    pub id: Uuid,
    pub etape: String,
    pub signataire: String,
    pub papier: bool,
    pub depose_le: DateTime<Utc>,
    pub commentaire: Option<String>,
    pub voeux: Vec<VoeuDto>,
    /// `en_attente_second`, `confirmee`, `accord_tacite`, `conflit` ou `resolue`.
    pub etat_accord: String,
    pub contradictions: Vec<String>,
    pub resolution: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvisSaisieDto {
    pub destination_id: Uuid,
    /// `favorable`, `reserve`, `defavorable` ou `autre`.
    pub avis: String,
    #[serde(default)]
    pub options: Option<String>,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvisDto {
    /// `provisoire` ou `proposition`.
    pub moment: String,
    pub destination_id: Uuid,
    pub destination: String,
    pub avis: String,
    pub options: Option<String>,
    pub motif: Option<String>,
    pub publie: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionDto {
    pub id: Uuid,
    pub destination_id: Uuid,
    pub destination: String,
    pub conforme: bool,
    pub motivation: Option<String>,
    pub motif_avenant: Option<String>,
    pub decide_le: DateTime<Utc>,
    pub limite_reponse: NaiveDate,
    /// Qui a signé, avec la mention de délégation s'il y en a une.
    #[serde(default)]
    pub signature: Option<String>,
    /// `accepte`, `refuse`, `constatee` (silence constaté par la direction) ou absente. Rien n'est déduit d'un délai.
    pub reponse: Option<String>,
    pub reponse_motif: Option<String>,
    /// La date limite de la personne qui lit, une fois notifiée.
    #[serde(default)]
    pub ma_limite: Option<NaiveDate>,
    #[serde(default)]
    pub ma_reponse: Option<String>,
    /// Personnel seulement : chaque responsable, sa notification et sa réponse.
    #[serde(default)]
    pub titulaires: Vec<TitulaireDecisionDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TitulaireDecisionDto {
    pub id: Uuid,
    pub nom: String,
    pub a_un_compte: bool,
    pub notifie_le: Option<DateTime<Utc>>,
    /// `ouverture_authentifiee` ou `main_propre`.
    pub mode: Option<String>,
    pub date_limite: Option<NaiveDate>,
    pub reponse: Option<String>,
}

/// Remise en main propre de la décision, contre émargement (PDF en base64).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseSaisieDto {
    pub titulaire: Uuid,
    pub piece: String,
}

/// Réponse d'un responsable reçue sur papier signé.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReponsePapierDto {
    pub titulaire: Uuid,
    pub accepte: bool,
    #[serde(default)]
    pub motif: Option<String>,
    pub piece: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PieceAppelDto {
    pub id: Uuid,
    pub libelle: String,
    pub recue_le: Option<NaiveDate>,
    /// Pièce de santé : elle ne figure pas dans le dossier téléchargé, elle est remise sous pli.
    #[serde(default)]
    pub sous_pli: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppelDto {
    pub id: Uuid,
    /// `ouvert`, `transmis`, `decide`, `retire` ou `clos`.
    pub etat: String,
    pub motif_famille: String,
    pub demande_le: DateTime<Utc>,
    pub commission: Option<String>,
    pub commission_le: Option<NaiveDate>,
    pub issue: Option<String>,
    pub destination: Option<String>,
    pub observations: Option<String>,
    pub pieces: Vec<PieceAppelDto>,
    /// Membres de la commission (équipe seulement).
    #[serde(default)]
    pub membres: Vec<MembreCommissionDto>,
    /// Maintien dans la classe d'origine (D. 331-37) : demandé, puis accordé.
    #[serde(default)]
    pub maintien_demande_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub maintien_accorde_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MembreCommissionDto {
    pub id: Uuid,
    pub nom: String,
    pub qualite: String,
    /// Adresse du membre : elle permet de lui ouvrir un accès borné au dossier.
    #[serde(default)]
    pub courriel: Option<String>,
    #[serde(default)]
    pub envoye_le: Option<DateTime<Utc>>,
    /// Consultations du dossier par ce membre.
    #[serde(default)]
    pub consultations: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MembreSaisieDto {
    pub nom: String,
    pub qualite: String,
    #[serde(default)]
    pub courriel: Option<String>,
}

/// Ce qu'un membre de commission voit avant son code : rien sur l'enfant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommissionPublicDto {
    pub etablissement: String,
    pub commission_le: NaiveDate,
    /// Dernier jour d'accès (séance + 7 jours).
    pub jusqu_au: NaiveDate,
}

/// Information des familles sur le traitement de leurs données (RGPD art. 13), jointe à la fiche de dialogue.
pub const INFORMATION_ORIENTATION: &str = "Vos données : l'établissement traite les vœux, avis, décisions et appels d'orientation pour remplir sa mission (code de l'éducation, art. D. 331-31 et suivants). Ils sont lus par la direction, les personnels chargés de l'orientation, le professeur principal et, en cas d'appel, la commission d'appel. Ils sont conservés le temps prévu pour le dossier scolaire. Vous pouvez y accéder, les faire rectifier ou demander des précisions auprès de l'établissement et de son délégué à la protection des données, et saisir la CNIL.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntretienSaisieDto {
    pub tenu_le: NaiveDate,
    pub participants: String,
    pub compte_rendu: String,
}

/// Ce que l'acteur peut faire sur la fiche, à cet instant (le serveur décide, l'écran affiche).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ActionsFicheDto {
    /// Étape de saisie ouverte à l'acteur, s'il y en a une.
    pub deposer: Option<String>,
    pub confirmer: bool,
    pub avis_eleve: bool,
    pub repondre_decision: bool,
    pub retirer_appel: bool,
    /// La famille peut demander le maintien dans la classe d'origine.
    #[serde(default)]
    pub demander_maintien: bool,
    pub preparer_avis: bool,
    pub publier_avis: bool,
    pub decider: bool,
    pub resoudre_conflit: bool,
    pub gerer: bool,
    /// Conduire un appel : dossier, pièces, commission, transmission.
    #[serde(default)]
    pub conduire_appel: bool,
    /// Enregistrer la décision de la commission, le maintien, puis clore l'appel.
    #[serde(default)]
    pub juger_appel: bool,
    /// La direction peut constater que le délai est passé sans réponse.
    #[serde(default)]
    pub constater: bool,
    /// Accepter, contester ou retirer demande une nouvelle identification par passkey (§28 C).
    #[serde(default)]
    pub preuve_passkey: bool,
}

/// Défi WebAuthn lié à un geste sur une décision : cinq minutes, un seul usage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefiOrientationDto {
    pub defi_id: Uuid,
    pub options: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefiSaisieDto {
    /// `accepter`, `contester` ou `retirer`.
    pub geste: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreuvePasskeyDto {
    pub defi_id: Uuid,
    pub credential: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheDto {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub campagne: String,
    pub campagne_etat: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub statut: String,
    pub prochaine_action: String,
    pub etapes: Vec<EtapeDto>,
    pub destinations: Vec<DestinationDto>,
    pub questions: Vec<QuestionDto>,
    pub depots: Vec<DepotDto>,
    pub avis: Vec<AvisDto>,
    pub avis_eleve: Option<String>,
    pub decision: Option<DecisionDto>,
    pub appel: Option<AppelDto>,
    /// Réservé à l'équipe (vide pour la famille et l'élève).
    pub entretiens: Vec<EntretienSaisieDto>,
    pub procedure_appel: String,
    pub actions: ActionsFicheDto,
    /// Dispositif d'accompagnement prévu si le redoublement est décidé.
    #[serde(default)]
    pub accompagnement: Option<String>,
    /// L'accord du DASEN est au dossier.
    #[serde(default)]
    pub accord_dasen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RedoublementSaisieDto {
    pub accompagnement: String,
    /// PDF en base64 (second redoublement au collège).
    #[serde(default)]
    pub accord_dasen: Option<String>,
    /// Au collège, sans historique : l'élève a-t-il déjà redoublé ? Jamais supposé « non » (R-B32).
    #[serde(default)]
    pub deja_redouble: Option<bool>,
    /// Comment la réponse a été vérifiée.
    #[serde(default)]
    pub verification: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModeleCampagneDto {
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModeleSaisieDto {
    pub modele: String,
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    #[serde(default)]
    pub libelle: Option<String>,
}

/// Une fiche dans la liste de la famille ou de l'élève.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaFicheDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_prenom: String,
    pub campagne: String,
    pub statut: String,
    pub prochaine_action: String,
    pub a_faire: bool,
}
