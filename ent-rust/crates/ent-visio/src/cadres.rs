//! Cadre de chaque contexte (§8.2). Tableau unique : toute règle qui en dépend le lit ici.

use crate::vocab::Contexte;

/// Politique d'une salle selon son contexte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cadre {
    /// Salle d'attente pour tous (sinon : seulement extérieurs, R-VI8, et entrées tardives si `attente_tardive`).
    pub attente_pour_tous: bool,
    /// Salle d'attente pour les entrées après `ATTENTE_TARDIVE_MIN` minutes (S-3301).
    pub attente_tardive: bool,
    /// Des élèves peuvent y entrer.
    pub eleves_admis: bool,
    pub chat_ouvert: bool,
    /// Le chat est conservé avec le compte rendu (réunion seulement, R-VI17).
    pub chat_conservable: bool,
    /// L'enregistrement est possible dans ce contexte (R-VI22), sous réserve des accords (R-VI23).
    pub enregistrement_possible: bool,
    /// Chiffrement de bout en bout demandé quand le client le permet (R-VI33).
    pub e2ee: bool,
    /// Titre neutre partout et aucune IA (R-VI34, boîtes C3).
    pub titre_neutre: bool,
}

/// Minutes après le début au-delà desquelles une entrée passe par la salle d'attente (S-3301).
pub const ATTENTE_TARDIVE_MIN: i64 = 10;

pub fn cadre(c: Contexte) -> Cadre {
    let base = Cadre {
        attente_pour_tous: false,
        attente_tardive: false,
        eleves_admis: false,
        chat_ouvert: false,
        chat_conservable: false,
        enregistrement_possible: false,
        e2ee: false,
        titre_neutre: false,
    };
    match c {
        Contexte::Seance => Cadre {
            attente_tardive: true,
            eleves_admis: true,
            chat_ouvert: true,
            enregistrement_possible: true,
            ..base
        },
        Contexte::Rdv => Cadre {
            attente_pour_tous: true,
            eleves_admis: true,
            chat_ouvert: true,
            e2ee: true,
            ..base
        },
        Contexte::Reunion => Cadre {
            eleves_admis: true,
            chat_ouvert: true,
            chat_conservable: true,
            enregistrement_possible: true,
            ..base
        },
        Contexte::Conseil => Cadre {
            attente_pour_tous: true,
            eleves_admis: true,
            ..base
        },
        Contexte::Instance => Cadre {
            attente_pour_tous: true,
            eleves_admis: true,
            ..base
        },
        // Appel entre personnels : élèves interdits (comme dans Next.js).
        Contexte::Fil => Cadre { e2ee: true, ..base },
        Contexte::Permanence => Cadre {
            attente_pour_tous: true,
            eleves_admis: true,
            e2ee: true,
            titre_neutre: true,
            ..base
        },
        // Salle d'essai personnelle (VIS-252) : une seule personne, rien d'écrit ni d'enregistré.
        Contexte::Essai => Cadre {
            eleves_admis: true,
            ..base
        },
        Contexte::Continuite => Cadre {
            eleves_admis: true,
            ..base
        },
    }
}
