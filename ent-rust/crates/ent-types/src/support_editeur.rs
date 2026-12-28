//! Socle 28, lot MS8 : support de l'éditeur. L'établissement ouvre des demandes et décide seul de l'accès à ses données : demandé,
//! accordé pour quatre heures au plus, en lecture, par domaine, révocable à tout instant, tracé et visible des familles.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc, Weekday};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CATEGORIES: [(&str, &str); 6] = [
    ("panne", "Quelque chose ne marche pas"),
    ("usage", "Comment faire ?"),
    ("donnees", "Une donnée est fausse"),
    ("compte", "Comptes et connexion"),
    ("facture", "Contrat et facture"),
    ("autre", "Autre"),
];

/// `(code, libellé, réponse promise en heures ouvrées)` (S-566). Une journée ouvrée compte dix heures.
pub const GRAVITES: [(&str, &str, i64); 3] = [
    ("bloquant", "Bloquant : le travail est arrêté", 4),
    ("genant", "Gênant : on peut continuer", 20),
    ("question", "Question", 50),
];

pub const ETATS_DEMANDE: [(&str, &str); 5] = [
    ("ouverte", "Ouverte"),
    ("prise", "Prise en charge"),
    ("attente", "Attend votre réponse"),
    ("resolue", "Résolue"),
    ("close", "Close"),
];

/// Domaines ouverts au support. La santé et le suivi psychologique et social n'y sont pas et n'y seront jamais.
pub const DOMAINES_SUPPORT: [(&str, &str); 5] = [
    ("comptes", "Comptes et connexions"),
    ("structure", "Classes et élèves inscrits"),
    ("absences", "Appel et absences"),
    ("notes", "Évaluations (sans les notes)"),
    ("facturation", "Factures (sans les coordonnées bancaires)"),
];

fn libelle(t: &'static [(&'static str, &'static str)], code: &str) -> &'static str {
    t.iter().find(|x| x.0 == code).map_or("Autre", |x| x.1)
}

pub fn libelle_categorie(c: &str) -> &'static str {
    libelle(&CATEGORIES, c)
}
pub fn libelle_etat_demande(c: &str) -> &'static str {
    libelle(&ETATS_DEMANDE, c)
}
pub fn libelle_domaine_support(c: &str) -> &'static str {
    libelle(&DOMAINES_SUPPORT, c)
}
pub fn libelle_gravite(c: &str) -> &'static str {
    GRAVITES
        .iter()
        .find(|x| x.0 == c)
        .map_or("Question", |x| x.1)
}

/// Échéance en heures ouvrées : du lundi au vendredi, de 8 h à 18 h, heure de l'établissement.
pub fn echeance_ouvree(depart: NaiveDateTime, heures: i64) -> NaiveDateTime {
    let (matin, soir) = (
        NaiveTime::from_hms_opt(8, 0, 0).unwrap_or_default(),
        NaiveTime::from_hms_opt(18, 0, 0).unwrap_or_default(),
    );
    let mut t = depart;
    let mut reste = Duration::hours(heures.max(0));
    loop {
        let week_end = matches!(t.weekday(), Weekday::Sat | Weekday::Sun);
        if week_end || t.time() >= soir {
            t = (t.date() + Duration::days(1)).and_time(matin);
            continue;
        }
        if t.time() < matin {
            t = t.date().and_time(matin);
        }
        let dispo = t.date().and_time(soir) - t;
        if reste <= dispo {
            return t + reste;
        }
        reste -= dispo;
        t = t.date().and_time(soir);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OuvrirDemande {
    pub categorie: String,
    pub gravite: String,
    pub objet: String,
    pub texte: String,
    #[serde(default)]
    pub ecran_code: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EcrireDemande {
    pub texte: String,
}

/// `close` ou `ouverte` (rouvrir).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangerDemande {
    pub etat: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemandeSupport {
    pub id: Uuid,
    pub numero: i32,
    pub categorie: String,
    pub gravite: String,
    pub objet: String,
    pub etat: String,
    pub ouverte_par: String,
    pub prise_par: Option<String>,
    pub echeance_le: DateTime<Utc>,
    /// Vrai : l'échéance est passée sans prise en charge.
    pub en_retard: bool,
    pub cree_le: DateTime<Utc>,
    pub messages: Vec<MessageSupport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageSupport {
    pub auteur: String,
    /// Vrai : écrit par l'équipe ScolIA.
    pub editeur: bool,
    pub texte: String,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutorisationSupport {
    pub id: Uuid,
    pub demande_numero: i32,
    pub demande_objet: String,
    /// Personne de l'équipe ScolIA, nominative.
    pub intervenant: String,
    pub motif: String,
    pub domaines: Vec<String>,
    pub duree_minutes: i16,
    pub noms_visibles: bool,
    /// Limite à une classe ou à un élève, en clair.
    pub sujet: Option<String>,
    /// `demandee`, `accordee`, `terminee`, `refusee` ou `revoquee`.
    pub etat: String,
    pub demandee_le: DateTime<Utc>,
    pub decidee_par: Option<String>,
    pub decidee_le: Option<DateTime<Utc>>,
    pub fin_le: Option<DateTime<Utc>>,
    /// Ce qui a été ouvert : le rapport de l'intervention.
    pub consultations: Vec<ConsultationSupport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConsultationSupport {
    pub domaine: String,
    pub lignes: i32,
    pub noms_visibles: bool,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeciderAutorisation {
    pub accorder: bool,
    /// Mot de passe, ou preuve par passkey : exigé pour accorder, jamais pour refuser.
    #[serde(default)]
    pub mot_de_passe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UrgenceSupport {
    pub intervenant: String,
    pub motif: String,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntervenantSupport {
    pub nom: String,
    /// `operateur` (exploitation) ou `support`.
    pub fonction: String,
    pub confidentialite_le: NaiveDate,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SupportVue {
    pub demandes: Vec<DemandeSupport>,
    pub autorisations: Vec<AutorisationSupport>,
    pub urgences: Vec<UrgenceSupport>,
    /// Personnes de l'équipe ScolIA habilitées, toutes engagées à la confidentialité.
    pub intervenants: Vec<IntervenantSupport>,
    pub mois: Vec<MoisSupport>,
    pub peut_autoriser: bool,
}

/// Rapport mensuel (MSE-262).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MoisSupport {
    pub mois: NaiveDate,
    pub demandes: i64,
    pub autorisations: i64,
    pub consultations: i64,
    pub urgences: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn echeance_saute_la_nuit_et_le_week_end() {
        // Lundi 7 décembre 2026.
        assert_eq!(
            echeance_ouvree(t("2026-12-07 09:00"), 4),
            t("2026-12-07 13:00")
        );
        assert_eq!(
            echeance_ouvree(t("2026-12-07 16:00"), 4),
            t("2026-12-08 10:00")
        );
        assert_eq!(
            echeance_ouvree(t("2026-12-11 17:00"), 4),
            t("2026-12-14 11:00")
        );
        assert_eq!(
            echeance_ouvree(t("2026-12-12 23:00"), 4),
            t("2026-12-14 12:00")
        );
        assert_eq!(
            echeance_ouvree(t("2026-12-07 05:00"), 20),
            t("2026-12-08 18:00")
        );
    }

    #[test]
    fn la_sante_n_est_pas_un_domaine_du_support() {
        assert!(DOMAINES_SUPPORT
            .iter()
            .all(|d| !d.0.contains("sante") && !d.0.contains("psy")));
    }
}
