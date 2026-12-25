//! Données d'entrée de la DSN mensuelle. Montants en centimes, heures en centièmes, taux en centièmes de pour cent
//! (730 = 7,30 %). Aucun flottant. Ces structures sont remplies par l'adaptateur de RH17b à partir des bulletins validés.

use crate::date::Date;

/// Norme de l'année (RR-30). Le cahier technique de référence est celui de la norme choisie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Norme {
    P26V01,
    P27V01,
}

impl Norme {
    pub fn code(self) -> &'static str {
        match self {
            Norme::P26V01 => "P26V01",
            Norme::P27V01 => "P27V01",
        }
    }
}

/// Code d'envoi : un envoi de test n'a aucun effet auprès des organismes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Envoi {
    Test,
    Reel,
}

/// Nature de la déclaration (§34.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeDeclaration {
    Normale,
    /// Aucun salarié payé dans le mois (CRH-61).
    Neant,
    /// Remplace la DSN de même mois déposée avant l'échéance (R-RH61).
    AnnuleRemplace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logiciel {
    pub nom: String,
    pub editeur: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adresse {
    pub voie: String,
    pub code_postal: String,
    pub localite: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emetteur {
    pub siren: String,
    pub nic: String,
    pub raison_sociale: String,
    pub adresse: Adresse,
    /// Code civilité du contact (`S10.G00.02.001`), fourni par l'appelant : la table des codes reste à vérifier.
    pub contact_civilite: String,
    pub contact_nom: String,
    pub contact_courriel: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Etablissement {
    pub siren: String,
    pub nic_siege: String,
    pub nic: String,
    pub code_activite: String,
    pub adresse: Adresse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CotisationAgregee {
    pub code: String,
    /// Qualifiant d'assiette (`S21.G00.23.002`), selon la table de la norme.
    pub qualifiant_assiette: String,
    pub assiette_centimes: i64,
    pub montant_centimes: i64,
    pub taux_centiemes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bordereau {
    pub debut: Date,
    pub fin: Date,
    pub montant_centimes: i64,
    pub cotisations: Vec<CotisationAgregee>,
}

/// Organisme de protection sociale destinataire d'un versement (URSSAF, retraite complémentaire, prévoyance, mutuelle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organisme {
    pub identifiant: String,
    /// Entité d'affectation des opérations (`S21.G00.20.002` et `S21.G00.22.002`).
    pub entite_affectation: Option<String>,
    pub bic: Option<String>,
    pub iban: Option<String>,
    pub versement_centimes: i64,
    pub bordereaux: Vec<Bordereau>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sexe {
    Homme,
    Femme,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contrat {
    pub numero: String,
    pub debut: Date,
    pub fin_previsionnelle: Option<Date>,
    /// `01` CDI, `02` CDD, `29` convention de stage… selon la table de la norme.
    pub nature: String,
    pub statut_conventionnel: String,
    pub statut_categoriel_retraite: String,
    pub pcs: String,
    pub libelle_emploi: String,
    /// Unité de la quotité : `10` heures par semaine… (table de la norme).
    pub unite_quotite: String,
    pub quotite_reference_centiemes: i64,
    pub quotite_contrat_centiemes: i64,
    /// `10` temps plein, `20` temps partiel… (table de la norme).
    pub modalite_temps: String,
    pub convention_collective: String,
    pub regime_maladie: String,
    pub regime_vieillesse: String,
}

/// Base assujettie d'un contrat (assiette plafonnée, déplafonnée, CSG…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub code: String,
    pub debut: Date,
    pub fin: Date,
    pub montant_centimes: i64,
    pub contrat: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CotisationIndividuelle {
    pub code: String,
    pub organisme: String,
    pub assiette_centimes: i64,
    pub montant_centimes: i64,
    pub taux_centiemes: Option<i64>,
    pub contrat: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remuneration {
    pub debut: Date,
    pub fin: Date,
    pub contrat: String,
    /// `001` rémunération brute non plafonnée, `002` heures rémunérées… (table de la norme).
    pub type_code: String,
    pub montant_centimes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versement {
    pub date: Date,
    pub net_fiscal_centimes: i64,
    pub net_verse_centimes: i64,
    pub remunerations: Vec<Remuneration>,
    /// Prélèvement à la source (`S21.G00.50.006`, `.007`, `.009`).
    pub pas: Option<Pas>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pas {
    pub taux_centiemes: i64,
    /// Type du taux, selon la table de la norme (`99` : indu d'un exercice antérieur, taux et montant nuls).
    pub type_taux: String,
    pub montant_centimes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Individu {
    /// NIR complet (13 caractères et clé) : la clé est contrôlée mais n'est pas écrite dans le fichier.
    pub nir: String,
    pub nom: String,
    pub prenoms: String,
    pub sexe: Sexe,
    pub naissance: Date,
    pub lieu_naissance: String,
    pub adresse: Option<Adresse>,
    pub contrats: Vec<Contrat>,
    pub bases: Vec<Base>,
    pub cotisations: Vec<CotisationIndividuelle>,
    pub versements: Vec<Versement>,
}

/// Une DSN mensuelle, prête à être écrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub logiciel: Logiciel,
    pub norme: Norme,
    pub envoi: Envoi,
    pub emetteur: Emetteur,
    pub type_declaration: TypeDeclaration,
    /// Ordre de la déclaration pour le mois : 0 la première, 1 le premier « annule et remplace »…
    pub ordre: u8,
    pub annee: i32,
    pub mois: u8,
    /// Date de constitution du fichier (`S20.G00.05.007`).
    pub date_constitution: Date,
    /// Champ de la déclaration (`S20.G00.05.008`), fourni par l'appelant : la table des codes reste à vérifier.
    pub champ_declaration: String,
    pub etablissement: Etablissement,
    pub organismes: Vec<Organisme>,
    pub individus: Vec<Individu>,
}

/// Gravité d'une anomalie : une anomalie bloquante interdit le dépôt (R-RH55).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gravite {
    Bloquante,
    NonBloquante,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anomalie {
    pub code: &'static str,
    pub gravite: Gravite,
    /// Rubrique concernée ou `-`. Ne contient jamais de valeur (NIR, montant) : l'anomalie peut être journalisée.
    pub rubrique: String,
    pub ligne: Option<usize>,
    pub message: String,
}

/// Fichier produit. `texte` ne contient que des caractères ISO-8859-1 (sinon anomalie bloquante) : les octets à déposer et
/// l'empreinte sont ceux de `octets`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fichier {
    pub texte: String,
    pub nombre_rubriques: usize,
    pub empreinte: String,
    pub anomalies: Vec<Anomalie>,
}

/// Encodage ISO-8859-1 du fichier. Un caractère hors de cette table (signalé par le contrôle) devient `?`.
pub(crate) fn latin1(texte: &str) -> Vec<u8> {
    texte
        .chars()
        .map(|c| u8::try_from(c).unwrap_or(b'?'))
        .collect()
}

impl Fichier {
    /// Octets du fichier à déposer (ISO-8859-1).
    pub fn octets(&self) -> Vec<u8> {
        latin1(&self.texte)
    }

    pub fn bloquantes(&self) -> usize {
        self.anomalies
            .iter()
            .filter(|a| a.gravite == Gravite::Bloquante)
            .count()
    }

    pub fn non_bloquantes(&self) -> usize {
        self.anomalies.len() - self.bloquantes()
    }

    /// R-RH55 : aucun dépôt avec une anomalie bloquante ; une non bloquante doit avoir une décision motivée de la gestionnaire.
    pub fn deposable(&self, motivees: &[&str]) -> bool {
        self.anomalies
            .iter()
            .all(|a| a.gravite == Gravite::NonBloquante && motivees.contains(&a.code))
    }
}
