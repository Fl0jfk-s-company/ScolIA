//! Stages (socle 39, lots ST0 et ST1 (a)) : dispositifs, paramètres, organismes, sites, contacts,
//! périodes (`docs/socles/39_STAGES.md` §9, §10, §19). Routes `ent-api/src/stages.rs` (préfixe
//! `/stages`) et routes historiques `/entreprises`, `/conventions-stage`. Aucune logique métier.
//!
//! Les états restent des chaînes : `declaree` (stage connu **sans convention signée dans ScolIA**),
//! `cloturee`, `annulee` ; organisme `actif`, `a_verifier`, `ferme`, `deconseille`, `interdit` ;
//! période `prevue`, `publiee`, `close`. Toute modification renvoie la `version` lue (verrou
//! optimiste) ; un refus porte un message en français, sans donnée personnelle.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Dispositif fourni par ScolIA (référence globale) avec son activation dans l'établissement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispositifStageDto {
    pub code: String,
    pub libelle: String,
    pub observation_seule: bool,
    pub regime_at: bool,
    pub allocation: bool,
    pub actif: bool,
}

/// `PUT /stages/dispositifs/{code}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiverDispositifBody {
    pub actif: bool,
}

fn oui() -> bool {
    true
}

/// Paramètres de l'établissement (§19.1). `version` = 0 tant que rien n'a été enregistré.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParametresStageDto {
    pub assureur_nom: Option<String>,
    pub assurance_contrat: Option<String>,
    pub deliberation_ref: Option<String>,
    pub deliberation_le: Option<NaiveDate>,
    pub max_stagiaires_referent: Option<i16>,
    pub max_stagiaires_organisme: Option<i16>,
    /// Courriels automatiques aux familles (ouverture d'une période, élève sans lieu).
    #[serde(default = "oui")]
    pub relance_auto: bool,
    pub relance_ouverture_j: i16,
    pub relance_sans_lieu_j: i16,
    pub alerte_veille_heure: NaiveTime,
    pub conservation_contacts_annees: i16,
    pub etablissement_signe_en_dernier: bool,
    pub accord_titulaires: String,
    pub stage_famille: String,
    /// `true` : l'assurance est renseignée (obligatoire avant la première convention, DN-18).
    pub assurance_renseignee: bool,
    pub version: i32,
}

/// `PUT /stages/parametres`. Champ absent = inchangé ; pour les champs facultatifs, `null`
/// explicite = effacer. `version` : celle lue (omise à la première écriture).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModifierParametresStageBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub assurance: Option<Option<AssuranceBody>>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub deliberation: Option<Option<DeliberationBody>>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_stagiaires_referent: Option<Option<i16>>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_stagiaires_organisme: Option<Option<i16>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relance_auto: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relance_ouverture_j: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relance_sans_lieu_j: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conservation_contacts_annees: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etablissement_signe_en_dernier: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accord_titulaires: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_famille: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssuranceBody {
    pub assureur_nom: String,
    pub contrat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliberationBody {
    pub reference: String,
    pub date: NaiveDate,
}

/// Distingue « champ absent » (`None`) de « `null` explicite » (`Some(None)`).
fn double_option<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Organisme du carnet (détail). Les contacts ont leur propre lecture : ils ne sont jamais joints
/// à cette réponse.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganismeStageDto {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siret: Option<String>,
    pub adresse: String,
    #[serde(rename = "type")]
    pub type_organisme: String,
    pub enseigne: Option<String>,
    pub code_postal: Option<String>,
    pub commune: Option<String>,
    pub pays: String,
    pub etat: String,
    pub etat_motif_code: Option<String>,
    /// Texte libre court : renvoyé aux seuls porteurs de `stages.organismes.gerer`.
    pub etat_motif_texte: Option<String>,
    pub version: i32,
}

/// `PUT /stages/organismes/{id}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModifierOrganismeBody {
    pub version: i32,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_organisme: Option<String>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub enseigne: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adresse: Option<String>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub code_postal: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub commune: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pays: Option<String>,
}

/// `POST /stages/organismes/{id}/etat` (STG-117).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChangerEtatOrganismeBody {
    pub version: i32,
    pub etat: String,
    #[serde(default)]
    pub motif_code: Option<String>,
    #[serde(default)]
    pub motif_texte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteStageDto {
    pub id: Uuid,
    pub entreprise_id: Uuid,
    pub libelle: String,
    pub adresse_ligne1: String,
    pub adresse_ligne2: Option<String>,
    pub code_postal: String,
    pub commune: String,
    pub pays: String,
    pub actif: bool,
    pub version: i32,
}

/// `POST /stages/organismes/{id}/sites` et `PUT /stages/sites/{id}` (`version` requise en modification).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteStageBody {
    #[serde(default)]
    pub version: Option<i32>,
    pub libelle: String,
    pub adresse_ligne1: String,
    #[serde(default)]
    pub adresse_ligne2: Option<String>,
    pub code_postal: String,
    pub commune: String,
    #[serde(default)]
    pub pays: Option<String>,
}

/// Contact de l'organisme : donnée personnelle d'une personne extérieure, lisible des seuls
/// porteurs de `stages.organismes.gerer`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactStageDto {
    pub id: Uuid,
    pub entreprise_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub fonction: Option<String>,
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub est_tuteur: bool,
    pub est_signataire: bool,
    pub est_rh: bool,
    pub informe_le: Option<NaiveDate>,
    pub actif: bool,
    pub version: i32,
}

/// `POST /stages/organismes/{id}/contacts` et `PUT /stages/contacts/{id}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactStageBody {
    #[serde(default)]
    pub version: Option<i32>,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub fonction: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub est_tuteur: bool,
    #[serde(default)]
    pub est_signataire: bool,
    #[serde(default)]
    pub est_rh: bool,
}

/// `POST /stages/contacts/{id}/desactiver`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionBody {
    pub version: i32,
}

/// Public d'une période : exactement un des trois identifiants.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PublicPeriodeDto {
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeriodeStageDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub dispositif_code: String,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `collective` ou `individuelle`.
    #[serde(rename = "type")]
    pub type_periode: String,
    pub motif: Option<String>,
    pub etat: String,
    pub publics: Vec<PublicPeriodeDto>,
    pub version: i32,
}

/// `POST /stages/periodes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreerPeriodeStageBody {
    pub annee_id: Uuid,
    pub dispositif_code: String,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub individuelle: bool,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub publics: Vec<PublicPeriodeDto>,
}

/// `PUT /stages/periodes/{id}` : dates, libellé, motif et publics (remplacés).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModifierPeriodeStageBody {
    pub version: i32,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub motif: Option<String>,
    pub publics: Vec<PublicPeriodeDto>,
}

/// Filtre de `GET /stages/periodes`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FiltrePeriodesStage {
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    #[serde(default)]
    pub etat: Option<String>,
}

/// Ligne du carnet d'organismes (`GET /entreprises`, route historique) : de quoi choisir un organisme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganismeListeDto {
    pub id: Uuid,
    pub raison_sociale: String,
    #[serde(default)]
    pub siret: Option<String>,
    #[serde(default)]
    pub adresse: String,
}

/// `POST /entreprises` (route historique) : ajouter un organisme au carnet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerOrganismeBody {
    pub raison_sociale: String,
    pub siret: Option<String>,
    pub adresse: Option<String>,
}

// ── Listes fermées (code, libellé), copiées d'`domain-eleve::stage_param` et gardées par un test d'`ent-api` ───

pub const TYPES_ORGANISME: [(&str, &str); 8] = [
    ("entreprise", "Entreprise"),
    ("association", "Association"),
    ("administration", "Administration"),
    ("collectivite", "Collectivité"),
    ("etablissement_scolaire", "Établissement scolaire"),
    ("sante", "Santé"),
    ("etranger", "Étranger"),
    ("autre", "Autre"),
];

pub const ETATS_ORGANISME: [(&str, &str); 5] = [
    ("actif", "Actif"),
    ("a_verifier", "À vérifier"),
    ("ferme", "Fermé"),
    ("deconseille", "Déconseillé"),
    ("interdit", "Interdit"),
];

pub const MOTIFS_ETAT_ORGANISME: [(&str, &str); 5] = [
    ("securite", "Sécurité"),
    ("encadrement_insuffisant", "Encadrement insuffisant"),
    (
        "refus_discriminatoire_signale",
        "Refus discriminatoire signalé",
    ),
    ("non_respect_horaires", "Horaires non respectés"),
    ("autre", "Autre"),
];

pub const ACCORDS_TITULAIRES: [(&str, &str); 2] = [
    ("un", "L'accord d'un seul titulaire suffit"),
    ("tous", "L'accord de tous les titulaires est exigé"),
];

pub const STAGES_FAMILLE: [(&str, &str); 2] = [
    ("autorise_avec_alerte", "Autorisé, avec une alerte"),
    ("interdit", "Interdit"),
];

// ───────────────────────── Dossier de stage (lot ST1 (b)) ─────────────────────────

/// États du dossier gérés à ce stade : le libellé accompagne le code (liste fermée, alignée serveur).
pub const ETATS_STAGE: [(&str, &str); 14] = [
    ("recherche", "En recherche"),
    ("trouve", "Lieu trouvé"),
    ("en_preparation", "En préparation"),
    ("a_valider", "À valider"),
    ("a_corriger", "À corriger"),
    ("a_signer", "À signer"),
    ("signe", "Signé"),
    ("en_cours", "En cours"),
    ("interrompu", "Interrompu"),
    ("rompu", "Rompu"),
    ("termine", "Terminé"),
    ("evalue", "Évalué"),
    ("clos", "Clos"),
    ("annule", "Annulé"),
];

/// Transitions commandées à la main (`POST /stages/dossiers/{id}/transitions`).
pub const TRANSITIONS_STAGE: [(&str, &str); 4] = [
    ("en_preparation", "Commencer la préparation"),
    ("a_valider", "Soumettre pour validation"),
    ("a_corriger", "Renvoyer pour correction"),
    ("annule", "Annuler le stage"),
];

pub const MODES_SUIVI: [(&str, &str); 3] = [
    ("sur_site", "Sur site"),
    ("distance", "À distance"),
    ("mixte", "Mixte"),
];

pub const JOURS_SEMAINE: [(u8, &str); 7] = [
    (1, "Lundi"),
    (2, "Mardi"),
    (3, "Mercredi"),
    (4, "Jeudi"),
    (5, "Vendredi"),
    (6, "Samedi"),
    (7, "Dimanche"),
];

/// Plage d'un jour, en minutes depuis minuit (`0 <= debut_min < fin_min <= 1440`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlageStageDto {
    pub debut_min: u16,
    pub fin_min: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JourTypeDto {
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: u8,
    pub plages: Vec<PlageStageDto>,
}

/// Exception datée : remplace la semaine type ; sans plage, le jour n'est pas travaillé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExceptionHoraireDto {
    pub jour: NaiveDate,
    pub plages: Vec<PlageStageDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HorairesStageDto {
    pub semaine_type: Vec<JourTypeDto>,
    pub exceptions: Vec<ExceptionHoraireDto>,
}

/// Exigence calculée par le serveur (§12.4). `statut` : `attendue`, `remplie`, `bloquante`, `sans_objet`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExigenceStageDto {
    pub code: String,
    pub statut: String,
    pub legale: bool,
}

/// Contrôle réglementaire en défaut (§12.3). `niveau` : `bloquant` ou `alerte`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleStageDto {
    pub code: String,
    pub niveau: String,
    pub premier_jour: Option<NaiveDate>,
    pub nb_jours: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitStageDto {
    pub a: chrono::DateTime<chrono::Utc>,
    pub type_fait: String,
    pub etat_avant: Option<String>,
    pub etat_apres: Option<String>,
    pub motif: Option<String>,
}

/// Ligne de la liste des dossiers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageListeDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub classe: Option<String>,
    pub dispositif_code: String,
    pub periode_id: Option<Uuid>,
    pub organisme: Option<String>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    pub version: i32,
}

/// Le dossier complet : fiche, horaires, activités, exigences et contrôles calculés, journal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub classe: Option<String>,
    pub dispositif_code: String,
    pub periode_id: Option<Uuid>,
    pub periode_libelle: Option<String>,
    pub entreprise_id: Option<Uuid>,
    pub organisme: Option<String>,
    pub site_id: Option<Uuid>,
    pub tuteur_contact_id: Option<Uuid>,
    pub signataire_contact_id: Option<Uuid>,
    pub referent_personne_id: Option<Uuid>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    pub travaux_reglementes: bool,
    pub suivi_mode: Option<String>,
    pub horaires: HorairesStageDto,
    pub activites: Vec<String>,
    pub exigences: Vec<ExigenceStageDto>,
    pub controles: Vec<ControleStageDto>,
    pub soumission_possible: bool,
    pub journal: Vec<FaitStageDto>,
    pub version: i32,
}

/// `POST /stages/dossiers`. Le dispositif se déduit de la période quand elle est donnée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerStageBody {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub periode_id: Option<Uuid>,
    #[serde(default)]
    pub dispositif_code: Option<String>,
    #[serde(default)]
    pub entreprise_id: Option<Uuid>,
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub tuteur_contact_id: Option<Uuid>,
    #[serde(default)]
    pub signataire_contact_id: Option<Uuid>,
    #[serde(default)]
    pub referent_personne_id: Option<Uuid>,
    #[serde(default)]
    pub du: Option<NaiveDate>,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub suivi_mode: Option<String>,
    #[serde(default)]
    pub travaux_reglementes: bool,
}

/// `PUT /stages/dossiers/{id}` : **remplace** la fiche (le champ `None` efface), sous verrou optimiste.
/// L'élève et le dispositif ne changent pas : il faut annuler et recréer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierStageBody {
    pub version: i32,
    pub periode_id: Option<Uuid>,
    pub entreprise_id: Option<Uuid>,
    pub site_id: Option<Uuid>,
    pub tuteur_contact_id: Option<Uuid>,
    pub signataire_contact_id: Option<Uuid>,
    pub referent_personne_id: Option<Uuid>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub suivi_mode: Option<String>,
    pub travaux_reglementes: bool,
}

/// `PUT /stages/dossiers/{id}/horaires` : remplace la semaine type et les exceptions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinirHorairesBody {
    pub version: i32,
    pub semaine_type: Vec<JourTypeDto>,
    pub exceptions: Vec<ExceptionHoraireDto>,
}

/// `PUT /stages/dossiers/{id}/activites` : remplace la liste (ordre conservé).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinirActivitesBody {
    pub version: i32,
    pub activites: Vec<String>,
}

/// `POST /stages/dossiers/{id}/transitions`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionStageBody {
    pub version: i32,
    pub vers: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
}

/// Personnel qui peut être désigné référent d'un stage (`GET /stages/referents`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferentStageDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
}

/// Filtre de `GET /stages/dossiers`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreStagesDossiers {
    #[serde(default)]
    pub periode_id: Option<Uuid>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub etat: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un champ absent n'est pas envoyé : le serveur lit `null` comme « effacer » (double option).
    #[test]
    fn un_champ_absent_n_est_pas_envoye() {
        let vide = serde_json::to_value(ModifierParametresStageBody::default()).unwrap();
        assert_eq!(vide, serde_json::json!({}));
        let efface = ModifierParametresStageBody {
            assurance: Some(None),
            max_stagiaires_referent: Some(Some(8)),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(efface).unwrap(),
            serde_json::json!({ "assurance": null, "max_stagiaires_referent": 8 })
        );
        let org = ModifierOrganismeBody {
            version: 3,
            commune: Some(None),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(org).unwrap(),
            serde_json::json!({ "version": 3, "commune": null })
        );
    }
}

// ───────────────────────── Convention et signatures (lot ST1 (c)) ─────────────────────────

/// `POST /stages/dossiers/{id}/validation` : valide la préconvention, émet la convention et lance les signatures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValiderStageBody {
    pub version: i32,
    /// Chef d'établissement (ou délégataire) qui signe ; absent = premier compte de direction.
    #[serde(default)]
    pub signataire_agent_id: Option<Uuid>,
}

/// Qui peut signer pour l'établissement (`GET /stages/signataires-etablissement`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignataireEtablissementDto {
    pub agent_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignataireConventionDto {
    pub id: Uuid,
    /// `eleve`, `titulaire`, `externe`, `agent`, `etablissement`.
    pub role: String,
    pub libelle: String,
    pub nom: String,
    /// `attendu`, `invite`, `papier_depose`, `signe`, `retire`, `refuse`, `expire`.
    pub etat: String,
    /// Faux quand la signature n'est pas nécessaire (l'accord d'un autre responsable suffit).
    pub requis: bool,
    /// Adresse ou mobile masqué ; `None` = aucun moyen de joindre la personne : signature sur papier.
    #[serde(default)]
    pub contact: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionStageSuiviDto {
    /// `aucune`, `a_signer`, `signee`.
    pub etat: String,
    #[serde(default)]
    pub numero: Option<String>,
    pub signataires: Vec<SignataireConventionDto>,
    /// Vrai si la signature de l'établissement est attendue du compte connecté (passkey).
    #[serde(default)]
    pub je_signe: bool,
}

/// Défi à signer avec la passkey (`POST /stages/dossiers/{id}/convention/signature/defi`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefiSignatureStageDto {
    pub defi_id: Uuid,
    /// Phrase de l'intention signée, affichée avant la passkey.
    pub intention: String,
    /// `RequestChallengeResponse` WebAuthn.
    pub options: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignerEtablissementBody {
    pub defi_id: Uuid,
    pub credential: serde_json::Value,
}

/// `POST /stages/dossiers/{id}/convention/relances` : un signataire précis, ou tous ceux qui n'ont pas signé.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelanceConventionBody {
    #[serde(default)]
    pub signataire_id: Option<Uuid>,
}

/// Compte rendu d'un envoi : combien de courriels sont partis, qui n'a pas d'adresse.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvoisConventionDto {
    pub envoyes: u32,
    pub sans_adresse: Vec<String>,
}

/// `POST /stages/dossiers/{id}/convention/papier` : un scan signé vaut pour les signataires cochés.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PapierConventionBody {
    pub signataires: Vec<Uuid>,
    /// PDF, JPEG ou PNG en base64 (15 Mio au plus).
    pub fichier_base64: String,
}

/// Contrôle d'un scan déposé par un signataire : accepté, ou refusé avec son motif.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlePapierBody {
    pub accepte: bool,
    /// Exigé au refus (3 à 500 caractères).
    #[serde(default)]
    pub motif: Option<String>,
}

/// Une convention qui concerne le compte connecté (élève ou responsable).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaConventionDto {
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `a_signer`, `signee`.
    pub etat: String,
    /// Vrai si la signature de ce compte est encore attendue.
    pub a_signer: bool,
    /// Numéros d'urgence à montrer avec « J'ai un problème » (réglage de l'établissement, STG-333).
    #[serde(default)]
    pub message_urgence: String,
}

/// Page publique d'un lien personnel de signature (`GET /signature-stage/{jeton}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienSignatureDto {
    pub etablissement: String,
    pub eleve: String,
    pub organisme: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub signataire: String,
    pub role: String,
    /// `a_signer`, `apres_les_autres`, `signe`, `papier_recu`, `clos`.
    pub etat: String,
    #[serde(default)]
    pub contact: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeEnvoyeDto {
    pub defi_id: Uuid,
    pub contact: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignerLienBody {
    pub defi_id: Uuid,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PapierLienBody {
    pub fichier_base64: String,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use std::path::PathBuf;

    /// La fixture lue par les applis (Kotlin et Swift) est exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` la réécrit.
    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let corps = serde_json::to_value(vec![
            PeriodeStageDto {
                id: Uuid::from_u128(1),
                annee_id: Uuid::from_u128(2),
                dispositif_code: "stage_observation".into(),
                libelle: "Stage d'observation de 3e".into(),
                du: NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
                au: NaiveDate::from_ymd_opt(2027, 2, 5).unwrap(),
                type_periode: "collective".into(),
                motif: None,
                etat: "publiee".into(),
                publics: vec![PublicPeriodeDto {
                    classe_id: Some(Uuid::from_u128(3)),
                    ..Default::default()
                }],
                version: 2,
            },
            PeriodeStageDto {
                id: Uuid::from_u128(4),
                annee_id: Uuid::from_u128(2),
                dispositif_code: "stage_observation".into(),
                libelle: "Stage individuel de 2de".into(),
                du: NaiveDate::from_ymd_opt(2027, 5, 10).unwrap(),
                au: NaiveDate::from_ymd_opt(2027, 5, 21).unwrap(),
                type_periode: "individuelle".into(),
                motif: Some("Projet d'orientation".into()),
                etat: "brouillon".into(),
                publics: vec![],
                version: 1,
            },
        ])
        .unwrap();
        let attendu =
            serde_json::json!({ "route": "GET /stages/periodes", "statut": 200, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../contrat/mobile/stages_periodes/periodes.json");
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu);
    }
}

// ───────────────────────── Suivi et évaluation pendant le stage (lots ST3 et ST5) ─────────────────────────

/// Signalement pendant un stage. `type_signalement` : `presence_ok`, `absence`, `retard`, `incident` (tuteur),
/// `aide`, `protege` (élève). `protege` n'est lu que du référent et de la direction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalementStageDto {
    pub id: Uuid,
    pub stage_id: Uuid,
    pub type_signalement: String,
    /// `tuteur`, `eleve`, `responsable` ou `referent`.
    pub auteur: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub motif: Option<String>,
    /// `a_traiter` ou `traite`.
    pub etat: String,
    pub traite_note: Option<String>,
}

/// Corps d'un signalement (lien du tuteur, élève ou référent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalerStageBody {
    pub type_signalement: String,
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure: Option<NaiveTime>,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraiterSignalementStageBody {
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NiveauPositionnementDto {
    pub code: String,
    pub libelle: String,
}

/// Une compétence à évaluer, avec l'échelle qui s'y applique pour cet élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneEvaluationStageDto {
    pub element_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub echelle: Vec<NiveauPositionnementDto>,
    pub niveau_tuteur: Option<String>,
    pub niveau_valide: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationStageDto {
    /// `demandee` (au tuteur), `proposee` (par le tuteur), `validee` (par le référent).
    pub etat: String,
    pub lignes: Vec<LigneEvaluationStageDto>,
    pub commentaire_tuteur: Option<String>,
    pub bilan_referent: Option<String>,
}

/// Compétences d'un référentiel publié, proposées au choix du référent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferentielStageDto {
    pub libelle: String,
    pub diplome: bool,
    pub elements: Vec<ElementStageDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementStageDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderEvaluationStageBody {
    pub elements: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NiveauStageBody {
    pub element_id: Uuid,
    pub niveau: String,
}

/// Proposition du tuteur (lien) ou validation du référent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluerStageBody {
    pub niveaux: Vec<NiveauStageBody>,
    #[serde(default)]
    pub commentaire: Option<String>,
}

/// Ce que le référent et l'établissement voient d'un dossier en cours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviStageDto {
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    pub signalements: Vec<SignalementStageDto>,
    pub evaluation: Option<EvaluationStageDto>,
    /// Date du dernier envoi du lien au tuteur, s'il est encore valable.
    pub lien_envoye_le: Option<NaiveDate>,
    pub tuteur_nom: Option<String>,
    pub tuteur_email: Option<String>,
    /// L'appelant peut-il agir (référent ou `stages.preparer`) ?
    pub peut_suivre: bool,
    /// L'appelant peut-il valider l'évaluation (référent ou direction) ?
    pub peut_valider: bool,
}

/// Ce que le tuteur voit par son lien : le strict nécessaire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienTuteurDto {
    pub etablissement: String,
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub referent: Option<String>,
    pub referent_email: Option<String>,
    pub mes_signalements: Vec<SignalementStageDto>,
    pub evaluation: Option<EvaluationStageDto>,
}

/// Un stage que je suis comme référent (ou tous, avec `stages.preparer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSuiviDto {
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    pub a_traiter: u32,
    /// `demandee`, `proposee`, `validee` ou rien.
    pub evaluation: Option<String>,
}

/// STG-304, 305 : ce que la purge des données de stage retire (ou retirerait).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeStagesDto {
    pub liens_tuteur: i64,
    pub contacts: i64,
    pub offres: i64,
}
