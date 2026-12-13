//! Une capacité : opération nommée, déclarée par un socle, que l'IA (et, par ricochet, la palette de commandes et les automatisations)
//! peut appeler (IA_COEUR §4.3, fiches §5.1 et §5.2). Le registre est statique et validé par [`valider`].

use crate::vocab::{Genre, NiveauConfirmation, PorteeCible, Reversibilite, Sensibilite};
use ent_auth::Action;
use std::collections::HashSet;

/// Longueur maximale de la description lue par le modèle (§5.1 : ≤ 300 caractères).
pub const DESCRIPTION_MAX: usize = 300;

#[derive(Debug, Clone, Copy)]
pub struct Capacite {
    /// Identifiant stable (« eleve.scolarite.lire », « ELV-19.proposition.decider » pour une commande : l'identifiant métier existant).
    pub id: &'static str,
    pub genre: Genre,
    /// Socle propriétaire.
    pub socle: u8,
    /// Droits D-017, **tous** requis. Vide interdit.
    pub droits: &'static [Action],
    pub portee: PorteeCible,
    pub sensibilite: Sensibilite,
    /// La vue contient du texte saisi par des tiers (encadré comme non fiable).
    pub donnees_non_fiables: bool,
    /// Lignes ou entités renvoyées au plus (lecture) ou touchées au plus (commande).
    pub volume_max: u32,
    /// Commandes seulement : niveau fixé par le socle.
    pub confirmation: Option<NiveauConfirmation>,
    /// Commandes seulement.
    pub reversibilite: Option<Reversibilite>,
    /// Commandes seulement : la commande sait dire, sans rien écrire, ce qu'elle ferait. **Obligatoire.**
    pub simulation: bool,
    /// Ouverte à l'IA ? Une commande peut rester réservée à l'écran : aucune tâche ne l'appelle alors.
    pub ouverte_ia: bool,
    /// Ce que le modèle lit pour choisir, en français, factuel.
    pub description_modele: &'static str,
}

/// Une règle de garde enfreinte par une capacité.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    IdentifiantInvalide(&'static str),
    IdentifiantEnDouble(&'static str),
    /// Aucune capacité sans droit (IA_COEUR §5.4).
    SansDroit(&'static str),
    DescriptionInvalide(&'static str),
    VolumeNul(&'static str),
    /// Une commande sans simulation est refusée par le registre.
    CommandeSansSimulation(&'static str),
    CommandeSansConfirmation(&'static str),
    CommandeSansReversibilite(&'static str),
    /// Une lecture ne porte ni niveau de confirmation, ni réversibilité, ni simulation.
    LectureAvecChampsDeCommande(&'static str),
    /// Une commande touche au plus 50 éléments décochables (§26.2, `ent_brouillon_element`) : au-delà, elle se découpe.
    CommandeTropVolumineuse(&'static str),
    /// Un secret (C4) n'est jamais exposé à l'IA.
    SecretOuvertALIa(&'static str),
    /// Du C3 exige `ia.donnees_sensibles` parmi les droits.
    SensibleSansDroitDedie(&'static str),
    /// Une commande qui touche du C3 reste réservée à l'écran : elle n'est jamais ouverte à l'IA.
    CommandeSensibleOuverte(&'static str),
}

fn identifiant_valide(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id.split('.').all(|seg| {
            !seg.is_empty()
                && seg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        && id.contains('.')
}

impl Capacite {
    /// Violations de cette capacité, sans le contrôle des doublons (voir [`valider`]).
    pub fn violations(&self) -> Vec<Violation> {
        let id = self.id;
        let mut v = Vec::new();
        if !identifiant_valide(id) {
            v.push(Violation::IdentifiantInvalide(id));
        }
        if self.droits.is_empty() {
            v.push(Violation::SansDroit(id));
        }
        let d = self.description_modele.trim();
        if d.is_empty() || d.chars().count() > DESCRIPTION_MAX {
            v.push(Violation::DescriptionInvalide(id));
        }
        if self.volume_max == 0 {
            v.push(Violation::VolumeNul(id));
        }
        match self.genre {
            Genre::Lecture => {
                if self.confirmation.is_some() || self.reversibilite.is_some() || self.simulation {
                    v.push(Violation::LectureAvecChampsDeCommande(id));
                }
            }
            Genre::Commande => {
                if !self.simulation {
                    v.push(Violation::CommandeSansSimulation(id));
                }
                if self.confirmation.is_none() {
                    v.push(Violation::CommandeSansConfirmation(id));
                }
                if self.reversibilite.is_none() {
                    v.push(Violation::CommandeSansReversibilite(id));
                }
                if self.volume_max > 50 {
                    v.push(Violation::CommandeTropVolumineuse(id));
                }
                if self.ouverte_ia && self.sensibilite >= Sensibilite::C3 {
                    v.push(Violation::CommandeSensibleOuverte(id));
                }
            }
        }
        // Un secret n'est jamais servi, même à une lecture fermée : il n'a pas à figurer au registre.
        if self.sensibilite == Sensibilite::C4 {
            v.push(Violation::SecretOuvertALIa(id));
        }
        if self.sensibilite == Sensibilite::C3 && !self.droits.contains(&Action::IaDonneesSensibles)
        {
            v.push(Violation::SensibleSansDroitDedie(id));
        }
        v
    }
}

/// Contrôle un jeu de capacités : chaque capacité et l'unicité des identifiants. `Ok(())` si aucune règle n'est enfreinte.
pub fn valider(capacites: &[Capacite]) -> Result<(), Vec<Violation>> {
    let mut v = Vec::new();
    let mut vus = HashSet::new();
    for c in capacites {
        if !vus.insert(c.id) {
            v.push(Violation::IdentifiantEnDouble(c.id));
        }
        v.extend(c.violations());
    }
    if v.is_empty() {
        Ok(())
    } else {
        Err(v)
    }
}
