//! Socle 30 (assistant IA) : contrat JSON des routes `/ia/*` d'`ent-api`.
//!
//! Aucun contenu d'échange n'est conservé : la réponse d'une tâche n'existe que dans la réponse HTTP (R-CH10, R-CH14).

use serde::{Deserialize, Serialize};

/// Une tâche de l'assistant telle que la voit le profil de la personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacheEtatDto {
    pub code: String,
    pub avec_modele: bool,
    pub ouverte: bool,
}

/// `GET /ia/etat` : de quoi dessiner le panneau (tout le personnel).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatIaDto {
    pub actif: bool,
    /// La clé du fournisseur est-elle posée dans l'environnement d'exploitation ? (la clé ne sort jamais)
    pub modele_branche: bool,
    /// Mention permanente « vous échangez avec un assistant automatique » (art. 50 du règlement européen).
    pub mention: String,
    pub conservation_jours: u8,
    pub taches: Vec<TacheEtatDto>,
    /// L'établissement exige la prise de connaissance des règles et cette personne ne l'a pas encore faite.
    #[serde(default)]
    pub formation_a_suivre: bool,
}

/// `GET /ia/reglages` : réglages de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesIaDto {
    pub actif: bool,
    pub conservation_jours: u8,
    pub mention_retirable: bool,
    pub formation_obligatoire: bool,
    pub plafond_mensuel_centimes: u32,
    pub quota_personnel_jour: u16,
    pub quota_famille_jour: u16,
    pub quota_eleve_jour: u16,
    #[serde(default)]
    pub budget_jetons_personne_jour: u32,
    #[serde(default)]
    pub observation_automatique: bool,
}

/// `PUT /ia/reglages` : seuls les champs renseignés changent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifReglagesIaBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actif: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conservation_jours: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_retirable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formation_obligatoire: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plafond_mensuel_centimes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_personnel_jour: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_famille_jour: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_eleve_jour: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_jetons_personne_jour: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_automatique: Option<bool>,
}

/// `PUT /ia/taches-ouvertes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuvrirTacheIaBody {
    pub tache: String,
    pub profil: String,
    pub ouverte: bool,
    /// `N1`, `N2` ou `N3` : le niveau ne fait que monter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub niveau_minimal: Option<String>,
}

/// `GET` et `PUT /ia/fournisseur`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FournisseurIaDto {
    pub code: String,
    pub cle_presente: bool,
    pub modele_en_vigueur: Option<String>,
}

/// `PUT /ia/fournisseur`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerFournisseurIaBody {
    pub actif: bool,
    /// Référence du contrat signé avec le fournisseur. Absente : celle déjà enregistrée est gardée.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_contrat: Option<String>,
}

/// `POST /ia/taches/{tache}` : le texte confié à l'assistant (jamais l'historique : le serveur n'en reçoit pas).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandeTacheIaBody {
    #[serde(default)]
    pub texte: String,
    /// Pour `texte.reformuler` : [`INTENTIONS_TEXTE`] (`reformuler` par défaut).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intention: Option<String>,
}

/// Ce que l'on peut demander sur un texte collé : (code, libellé du bouton).
pub const INTENTIONS_TEXTE: &[(&str, &str)] = &[
    ("reformuler", "Reformuler"),
    ("corriger", "Corriger les fautes"),
    ("simplifier", "Simplifier"),
    ("raccourcir", "Raccourcir"),
    ("expliquer", "Expliquer simplement"),
];

/// Une demande écrite dans « Demandez à l'assistant » (compréhension sans modèle).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeComprisBody {
    pub demande: String,
}

/// Ce que l'ENT a compris, sans aucun modèle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComprisDto {
    /// `navigation`, `question`, `commande`, `commande_ecran`, `liste` ou `modele` (rien de reconnu).
    pub genre: String,
    /// Destination, tâche, commande ou critère selon le genre.
    pub code: Option<String>,
    /// Classe citée dans une demande de liste.
    pub classe: Option<String>,
}

/// Réponse d'une tâche.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseTacheIaDto {
    pub tache: String,
    /// `avec_modele` ou `sans_modele`.
    pub mode: String,
    pub texte: String,
    pub mention: String,
    /// Ligne du journal qui trace une réponse du modèle : elle sert au retour « utile / pas utile ».
    #[serde(default)]
    pub journal_id: Option<uuid::Uuid>,
}

/// Longueur maximale du texte confié à l'assistant.
pub const TEXTE_IA_MAX: usize = 4000;

/// `GET /ia/journal` : une ligne du journal de l'IA (jamais de contenu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneJournalIaDto {
    pub id: uuid::Uuid,
    pub acteur_user_id: uuid::Uuid,
    pub profil: String,
    pub tache_code: String,
    pub mode: String,
    pub decision: String,
    pub fournisseur_code: Option<String>,
    pub jetons_entree: Option<i32>,
    pub jetons_sortie: Option<i32>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Un élève marqué « hors IA » (`GET /ia/exclusions`, `ia.parametrer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusionIaDto {
    pub eleve_id: uuid::Uuid,
    pub prenom: String,
    pub nom: String,
    pub classe: Option<String>,
    /// `responsable`, `eleve_majeur` ou `etablissement`.
    pub demandee_par: String,
    pub posee_le: chrono::DateTime<chrono::Utc>,
}

/// Marques ouvertes : les élèves que ce compte peut nommer, et le nombre de ceux dont la fiche protégée lui est cachée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusionsIaDto {
    pub eleves: Vec<ExclusionIaDto>,
    pub proteges: u32,
}

/// Corps de `POST /ia/exclusions/{eleve_id}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExclusionIaBody {
    /// `responsable`, `eleve_majeur` ou `etablissement`.
    pub demandee_par: String,
}

/// Filtres de `GET /ia/journal` : `limite` (200 au plus) et `avant` pour la page suivante.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreJournalIaQuery {
    #[serde(default)]
    pub limite: Option<i64>,
    #[serde(default)]
    pub avant: Option<chrono::DateTime<chrono::Utc>>,
}

/// `POST /ia/conversations` : ouvre une conversation (sur un élève, ou sans).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleConversationIaDto {
    #[serde(default)]
    pub eleve_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub titre: String,
}

/// Une conversation, sans ses messages.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationIaDto {
    pub id: uuid::Uuid,
    pub eleve_id: Option<uuid::Uuid>,
    pub titre: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub maj_le: chrono::DateTime<chrono::Utc>,
    /// Date d'effacement automatique (la conversation disparaît ensuite).
    pub effacer_apres: chrono::DateTime<chrono::Utc>,
}

/// Un message d'une conversation (`auteur` : `personne` ou `assistant`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageIaDto {
    pub rang: i32,
    pub auteur: String,
    pub contenu: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

/// `GET /ia/conversations/{id}` : relue en base, jamais fournie par le client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationCompleteIaDto {
    pub conversation: ConversationIaDto,
    pub messages: Vec<MessageIaDto>,
    pub mention: String,
}

/// `POST /ia/conversations/{id}/messages`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauMessageIaDto {
    pub texte: String,
}

/// `GET|PUT /ia/preferences` : listes fermées (ton : `neutre`, `court`, `detaille` ; langue : code à deux ou trois lettres).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceIaDto {
    pub ton: String,
    pub langue: String,
}

/// Filtre de `GET /ia/conversations`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreConversationsIaQuery {
    #[serde(default)]
    pub limite: Option<i64>,
}

/// `GET /ia/consommation` : mon quota du jour et le plafond du mois de l'établissement (compteurs, jamais de contenu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsommationIaDto {
    pub appels_aujourdhui: i64,
    pub quota_jour: i64,
    pub quota_restant: i64,
    pub jetons_entree_mois: i64,
    pub jetons_sortie_mois: i64,
    /// Estimation prudente (surestimée) ; la facture du fournisseur fait foi.
    pub cout_estime_mois_centimes: u64,
    pub plafond_mensuel_centimes: i64,
}

/// Une fonction de l'assistant dans le tableau des coûts du mois.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneCoutIaDto {
    pub tache_code: String,
    /// Demandes envoyées au modèle (les réponses sans modèle ne coûtent rien et ne sont pas comptées).
    pub demandes: i64,
    pub cout_estime_centimes: u64,
}

/// `GET /ia/consommation/etablissement` : le mois en cours, sans personne ni contenu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoutsIaDto {
    pub lignes: Vec<LigneCoutIaDto>,
    /// Calculé sur le total des jetons : peut être un peu inférieur à la somme des lignes (arrondies au-dessus).
    pub total_estime_centimes: u64,
    pub plafond_mensuel_centimes: i64,
    /// Les chiffres viennent du faux modèle des essais.
    pub simule: bool,
}

/// `POST /ia/retours` : mon retour sur une de mes demandes. Motifs : `inexact`, `incomplet`, `ton`, `inutilisable`, `sensible`, `autre`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourIaBody {
    pub journal_id: uuid::Uuid,
    pub utile: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

/// `GET /ia/retours/synthese` : comptes par tâche, jamais d'identité ni de contenu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseRetoursIaDto {
    pub tache_code: String,
    pub utiles: i64,
    pub pas_utiles: i64,
    pub sensibles: i64,
}

/// `POST /ia/plans` : crée un plan de 2 à 5 commandes du registre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauPlanIaBody {
    pub commandes: Vec<String>,
}

/// Une étape d'un plan (`etat` : `prevue`, `preparee`, `executee`, `abandonnee`, `echec`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapePlanIaDto {
    pub rang: i32,
    pub commande_code: String,
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brouillon_id: Option<uuid::Uuid>,
}

/// `GET /ia/plans/{id}` : un plan relu en base.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanIaDto {
    pub id: uuid::Uuid,
    pub etapes: Vec<EtapePlanIaDto>,
    pub termine: bool,
    pub prochaine: Option<i32>,
}

/// `POST /ia/plans/{id}/etapes/{rang}` : fait avancer une étape (`vers` : `preparee`, `executee`, `abandonnee`, `echec`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapePlanIaBody {
    pub vers: String,
}

/// `GET /ia/file` : une tâche longue de la personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacheFileIaDto {
    pub id: uuid::Uuid,
    pub tache_code: String,
    pub etat: String,
    pub a_notifier: bool,
}

/// Un élément décochable d'un brouillon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementBrouillonIaDto {
    pub rang: i16,
    pub apercu: String,
    pub retenu: bool,
}

/// `GET /ia/brouillons/{id}` : l'aperçu d'un brouillon, **rédigé par le serveur** (jamais par le modèle).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrouillonIaDto {
    pub id: uuid::Uuid,
    pub commande_code: String,
    pub niveau: String,
    pub etat: String,
    pub apercu: String,
    pub expire_le: chrono::DateTime<chrono::Utc>,
    pub elements: Vec<ElementBrouillonIaDto>,
    pub mention: String,
}

/// `POST /ia/brouillons/{id}/confirmer` : `execute` ou `refuse_reverification` (avec le nouvel aperçu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueConfirmationIaDto {
    pub issue: String,
    #[serde(default)]
    pub nouvel_apercu: Option<String>,
}

/// `POST /ia/brouillons/{id}/elements/{rang}/retenir`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetenirElementIaBody {
    pub retenu: bool,
}

/// Demande de rédaction d'un message (tâche `message.preparer`). La consigne est tapée par la personne ; **aucune donnée d'élève n'est
/// jointe**. La cible est soit un fil (réponse), soit un élève (premier message), jamais les deux.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerMessageIaBody {
    pub consigne: String,
    #[serde(default)]
    pub fil_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub eleve_id: Option<uuid::Uuid>,
}

/// Résultat : la carte de confirmation à ouvrir (`/web/assistant/brouillons/<id>`). Rien n'est envoyé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagePrepareIaDto {
    pub brouillon_id: uuid::Uuid,
    pub apercu: String,
    pub mention: String,
}

/// Ouverture d'un incident d'accès à une conversation (CH5b). Motif : liste fermée, aucun texte libre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuvrirIncidentIaBody {
    pub conversation_id: uuid::Uuid,
    pub motif: String,
}

/// Un incident vu par l'administration ou la direction (sans contenu de conversation).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentIaDto {
    pub id: uuid::Uuid,
    pub conversation_id: uuid::Uuid,
    pub motif: String,
    /// `ouvert`, `valide`, `refuse` ou `clos`.
    pub etat: String,
    pub ouvert_par: uuid::Uuid,
    pub ouvert_le: chrono::DateTime<chrono::Utc>,
    pub decide_par: Option<uuid::Uuid>,
    pub decide_le: Option<chrono::DateTime<chrono::Utc>>,
    pub acces_jusqu_au: Option<chrono::DateTime<chrono::Utc>>,
    pub clos_le: Option<chrono::DateTime<chrono::Utc>>,
}

/// Ce que l'auteur d'une conversation voit d'un incident qui la concerne : jamais qui l'a ouvert.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentAuteurIaDto {
    pub id: uuid::Uuid,
    pub conversation_id: uuid::Uuid,
    pub motif: String,
    pub etat: String,
    pub ouvert_le: chrono::DateTime<chrono::Utc>,
    pub acces_jusqu_au: Option<chrono::DateTime<chrono::Utc>>,
}

/// Recherche ou question dans la base documentaire de l'établissement (CH7b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionDocumentIaBody {
    pub question: String,
}

/// Un document publié qui répond à la question : titre et court extrait, jamais le texte entier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDocumentIaDto {
    pub id: uuid::Uuid,
    pub titre: String,
    pub extrait: String,
}

/// Réponse à une question : texte de l'assistant (absent si le modèle n'a pas été appelé) et sources. Sans source, aucune réponse inventée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseDocumentIaDto {
    pub reponse: Option<String>,
    pub sources: Vec<SourceDocumentIaDto>,
    pub mention: String,
}

/// Création d'une entrée de documentation (gestion, droit `ia.parametrer`). Public : `personnels`, `familles`, `eleves` ou `tous`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerDocumentIaBody {
    pub titre: String,
    pub public_vise: String,
    pub texte: String,
    #[serde(default)]
    pub document_source_id: Option<uuid::Uuid>,
}

/// Une entrée vue par la gestion. État : `a_valider`, `validee`, `retiree`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentGereIaDto {
    pub id: uuid::Uuid,
    pub titre: String,
    pub public_vise: String,
    pub etat: String,
    pub cree_par: uuid::Uuid,
    pub cree_le: String,
    pub validee_le: Option<String>,
    pub retiree_le: Option<String>,
}

/// Réponse à une question posée sur les données de l'établissement (`POST /copilote/ask`, calcul sans modèle).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReponseCopiloteDto {
    pub intention: String,
    pub question: String,
    pub reponse: String,
    #[serde(default)]
    pub donnees: serde_json::Value,
    /// Le rôle ne permet pas cette question (réponse HTTP 403, même corps).
    #[serde(default)]
    pub refusee: bool,
    /// Ligne du journal de l'IA, pour `POST /ia/retours`.
    #[serde(default)]
    pub journal_id: Option<uuid::Uuid>,
}

// ─────────── L'IA des métiers (`/ia/metiers`) ───────────

/// Une fonction de l'assistant propre à un domaine, telle qu'elle est ouverte à la personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetierIaDto {
    pub code: String,
    pub domaine: String,
    pub libelle: String,
    pub description: String,
    /// `aucune`, `eleve` ou `boite` : ce que la personne choisit avant de lancer.
    pub cible: String,
    /// Intitulé du texte à saisir ; absent : rien à saisir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saisie: Option<String>,
    /// Le texte est écrit par le modèle (brouillon à relire) ; sinon il est calculé par l'ENT.
    pub avec_modele: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixMetierIaDto {
    pub id: uuid::Uuid,
    pub libelle: String,
}

/// `POST /ia/metiers/{code}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandeMetierIaBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cible: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub texte: String,
}

/// `POST /ia/assiduite/declaration` : la phrase recopiée ou dictée. Elle n'est ni conservée ni envoyée à un modèle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhraseAbsenceIaBody {
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelantIaDto {
    pub id: uuid::Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatAbsenceIaDto {
    pub id: uuid::Uuid,
    pub prenom: String,
    pub nom: String,
    pub classe: Option<String>,
    pub appelants: Vec<AppelantIaDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifIaDto {
    pub code: String,
    pub libelle: String,
}

/// Proposition lue dans la phrase : la personne complète, puis prépare la carte à confirmer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionAbsenceIaDto {
    /// `instruction`, `qualification` ou `motif` : la phrase n'est pas traitée.
    pub refus: Option<String>,
    pub eleves: Vec<CandidatAbsenceIaDto>,
    pub a_choisir: bool,
    pub debut: Option<chrono::NaiveDate>,
    pub fin: Option<chrono::NaiveDate>,
    /// `journee`, `matin` ou `apres_midi`.
    pub moment: String,
    pub motifs: Vec<MotifIaDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametreIaBody {
    pub nom: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<chrono::NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparerBrouillonIaBody {
    pub commande: String,
    pub parametres: Vec<ParametreIaBody>,
}

/// Réponse de `POST /ia/brouillons` : on n'en retient que la carte à ouvrir.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrouillonPrepareIaDto {
    pub id: uuid::Uuid,
}

/// `POST /ia/assiduite/appel` : l'appel dicté, lu contre une feuille. Rien n'est écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DicterAppelIaBody {
    pub appel_id: uuid::Uuid,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarqueDicteeIaDto {
    pub eleve_id: uuid::Uuid,
    pub nom: String,
    /// `absent` ou `retard`.
    pub etat: String,
    pub minutes: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionAppelIaDto {
    pub refus: Option<String>,
    pub marques: Vec<MarqueDicteeIaDto>,
    pub ambigus: Vec<String>,
    pub a_verifier: bool,
    pub tous_presents: bool,
    pub hors_ia: bool,
}

/// `GET /ia/observations` : une fonction en observation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationIaDto {
    pub tache_code: String,
    /// `signalement` (automatique) ou `manuelle`.
    pub origine: String,
    pub depuis: chrono::DateTime<chrono::Utc>,
}

/// `PUT /ia/observations` : met en observation ou rouvre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerObservationIaBody {
    pub tache: String,
    pub observer: bool,
}
