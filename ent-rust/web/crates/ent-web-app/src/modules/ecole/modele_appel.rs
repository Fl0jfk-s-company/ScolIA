//! Appel de l'école (socle 50, E50-1) : logique d'écran pure, testée sans navigateur.
//! Aucune règle métier : statuts, motifs codés, élèves attendus et clôture sont décidés par le serveur.

use chrono::{NaiveTime, Timelike};
use ent_web_api::{AppelEcoleApi, EleveClasseApi, LigneAppelEcoleSaisieApi};
use uuid::Uuid;

/// Statut d'un élève à l'appel (valeurs du contrat serveur).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choix {
    Present,
    Absent,
    Retard,
}

impl Choix {
    pub fn code(self) -> &'static str {
        match self {
            Choix::Present => "present",
            Choix::Absent => "absent",
            Choix::Retard => "retard",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        match c {
            "present" => Some(Choix::Present),
            "absent" => Some(Choix::Absent),
            "retard" => Some(Choix::Retard),
            _ => None,
        }
    }
    pub fn libelle(self) -> &'static str {
        match self {
            Choix::Present => "Présent",
            Choix::Absent => "Absent",
            Choix::Retard => "En retard",
        }
    }
}

/// Motifs d'absence codés (jamais de texte libre sur un enfant).
pub const MOTIFS: [(&str, &str); 7] = [
    ("inconnu", "Motif non connu"),
    ("maladie", "Maladie"),
    ("rdv_medical", "Rendez-vous médical"),
    ("famille", "Raison familiale"),
    ("transport", "Transport"),
    ("intemperies", "Intempéries"),
    ("autre", "Autre"),
];

/// Motifs de réouverture d'un appel clôturé : la liste codée du serveur.
pub const MOTIFS_REOUVERTURE: [(&str, &str); 4] = [
    ("erreur_saisie", "Erreur de saisie"),
    ("information_tardive", "Information arrivée après coup"),
    ("demande_famille", "Demande de la famille"),
    ("autre", "Autre"),
];

pub fn libelle_motif(code: &str) -> &'static str {
    MOTIFS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Motif non connu")
}

/// Demi-journée proposée selon l'heure : le matin avant 12 h, l'après-midi ensuite.
pub fn demi_journee_par_defaut(heure: NaiveTime) -> &'static str {
    if heure.hour() < 12 {
        "matin"
    } else {
        "apres_midi"
    }
}

pub fn libelle_demi_journee(code: &str) -> &'static str {
    match code {
        "matin" => "Matin",
        "apres_midi" => "Après-midi",
        _ => "Demi-journée",
    }
}

/// Saisie locale d'un élève avant envoi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saisie {
    pub eleve_id: Uuid,
    pub choix: Option<Choix>,
    /// « HH:MM », seulement pour un retard.
    pub heure: String,
    pub motif: String,
}

/// Saisies initiales : une par élève attendu, préremplies avec les lignes déjà enregistrées.
pub fn saisies_depuis(appel: &AppelEcoleApi) -> Vec<Saisie> {
    appel
        .attendus
        .iter()
        .map(|id| {
            let ligne = appel.lignes.iter().find(|l| l.eleve_id == *id);
            Saisie {
                eleve_id: *id,
                choix: ligne.and_then(|l| Choix::depuis_code(&l.statut)),
                heure: ligne
                    .and_then(|l| l.heure_arrivee)
                    .map(|h| h.format("%H:%M").to_string())
                    .unwrap_or_default(),
                motif: ligne
                    .map(|l| l.motif.clone())
                    .unwrap_or_else(|| "inconnu".to_string()),
            }
        })
        .collect()
}

/// Nom affiché d'un élève attendu : « NOM Prénom » d'après la fiche de la classe.
pub fn nom_eleve(eleves: &[EleveClasseApi], id: Uuid) -> String {
    eleves
        .iter()
        .find(|e| e.id == id)
        .map(|e| format!("{} {}", e.nom.to_uppercase(), e.prenom))
        .unwrap_or_else(|| "Élève de la classe".to_string())
}

/// Heure « HH:MM » (ou « HH:MM:SS ») saisie par l'enseignant.
pub fn lire_heure(s: &str) -> Option<NaiveTime> {
    let s = s.trim();
    NaiveTime::parse_from_str(s, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(s, "%H:%M:%S"))
        .ok()
}

/// Nombre d'élèves sans statut.
pub fn sans_statut(saisies: &[Saisie]) -> usize {
    saisies.iter().filter(|s| s.choix.is_none()).count()
}

/// Lignes à envoyer : celles qui ont un statut. Un retard sans heure valable est refusé ici pour
/// donner un message clair ; le serveur revérifie tout.
pub fn lignes_a_envoyer(
    saisies: &[Saisie],
    noms: impl Fn(Uuid) -> String,
) -> Result<Vec<LigneAppelEcoleSaisieApi>, String> {
    let mut v = Vec::new();
    for s in saisies {
        let Some(choix) = s.choix else { continue };
        let (heure, motif) = match choix {
            Choix::Present => (None, None),
            Choix::Absent => (None, Some(s.motif.clone())),
            Choix::Retard => {
                let h = lire_heure(&s.heure).ok_or_else(|| {
                    format!("{} : indiquez l'heure d'arrivée (HH:MM).", noms(s.eleve_id))
                })?;
                (Some(h), None)
            }
        };
        v.push(LigneAppelEcoleSaisieApi {
            eleve_id: s.eleve_id,
            statut: choix.code().to_string(),
            heure_arrivee: heure,
            motif,
        });
    }
    Ok(v)
}

/// « 3 absents, 1 retard, 24 présents, 2 à pointer ».
pub fn resume(saisies: &[Saisie]) -> String {
    let n = |c: Choix| saisies.iter().filter(|s| s.choix == Some(c)).count();
    let (p, a, r, x) = (
        n(Choix::Present),
        n(Choix::Absent),
        n(Choix::Retard),
        sans_statut(saisies),
    );
    format!(
        "{p} présent{}, {a} absent{}, {r} en retard, {x} à pointer",
        if p > 1 { "s" } else { "" },
        if a > 1 { "s" } else { "" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::LigneAppelEcoleApi;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn appel() -> AppelEcoleApi {
        AppelEcoleApi {
            id: id(9),
            classe_id: id(8),
            jour: chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
            demi_journee: "matin".into(),
            cloture: false,
            lignes: vec![
                LigneAppelEcoleApi {
                    eleve_id: id(1),
                    statut: "absent".into(),
                    heure_arrivee: None,
                    motif: "maladie".into(),
                },
                LigneAppelEcoleApi {
                    eleve_id: id(2),
                    statut: "retard".into(),
                    heure_arrivee: NaiveTime::from_hms_opt(8, 45, 0),
                    motif: "inconnu".into(),
                },
            ],
            attendus: vec![id(1), id(2), id(3)],
            en_sortie: Vec::new(),
            departs: Vec::new(),
        }
    }

    #[test]
    fn demi_journee_selon_l_heure() {
        assert_eq!(
            demi_journee_par_defaut(NaiveTime::from_hms_opt(8, 30, 0).unwrap()),
            "matin"
        );
        assert_eq!(
            demi_journee_par_defaut(NaiveTime::from_hms_opt(12, 0, 0).unwrap()),
            "apres_midi"
        );
    }

    #[test]
    fn saisies_preremplies() {
        let s = saisies_depuis(&appel());
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].choix, Some(Choix::Absent));
        assert_eq!(s[0].motif, "maladie");
        assert_eq!(s[1].heure, "08:45");
        assert_eq!(s[2].choix, None);
        assert_eq!(sans_statut(&s), 1);
    }

    #[test]
    fn lignes_envoyees_et_refus_du_retard_sans_heure() {
        let mut s = saisies_depuis(&appel());
        let l = lignes_a_envoyer(&s, |_| "x".into()).unwrap();
        assert_eq!(l.len(), 2, "l'élève sans statut n'est pas envoyé");
        assert_eq!(l[0].motif.as_deref(), Some("maladie"));
        assert!(l[1].motif.is_none() && l[1].heure_arrivee.is_some());
        s[1].heure = "huit heures".into();
        let e = lignes_a_envoyer(&s, |_| "DUPONT Léa".into()).unwrap_err();
        assert!(e.contains("DUPONT Léa"));
        s[1].choix = Some(Choix::Present);
        let l = lignes_a_envoyer(&s, |_| String::new()).unwrap();
        assert!(l[1].heure_arrivee.is_none() && l[1].motif.is_none());
    }

    #[test]
    fn libelles() {
        assert_eq!(Choix::depuis_code("retard"), Some(Choix::Retard));
        assert_eq!(Choix::depuis_code("?"), None);
        assert_eq!(libelle_motif("rdv_medical"), "Rendez-vous médical");
        assert_eq!(libelle_motif("zzz"), "Motif non connu");
        assert_eq!(libelle_demi_journee("apres_midi"), "Après-midi");
        assert_eq!(
            resume(&saisies_depuis(&appel())),
            "0 présent, 1 absent, 1 en retard, 1 à pointer"
        );
        assert_eq!(lire_heure(" 8:05 "), NaiveTime::from_hms_opt(8, 5, 0));
    }
}
