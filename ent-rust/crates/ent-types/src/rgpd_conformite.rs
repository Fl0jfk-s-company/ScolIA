//! Conformité de l'établissement (socle 27, G1, G2 et G9) : registre des traitements, durées de conservation, analyse
//! d'impact et mentions d'information. Tout arrive prérempli ; l'établissement garde, modifie ou complète.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Ce qu'il reste à faire avant d'accueillir de vraies données.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatConformiteDto {
    pub pret: bool,
    pub points: Vec<PointOuvertDto>,
    pub texte: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointOuvertDto {
    pub code: String,
    /// `bloquant` ou `avertissement`.
    pub gravite: String,
    pub libelle: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentConformiteDto {
    pub code: String,
    pub libelle: String,
    pub etat: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauConformiteDto {
    pub etat: EtatConformiteDto,
    pub documents: Vec<DocumentConformiteDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentBody {
    /// `manquant`, `valide` ou `sans_objet` (avec sa raison).
    pub etat: String,
    pub raison: Option<String>,
}

// ───────────────────────────── Registre ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DureeFicheDto {
    pub categorie: String,
    pub libelle: String,
    pub utilite_mois: Option<i32>,
    pub intermediaire_mois: Option<i32>,
    pub etat: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FicheRegistreDto {
    pub code: String,
    pub libelle: String,
    pub finalite: String,
    /// Texte proposé par ScolIA, quand l'établissement en a retenu un autre.
    pub finalite_proposee: Option<String>,
    pub personnes: Vec<String>,
    pub categories_donnees: Vec<String>,
    pub destinataires_internes: Vec<String>,
    pub destinataires_externes: Vec<String>,
    pub soustraitants: Vec<String>,
    pub durees: Vec<DureeFicheDto>,
    pub transferts_hors_ue: String,
    pub mesures_securite: Vec<String>,
    /// Faux quand le module correspondant est éteint : le traitement n'existe pas.
    pub actif: bool,
    /// `non_initialise`, `a_completer`, `complete`, `a_revoir` ou `valide`.
    pub etat: String,
    pub base_legale: String,
    pub base_legale_proposee: String,
    pub base_legale_motif: Option<String>,
    /// `etablissement`, `ogec` ou `autre`.
    pub responsable: String,
    pub responsable_libelle: Option<String>,
    pub version_validee: Option<i32>,
    pub valide_le: Option<DateTime<Utc>>,
    pub ecarts_ouverts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementLocalDto {
    pub code: String,
    pub libelle: String,
    pub finalite: String,
    pub base_legale: String,
    pub base_legale_motif: Option<String>,
    pub responsable: String,
    pub responsable_libelle: Option<String>,
    pub etat: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistreDto {
    pub fiches: Vec<FicheRegistreDto>,
    pub traitements_hors_scolia: Vec<TraitementLocalDto>,
    pub nb_valides: usize,
    pub nb_a_completer: usize,
    pub nb_a_revoir: usize,
    pub synthese: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangementRegistreDto {
    pub le: DateTime<Utc>,
    pub par: Option<String>,
    pub evenement: String,
    pub objet: String,
    pub champ: Option<String>,
    pub ancienne: Option<String>,
    pub nouvelle: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FicheBody {
    pub finalite: Option<String>,
    pub base_legale: String,
    pub motif: Option<String>,
    pub responsable: String,
    pub responsable_libelle: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementLocalBody {
    pub libelle: String,
    pub finalite: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinataireBody {
    pub libelle: String,
    /// `administration` ou `partenaire`.
    pub nature: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinataireRetraitBody {
    pub libelle: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SousTraitantDto {
    pub nom: String,
    pub service: String,
    pub region: Option<String>,
    pub pays: String,
    pub garanties: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnonceSousTraitantDto {
    pub id: Uuid,
    pub soustraitant: String,
    /// `entree`, `sortie` ou `changement`.
    pub nature: String,
    pub annonce_le: NaiveDate,
    pub effet_le: NaiveDate,
    pub objection_possible: bool,
    pub objection_deposee: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SousTraitantLocalDto {
    pub nom: String,
    pub service: String,
    pub region: Option<String>,
    pub accord_connu: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SousTraitantsDto {
    pub plateforme: Vec<SousTraitantDto>,
    pub annonces: Vec<AnnonceSousTraitantDto>,
    pub locaux: Vec<SousTraitantLocalDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SousTraitantRetraitBody {
    pub nom: String,
    pub service: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionBody {
    pub motif: String,
}

// ───────────────────────────── Durées de conservation ─────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BornesDto {
    pub utilite_min: Option<u16>,
    pub utilite_max: Option<u16>,
    pub intermediaire_min: Option<u16>,
    pub intermediaire_max: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionDureeDto {
    pub version: i32,
    pub utilite_mois: Option<i32>,
    pub intermediaire_mois: Option<i32>,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleConservationDto {
    pub categorie: String,
    pub libelle: String,
    pub fait_generateur: String,
    /// 0 : la durée du catalogue n'est pas encore reprise par l'établissement.
    pub version: i32,
    /// `validee`, `a_valider` ou `en_attente_dpo`.
    pub etat: String,
    pub utilite_mois: Option<i32>,
    pub intermediaire_mois: Option<i32>,
    pub sort_final: String,
    pub visa_exige: bool,
    pub source: String,
    /// `verifie`, `non_verifie` ou `recommande`.
    pub fiabilite: String,
    pub motif_ajustement: Option<String>,
    pub valide_le: Option<DateTime<Utc>>,
    pub proposition_en_cours: bool,
    pub proposition: Option<PropositionDureeDto>,
    pub bornes: BornesDto,
    /// Nettoyages automatiques déjà en place, avec la durée qu'ils appliquent.
    #[serde(default)]
    pub nettoyages: Vec<String>,
    /// Durée réglée plus courte qui remplacera celle affichée (traces d'accès : 30 jours après le changement).
    #[serde(default)]
    pub a_venir: Option<DureeAVenirDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DureeAVenirDto {
    pub utilite_mois: i32,
    pub le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolitiqueConservationDto {
    pub version_catalogue: String,
    /// `public`, `prive_sous_contrat` ou `prive_hors_contrat`.
    pub profil: String,
    pub dpo_nomme: bool,
    pub non_chargees: Vec<String>,
    pub regles: Vec<RegleConservationDto>,
    pub nb_validees: usize,
    pub synthese: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjusterDureeBody {
    /// `None` garde la durée en place.
    pub utilite_mois: Option<u16>,
    pub intermediaire_mois: Option<u16>,
    pub motif: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValiderDureesBody {
    pub durees: Vec<DureeLueBody>,
}

/// Une durée à valider, avec la version que la personne a sous les yeux.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DureeLueBody {
    pub code: String,
    pub version: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatutEtablissementBody {
    pub profil: String,
}

// ───────────────────────────── Analyse d'impact ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "valeur", rename_all = "snake_case")]
pub enum ValeurReponseDto {
    /// `oui` ou `non`.
    Code(String),
    Texte(String),
    Nombre(i32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionDto {
    pub code: String,
    pub etape: String,
    pub libelle: String,
    /// `oui_non`, `texte` ou `nombre`.
    pub type_question: String,
    pub obligatoire: bool,
    /// `connu`, `repondu` ou `a_repondre`.
    pub statut: String,
    pub valeur: Option<ValeurReponseDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionnaireDto {
    pub questions: Vec<QuestionDto>,
    pub nb_connues: usize,
    pub nb_a_repondre: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CritereDto {
    pub code: String,
    pub libelle: String,
    pub rempli: bool,
    /// `deduit`, `declare` ou `a_declarer`.
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionAipdDto {
    pub version: i32,
    /// `brouillon`, `validee`, `a_revoir` ou `remplacee`.
    pub etat: String,
    pub traitements: Vec<String>,
    pub mesures_locales: Option<String>,
    pub valide_le: Option<DateTime<Utc>>,
    pub a_jour: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatAipdDto {
    pub criteres: Vec<CritereDto>,
    pub nb_remplis: usize,
    pub requise: bool,
    pub a_declarer: Vec<String>,
    pub traitements_concernes: Vec<String>,
    pub brouillon: Option<VersionAipdDto>,
    pub en_vigueur: Option<VersionAipdDto>,
    pub mesures_plateforme: Vec<String>,
    pub texte: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyseImpactDto {
    pub questionnaire: QuestionnaireDto,
    pub analyse: EtatAipdDto,
    /// Libellés des fiches du registre, par code, pour nommer les traitements couverts.
    pub fiches: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseBody {
    pub code: String,
    /// `None` efface la réponse.
    pub valeur: Option<ValeurReponseDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionBody {
    /// `None` garde les mesures déjà écrites, un texte vide les efface.
    pub mesures_locales: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LierTraitementBody {
    pub code: String,
    pub lier: bool,
}

// ───────────────────────────── Mentions d'information ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionMentionDto {
    pub titre: String,
    pub lignes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionDto {
    pub public: String,
    pub sections: Vec<SectionMentionDto>,
    pub version_publiee: Option<i32>,
    pub publiee_le: Option<DateTime<Utc>>,
    /// Le texte affiché est celui de la dernière version publiée.
    pub a_jour: bool,
}

// ───────────────────────────── « Vos données », « pourquoi garde-t-on ? », revue et rapport annuels ────────────────

/// Page « Vos données » de la personne connectée : ce que l'établissement fait des données de son public.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VosDonneesDto {
    pub dpo_contact: Option<String>,
    pub rubriques: Vec<SectionMentionDto>,
    pub droits: Vec<String>,
    /// Absent quand la mention est publiée et à jour.
    pub avertissement: Option<String>,
}

/// Réponse à « pourquoi garde-t-on cette donnée ? » (RGP-138), en une phrase à recopier.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PourquoiDto {
    pub texte: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitRevueDto {
    pub code: String,
    pub libelle: String,
    pub constats: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointRevueDto {
    pub code: String,
    /// `revu_sans_suite` ou `suite_a_donner` (le commentaire est alors exigé).
    pub constat: String,
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueFaiteDto {
    pub faite_le: DateTime<Utc>,
    pub observations: Option<String>,
    pub points: Vec<PointRevueDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueAnnuelleDto {
    pub annee_scolaire: i32,
    pub faits: Vec<FaitRevueDto>,
    pub faite: Option<RevueFaiteDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueAnnuelleBody {
    pub points: Vec<PointRevueDto>,
    pub observations: Option<String>,
}

/// Rapport annuel (RGP-239) : des chiffres, aucun nom.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportAnnuelDto {
    pub annee_scolaire: i32,
    pub texte: String,
    pub fiches_actives: usize,
    pub fiches_validees: usize,
    pub regles_validees: usize,
    pub regles_total: usize,
    pub mentions_publiees: i64,
    pub demandes_recues: i64,
    pub demandes_closes: i64,
    pub demandes_hors_delai: i64,
    pub demandes_en_cours: i64,
    pub soustraitants_plateforme: usize,
    pub soustraitants_locaux: i64,
    pub aipd: String,
    pub revue_faite: bool,
}
