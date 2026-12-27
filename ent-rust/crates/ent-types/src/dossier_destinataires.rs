//! Socle 4, lot A11 (§8.12, ADM-60) : « qui recevra » et « appeler la famille » ; lot A10 : import d'identifiants
//! par fichier. Le serveur calcule tout (règles, droits, interdictions) ; ces types transportent.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un responsable, retenu ou non, avec la règle qui l'explique. Une coordonnée `None` est absente, refusée par
/// les préférences de la personne, ou fermée au lecteur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinataireApercuDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub lien: String,
    pub retenu: bool,
    pub raison: String,
    pub email: Option<String>,
    pub telephone: Option<String>,
    /// `courriel`, `sms`, `ent` (compte).
    pub canaux: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuDestinatairesDto {
    /// `information`, `bulletin` ou `vie_scolaire`.
    pub nature: String,
    pub regle: String,
    pub destinataires: Vec<DestinataireApercuDto>,
    /// Retenus sans e-mail ni téléphone utilisable : prévoir le courrier papier.
    pub sans_coordonnee: u32,
}

/// Une personne à appeler, à son rang.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactOrdonneDto {
    pub rang: u32,
    /// `foyer_du_jour`, `titulaire`, `autre_responsable` ou `contact_urgence`.
    pub groupe: String,
    pub personne_id: Uuid,
    pub nom: String,
    pub relation: String,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
    /// Langue préférée (code), si ce n'est pas le français.
    pub langue: Option<String>,
    /// Ce qu'il faut savoir avant d'appeler (interprète, pas d'appel vocal, numéro fermé au lecteur…).
    pub mentions: Vec<String>,
    /// Plages de joignabilité déclarées. Elles ne bloquent jamais une urgence.
    pub plages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcarteDto {
    pub nom: String,
    pub raison: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoignablesDto {
    /// `urgence` ou `absence`.
    pub motif: String,
    pub date: NaiveDate,
    pub eleve_majeur: bool,
    /// Faux : aucune résidence connue, l'ordre ne tient pas compte du foyer du jour.
    pub foyer_du_jour_connu: bool,
    pub contacts: Vec<ContactOrdonneDto>,
    /// Personnes à ne pas appeler ; vide pour qui n'a pas à les connaître.
    pub a_ne_pas_appeler: Vec<EcarteDto>,
    /// Les droits du lecteur ne couvrent pas les responsables.
    pub responsables_fermes: bool,
    /// Les droits du lecteur ne couvrent pas les contacts d'urgence.
    pub contacts_urgence_fermes: bool,
}

/// Fichier CSV (`;`) : `type;id;nom;prenom;date_naissance;email;systeme;valeur`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportIdentifiantsBody {
    pub contenu: String,
    /// Obligatoire pour appliquer : celle de l'aperçu relu par la personne.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empreinte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneImportIdentifiantDto {
    pub ligne: u32,
    /// `ajouter`, `remplacer`, `deja` ou `erreur`.
    pub statut: String,
    /// Personne ou élève reconnu (ou ce que le fichier désignait).
    pub cible: String,
    pub systeme: String,
    pub valeur: String,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuImportIdentifiantsDto {
    pub empreinte: String,
    pub lignes: Vec<LigneImportIdentifiantDto>,
    pub a_ajouter: u32,
    pub a_remplacer: u32,
    pub deja: u32,
    pub erreurs: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatImportIdentifiantsDto {
    pub ajoutes: u32,
    pub remplaces: u32,
    /// Lignes en erreur ou déjà présentes : rien n'a été écrit pour elles.
    pub ignorees: u32,
}
