//! Socle 47 (pilotage) : types JSON des routes `/pilotage/*` (lots PI1 à PI4). Aucune valeur de cellule masquée n'y figure : `numerateur`,
//! `denominateur`, `effectif_base` et `taux` valent `null` dès que la diffusion n'est pas `publiable` (R-PI4, R-PI5).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IndicateurDto {
    pub code: String,
    pub domaine: String,
    pub libelle: String,
    pub sensibilite: String,
    pub unite: String,
    pub periode_min: String,
    pub k: i64,
    pub complement: bool,
    pub axes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParametrerIndicateurBody {
    pub masque: bool,
    pub k: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OuvrirPeriodeBody {
    pub annee_id: Uuid,
    /// `jour`, `semaine`, `mois`, `trimestre`, `periode_evaluation` ou `annee` : jamais un intervalle libre.
    pub nature: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PeriodeDto {
    pub id: Uuid,
}

/// Une période existante (lecture, droit `pilotage.lire`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PeriodeLueDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    /// `jour`, `semaine`, `mois`, `trimestre`, `periode_evaluation` ou `annee`.
    pub nature: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecalculerBody {
    pub code: String,
    pub periode_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CalculDto {
    pub calcul_id: Uuid,
}

/// Une cellule rendue par la porte unique.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ValeurDto {
    pub modalite_id: Option<Uuid>,
    pub modalite_libelle: Option<String>,
    /// `publiable`, `masque_primaire`, `masque_secondaire`, `sans_objet` ou `incomplet`.
    pub diffusion: String,
    pub numerateur: Option<f64>,
    pub denominateur: Option<f64>,
    pub effectif_base: Option<i64>,
    /// Taux prêt à afficher (« ≈ 12 % »), pour les indicateurs de part.
    pub taux: Option<String>,
    pub fiabilite_pct: Option<i16>,
    /// Date du calcul (R-PI7).
    pub calcule_le: DateTime<Utc>,
}

/// La valeur d'ensemble d'une période, pour l'évolution d'un indicateur (IND-116).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PointSerieDto {
    pub debut: chrono::NaiveDate,
    pub fin: chrono::NaiveDate,
    pub valeur: ValeurDto,
}

/// « Ma classe » : une mesure par élève, pour la classe et pour le niveau ; rien sous cinq élèves.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LigneCompareeDto {
    pub libelle: String,
    pub classe: Option<f64>,
    pub niveau: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaClassePilotageDto {
    pub classe_id: Uuid,
    pub classe: String,
    pub niveau: String,
    pub effectif: usize,
    pub effectif_niveau: usize,
    pub periode: Option<String>,
    pub assiduite: Vec<LigneCompareeDto>,
    pub resultats: Vec<LigneCompareeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ValeursDto {
    pub code: String,
    pub periode_id: Uuid,
    pub valeurs: Vec<ValeurDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ComparaisonDto {
    pub code: String,
    pub periode_id: Uuid,
    pub actuelle: Vec<ValeurDto>,
    /// `null` : la période équivalente de l'an dernier n'a pas été calculée (jamais un zéro inventé).
    pub periode_precedente_id: Option<Uuid>,
    pub precedente: Vec<ValeurDto>,
    #[serde(default)]
    pub externe: Vec<ValeurExterneDto>,
    #[serde(default)]
    pub mention: Option<String>,
}

/// Chiffre de l'an dernier repris de l'ancien logiciel (« source externe »).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ValeurExterneDto {
    pub modalite_id: Option<Uuid>,
    pub cellule: String,
    pub valeur: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TuileDto {
    pub code: String,
    pub libelle: String,
    pub largeur: i16,
    pub epinglee: bool,
    #[serde(default)]
    pub mention: Option<String>,
    /// `null` : indisponible (masqué, absent ou pas encore calculé), jamais un zéro.
    pub valeurs: Option<Vec<ValeurDto>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableauDto {
    pub profil: String,
    pub modele_etablissement: bool,
    pub periode_id: Uuid,
    pub tuiles: Vec<TuileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DefinirModeleBody {
    pub tuiles: Vec<TuileModeleBody>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TuileModeleBody {
    pub code: String,
    pub largeur: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EpingleBody {
    pub code: String,
}

/// Réglage d'un indicateur (`GET /pilotage/parametrage`) : masqués compris.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReglageIndicateurDto {
    pub code: String,
    pub domaine: String,
    pub libelle: String,
    /// Seuil de départ de l'indicateur : l'établissement peut le relever, jamais l'abaisser.
    pub k_defaut: i64,
    pub k: i64,
    pub masque: bool,
}

/// Composition en vigueur d'un profil (`GET /pilotage/modeles/{profil}`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModeleDto {
    pub profil: String,
    pub modele_etablissement: bool,
    pub tuiles: Vec<TuileModeleBody>,
}

/// Commentaire de contexte d'une période (IND : « grève », « épidémie »…).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CommentaireDto {
    pub id: Uuid,
    /// `null` : le commentaire porte sur toute la période.
    pub indicateur_code: Option<String>,
    pub texte: String,
    pub auteur: String,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CommenterBody {
    pub periode_id: Uuid,
    pub indicateur_code: Option<String>,
    pub texte: String,
}

/// Trace d'un export (jamais les valeurs).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportTraceDto {
    pub indicateur_code: String,
    pub periode: String,
    pub auteur: String,
    pub date: String,
    #[serde(default)]
    pub destinataire: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VigieDto {
    pub indicateur_code: String,
    /// « au_dessus » ou « en_dessous ».
    pub sens: String,
    pub seuil: f64,
    pub active: bool,
    /// « seuil » (défaut), « ecart_3_ans » (le seuil est l'écart toléré à la moyenne) ou « trois_periodes ».
    #[serde(default = "regle_seuil")]
    pub regle: String,
}

fn regle_seuil() -> String {
    "seuil".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlerteVigieDto {
    pub id: Uuid,
    pub indicateur_code: String,
    pub sens: String,
    pub seuil: f64,
    pub valeur: f64,
    /// « ouverte », « accusee » ou « close ».
    pub etat: String,
    pub commentaire: Option<String>,
    pub periode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SuivreAlerteBody {
    pub etat: String,
    pub commentaire: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ObjectifDto {
    pub id: Uuid,
    pub intitule: String,
    pub axe: String,
    pub responsable: String,
    pub indicateur_code: String,
    pub valeur_depart: Option<f64>,
    pub cible: f64,
    pub echeance: NaiveDate,
    pub statut: String,
    pub version: i32,
    pub adopte_le: Option<NaiveDate>,
    pub instance_reference: Option<String>,
    /// Valeur sur la période demandée ; `null` si non calculée ou masquée.
    pub valeur_actuelle: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixerObjectifBody {
    pub intitule: String,
    pub axe: String,
    pub responsable: String,
    pub indicateur_code: String,
    pub valeur_depart: Option<f64>,
    pub cible: f64,
    pub echeance: NaiveDate,
    /// Version à remplacer (révision).
    pub precedent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatutObjectifBody {
    /// « adopte », « atteint » ou « abandonne ».
    pub statut: String,
    pub adopte_le: Option<NaiveDate>,
    /// Référence de la délibération, ou motif d'abandon.
    pub texte: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImporterConcordanceBody {
    /// « charlemagne », « siecle_bee » ou « autre ».
    pub source: String,
    pub periode_id: Uuid,
    /// Lignes « indicateur ; cellule ; valeur ».
    pub texte: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LotConcordanceDto {
    pub id: Uuid,
    pub source: String,
    pub periode: String,
    pub date: String,
    pub total: i64,
    pub identiques: i64,
    pub a_expliquer: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EcartConcordanceDto {
    pub id: Uuid,
    pub indicateur_code: String,
    pub cellule: String,
    pub valeur_source: f64,
    /// `null` : pas de valeur ScolIA diffusable pour cette cellule.
    pub valeur_scolia: Option<f64>,
    pub cause: Option<String>,
    pub commentaire: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExpliquerEcartBody {
    pub cause: String,
    pub commentaire: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RapportDto {
    pub id: Uuid,
    pub trame: String,
    pub titre: String,
    /// « brouillon » ou « fige ».
    pub etat: String,
    pub instance_libelle: Option<String>,
    pub seance_le: Option<NaiveDate>,
    pub reference_deliberation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SectionRapportDto {
    pub id: Uuid,
    pub titre: String,
    pub texte: String,
    pub indicateur_code: Option<String>,
    /// (cellule, valeur affichée).
    pub chiffres: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RapportDetailDto {
    pub rapport: RapportDto,
    pub sections: Vec<SectionRapportDto>,
    /// (date, texte).
    pub errata: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CreerRapportBody {
    pub trame: String,
    pub periode_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SectionBody {
    /// `null` : nouvelle section.
    pub id: Option<Uuid>,
    pub titre: String,
    pub texte: String,
    pub indicateur_code: Option<String>,
    pub retirer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SuiteRapportBody {
    pub instance_libelle: Option<String>,
    pub seance_le: Option<NaiveDate>,
    pub reference_deliberation: Option<String>,
    pub erratum: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CampagneDto {
    pub id: Uuid,
    pub modele: String,
    pub libelle: String,
    pub echeance: NaiveDate,
    pub etat: String,
    pub version: i32,
    pub transmise_le: Option<NaiveDate>,
    pub canal: Option<String>,
    #[serde(default)]
    pub date_reference: Option<NaiveDate>,
    #[serde(default)]
    pub entres_apres: i64,
    #[serde(default)]
    pub sortis_apres: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LigneEnqueteDto {
    pub id: Uuid,
    pub rubrique: String,
    pub valeur: Option<String>,
    /// « calcul » (non modifiable) ou « saisie ».
    pub source: String,
    pub explication: Option<String>,
    #[serde(default)]
    pub precedent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OuvrirCampagneBody {
    pub modele: String,
    pub periode_id: Uuid,
    pub echeance: NaiveDate,
    pub precedent_id: Option<Uuid>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SaisirLigneBody {
    pub ligne_id: Option<Uuid>,
    pub rubrique: Option<String>,
    pub valeur: Option<String>,
    pub explication: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EtapeCampagneBody {
    /// « soumettre », « valider », « renvoyer », « transmettre » ou « clore ».
    pub etape: String,
    pub date: Option<NaiveDate>,
    pub texte: Option<String>,
}

/// « Mon activité » : la sienne seulement, sur l'année scolaire et le mois en cours.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MonActiviteDto {
    pub appels_annee: i64,
    pub appels_mois: i64,
    pub cahier_annee: i64,
    pub cahier_mois: i64,
    pub notes_annee: i64,
    pub notes_mois: i64,
}

/// Indicateur collectif d'activité des personnels (R-PI21) : désactivé tant que les personnels ne sont pas informés.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActiviteIndicateurDto {
    pub code: String,
    pub libelle: String,
    pub actif: bool,
    pub attestations: Vec<AttestationActiviteDto>,
    /// Natures d'attestation encore exigées avant d'activer.
    pub manque: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AttestationActiviteDto {
    pub id: Uuid,
    pub nature: String,
    pub date_acte: NaiveDate,
    pub instance_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AttesterActiviteBody {
    pub nature: String,
    pub date_acte: NaiveDate,
    pub instance: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActiverActiviteBody {
    pub actif: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LigneActiviteDto {
    pub libelle: String,
    /// Moins de trois personnes : aucune valeur.
    pub masque: bool,
    pub valeur: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChiffrePublieDto {
    pub indicateur_code: String,
    pub libelle: String,
    pub valeur: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublicationDto {
    pub id: Uuid,
    pub titre: String,
    pub presentation: String,
    pub publiee_le: String,
    pub periode: String,
    pub chiffres: Vec<ChiffrePublieDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublierBody {
    pub periode_id: Uuid,
    pub titre: String,
    pub presentation: String,
    pub codes: Vec<String>,
    pub confirme: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DestinataireDto {
    pub id: Uuid,
    pub libelle: String,
    pub base_legale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DestinataireSaisie {
    pub libelle: String,
    pub base_legale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignalementDto {
    pub id: Uuid,
    pub indicateur_code: String,
    pub motif: String,
    pub date: String,
    pub reponse: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignalementSaisie {
    pub indicateur_code: String,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReponseSignalement {
    pub reponse: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConsultationDto {
    pub auteur: String,
    pub intention: String,
    pub refusee: bool,
    pub date: String,
}
