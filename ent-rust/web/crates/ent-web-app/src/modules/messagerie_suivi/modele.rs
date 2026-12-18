//! Logique d'écran pure du suivi de la messagerie (socle 16) : messages des familles non traités,
//! plage calme, liens à vérifier. Sans Leptos ni réseau, testée en natif. **Aucune règle métier** :
//! droits et bornes sont décidés par le serveur ; les contrôles d'ici ne sont que de la politesse
//! (champ obligatoire vide, heure hors de la liste proposée).

use chrono::{DateTime, NaiveDate, Utc};
use ent_web_api::{LienAVerifier, ReglagePlageCalme};

use crate::noyau::temps::a_paris;

/// Nombre de fils demandés pour la file des messages non traités.
pub const LIMITE_NON_TRAITES: u32 = 100;

/// Longueur maximale d'un motif de décision (le serveur tronque à 300 caractères).
pub const MOTIF_MAX: usize = 300;

// ───────────────────────────── Non traités ─────────────────────────────

/// Jours entiers écoulés depuis `depuis` (jour de Paris) ; 0 le jour même, jamais négatif.
pub fn jours_attente(depuis: DateTime<Utc>, aujourdhui: NaiveDate) -> i64 {
    (aujourdhui - a_paris(depuis).date()).num_days().max(0)
}

/// « Sans réponse depuis aujourd'hui », « depuis hier », « depuis 4 jours ».
pub fn libelle_attente(jours: i64) -> String {
    match jours {
        0 => "Sans réponse depuis aujourd'hui".to_string(),
        1 => "Sans réponse depuis hier".to_string(),
        n => format!("Sans réponse depuis {n} jours"),
    }
}

/// Au-delà de cette ancienneté, la ligne est signalée (en mots, jamais par la couleur seule).
pub const SEUIL_ANCIEN_JOURS: i64 = 5;

pub fn est_ancien(jours: i64) -> bool {
    jours >= SEUIL_ANCIEN_JOURS
}

pub fn resume_non_traites(n: usize) -> String {
    match n {
        0 => "Aucun message sans réponse".to_string(),
        1 => "1 message sans réponse".to_string(),
        n => format!("{n} messages sans réponse"),
    }
}

// ───────────────────────────── Plage calme ─────────────────────────────

/// Valeurs de départ du défaut national (référentiel du numérique responsable).
pub const DEFAUT_DEBUT: i16 = 20;
pub const DEFAUT_FIN: i16 = 7;

/// Heures proposées pour le début (12 à 23) et la fin (0 à 11), comme les bornes du serveur.
pub fn heures_debut() -> Vec<(String, String)> {
    (12..=23)
        .map(|h| (h.to_string(), format!("{h} h")))
        .collect()
}

pub fn heures_fin() -> Vec<(String, String)> {
    (0..=11)
        .map(|h| (h.to_string(), format!("{h} h")))
        .collect()
}

/// Saisie du formulaire (tout en texte, comme les champs de la page).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaisiePlage {
    pub actif: bool,
    pub debut: String,
    pub fin: String,
    pub weekend: bool,
    pub motif: String,
}

impl SaisiePlage {
    pub fn depuis(r: &ReglagePlageCalme) -> Self {
        Self {
            actif: r.plage_calme,
            debut: r.debut_heure.to_string(),
            fin: r.fin_heure.to_string(),
            weekend: r.weekend,
            motif: r.motif.clone().unwrap_or_default(),
        }
    }
}

/// Le réglage s'écarte-t-il du défaut national en protégeant moins (plage désactivée, plus courte ou
/// sans week-end) ? Le serveur exige alors un motif ; l'écran le dit avant l'envoi.
pub fn est_reduit(actif: bool, debut: i16, fin: i16, weekend: bool) -> bool {
    !actif || debut > DEFAUT_DEBUT || fin < DEFAUT_FIN || !weekend
}

/// Réglage prêt à envoyer, ou le message à afficher dans le formulaire.
pub fn preparer_plage(s: &SaisiePlage) -> Result<ReglagePlageCalme, String> {
    let debut: i16 = s
        .debut
        .trim()
        .parse()
        .ok()
        .filter(|h| (12..=23).contains(h))
        .ok_or("Choisissez une heure de début entre 12 h et 23 h.")?;
    let fin: i16 = s
        .fin
        .trim()
        .parse()
        .ok()
        .filter(|h| (0..=11).contains(h))
        .ok_or("Choisissez une heure de fin entre 0 h et 11 h.")?;
    let motif = s.motif.trim();
    if motif.chars().count() > MOTIF_MAX {
        return Err(format!(
            "Le motif ne peut pas dépasser {MOTIF_MAX} caractères."
        ));
    }
    if est_reduit(s.actif, debut, fin, s.weekend) && motif.is_empty() {
        return Err(
            "Un motif est obligatoire quand la plage calme est désactivée, plus courte que celle recommandée (20 h à 7 h) ou sans week-end."
                .to_string(),
        );
    }
    Ok(ReglagePlageCalme {
        plage_calme: s.actif,
        debut_heure: debut,
        fin_heure: fin,
        weekend: s.weekend,
        motif: (!motif.is_empty()).then(|| motif.to_string()),
    })
}

/// Ce que le réglage fait, en une phrase lisible par la direction.
pub fn phrase_plage(r: &ReglagePlageCalme) -> String {
    if !r.plage_calme {
        return "La plage calme est désactivée : les messages sont remis dès leur envoi, à toute heure.".to_string();
    }
    let week = if r.weekend {
        ", ainsi que du vendredi soir au lundi matin,"
    } else {
        ""
    };
    format!(
        "Les messages écrits entre {} h et {} h{week} sont retenus, puis remis à la fin de la plage. L'auteur peut les annuler avant la remise.",
        r.debut_heure, r.fin_heure
    )
}

// ───────────────────────────── Liens à vérifier ─────────────────────────────

/// Choix de la direction pour un lien.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionLien {
    /// La personne liée n'est pas celle visée par l'interdiction : le lien redevient communicant.
    NonVisee,
    /// La personne liée est bien visée : le lien reste sans communication.
    Visee,
}

impl DecisionLien {
    /// Valeur de `confirmer` attendue par le serveur.
    pub fn confirmer(self) -> bool {
        matches!(self, Self::NonVisee)
    }

    pub fn confirmation(self) -> &'static str {
        match self {
            Self::NonVisee => "Lien rétabli : la personne n'est pas visée par l'interdiction.",
            Self::Visee => "Décision enregistrée : le lien reste sans communication.",
        }
    }
}

/// Motif prêt à envoyer (obligatoire, borné), ou le message à afficher.
pub fn preparer_motif(saisie: &str) -> Result<String, String> {
    let m = saisie.trim();
    if m.is_empty() {
        return Err(
            "Indiquez le motif de votre décision : il est conservé au journal.".to_string(),
        );
    }
    if m.chars().count() > MOTIF_MAX {
        return Err(format!(
            "Le motif ne peut pas dépasser {MOTIF_MAX} caractères."
        ));
    }
    Ok(m.to_string())
}

pub fn resume_liens(n: usize) -> String {
    match n {
        0 => "Aucun lien à vérifier".to_string(),
        1 => "1 lien à vérifier".to_string(),
        n => format!("{n} liens à vérifier"),
    }
}

/// Clé stable d'une ligne de la liste.
pub fn cle_lien(l: &LienAVerifier) -> String {
    format!("{}-{}", l.lien_id, l.interdiction_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use uuid::Uuid;

    fn saisie(actif: bool, debut: &str, fin: &str, weekend: bool, motif: &str) -> SaisiePlage {
        SaisiePlage {
            actif,
            debut: debut.into(),
            fin: fin.into(),
            weekend,
            motif: motif.into(),
        }
    }

    #[test]
    fn attente_en_jours_de_paris() {
        let depuis = Utc.with_ymd_and_hms(2026, 12, 1, 8, 0, 0).unwrap();
        let jour = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(jours_attente(depuis, jour), 5);
        assert_eq!(
            jours_attente(depuis, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
            0
        );
        // Un instant futur ne donne jamais une attente négative.
        assert_eq!(
            jours_attente(depuis, NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()),
            0
        );
        // 23 h 30 UTC le 1er est déjà le 2 à Paris.
        let tard = Utc.with_ymd_and_hms(2026, 12, 1, 23, 30, 0).unwrap();
        assert_eq!(
            jours_attente(tard, NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()),
            0
        );
    }

    #[test]
    fn libelles_d_attente() {
        assert_eq!(libelle_attente(0), "Sans réponse depuis aujourd'hui");
        assert_eq!(libelle_attente(1), "Sans réponse depuis hier");
        assert_eq!(libelle_attente(4), "Sans réponse depuis 4 jours");
        assert!(est_ancien(5) && !est_ancien(4));
        assert_eq!(resume_non_traites(0), "Aucun message sans réponse");
        assert_eq!(resume_non_traites(3), "3 messages sans réponse");
    }

    #[test]
    fn le_defaut_national_n_exige_pas_de_motif() {
        let r = preparer_plage(&saisie(true, "20", "7", true, "")).unwrap();
        assert_eq!((r.debut_heure, r.fin_heure), (20, 7));
        assert!(r.motif.is_none());
        // Une plage plus longue protège davantage : pas de motif.
        assert!(preparer_plage(&saisie(true, "19", "8", true, "")).is_ok());
    }

    #[test]
    fn une_plage_reduite_exige_un_motif() {
        for s in [
            saisie(false, "20", "7", true, ""),
            saisie(true, "21", "7", true, ""),
            saisie(true, "20", "6", true, ""),
            saisie(true, "20", "7", false, ""),
        ] {
            assert!(preparer_plage(&s).unwrap_err().contains("motif"), "{s:?}");
        }
        let r = preparer_plage(&saisie(
            true,
            "21",
            "7",
            true,
            "  Internat : couvre-feu à 21 h ",
        ))
        .unwrap();
        assert_eq!(r.motif.as_deref(), Some("Internat : couvre-feu à 21 h"));
    }

    #[test]
    fn les_heures_hors_bornes_sont_refusees() {
        assert!(preparer_plage(&saisie(true, "11", "7", true, "x")).is_err());
        assert!(preparer_plage(&saisie(true, "24", "7", true, "x")).is_err());
        assert!(preparer_plage(&saisie(true, "20", "12", true, "x")).is_err());
        assert!(preparer_plage(&saisie(true, "vingt", "7", true, "x")).is_err());
        assert_eq!(heures_debut().len(), 12);
        assert_eq!(heures_fin().len(), 12);
    }

    #[test]
    fn motif_trop_long() {
        let long = "a".repeat(MOTIF_MAX + 1);
        assert!(preparer_plage(&saisie(false, "20", "7", true, &long)).is_err());
        assert!(preparer_motif(&long).is_err());
        assert!(preparer_motif("   ").is_err());
        assert_eq!(preparer_motif(" ok ").unwrap(), "ok");
    }

    #[test]
    fn phrases_de_plage() {
        let r = ReglagePlageCalme {
            plage_calme: true,
            debut_heure: 20,
            fin_heure: 7,
            weekend: true,
            motif: None,
        };
        let p = phrase_plage(&r);
        assert!(p.contains("20 h et 7 h") && p.contains("lundi matin") && p.contains("annuler"));
        let off = ReglagePlageCalme {
            plage_calme: false,
            ..r.clone()
        };
        assert!(phrase_plage(&off).contains("désactivée"));
        assert_eq!(SaisiePlage::depuis(&r), saisie(true, "20", "7", true, ""));
    }

    #[test]
    fn decision_de_lien() {
        assert!(DecisionLien::NonVisee.confirmer());
        assert!(!DecisionLien::Visee.confirmer());
        assert!(DecisionLien::Visee
            .confirmation()
            .contains("sans communication"));
        assert_eq!(resume_liens(0), "Aucun lien à vérifier");
        assert_eq!(resume_liens(2), "2 liens à vérifier");
        let l = LienAVerifier {
            lien_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            interdiction_id: Uuid::nil(),
            cree_le: Utc::now(),
        };
        assert!(cle_lien(&l).contains(&Uuid::nil().to_string()));
    }
}
