//! Politique de décision, **sans base de données** : une personne peut-elle lancer une tâche, avec ou sans modèle ? Le service de `ent-db`
//! charge l'état (réglage, ouvertures, compteurs) et les droits de la personne, puis appelle [`decider`]. Refus par défaut.
//!
//! Ordre des contrôles (le premier qui refuse l'emporte) :
//! 1. **coupe-circuit** : l'IA de l'établissement est coupée (`actif = false`, valeur par défaut) → tout est refusé, rien n'est effacé ;
//! 2. droit d'usage `ia.utiliser` ;
//! 3. profil prévu par la tâche, puis ouverture par l'établissement pour ce profil ;
//! 4. **tous** les droits D-017 des capacités de la tâche (l'assistant n'a jamais plus de droits que la personne) ;
//! 5. mode : une tâche sans modèle est toujours servie ; avec modèle, plafond mensuel, quota du jour ou fournisseur absent → repli
//!    déterministe si la tâche en a un, sinon refus. Le déterministe continue quand le modèle est coupé (cœur §12).

use crate::tache::Tache;
use crate::vocab::{NiveauConfirmation, Profil};
use ent_auth::Action;

/// Réglage de l'établissement tel que le lit `ent_ia_reglage` ; valeurs par défaut de la migration 2600 (IA désactivée).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reglage {
    pub actif: bool,
    pub conservation_jours: u8,
    pub mention_retirable: bool,
    pub formation_obligatoire: bool,
    pub plafond_mensuel_centimes: u32,
    pub quota_personnel_jour: u16,
    pub quota_famille_jour: u16,
    pub quota_eleve_jour: u16,
    /// Jetons (demande et réponse) qu'une personne peut consommer par jour ; 0 : pas de limite (AST-285).
    pub budget_jetons_personne_jour: u32,
    /// Un contenu sensible signalé met la fonction en observation tout seul (AST-209).
    pub observation_automatique: bool,
}

impl Default for Reglage {
    fn default() -> Self {
        Self {
            actif: false,
            conservation_jours: 30,
            mention_retirable: true,
            formation_obligatoire: true,
            plafond_mensuel_centimes: 5000,
            quota_personnel_jour: 60,
            quota_famille_jour: 20,
            quota_eleve_jour: 15,
            budget_jetons_personne_jour: 200_000,
            observation_automatique: true,
        }
    }
}

impl Reglage {
    /// Quota quotidien de demandes avec modèle pour un profil.
    pub fn quota_jour(&self, profil: Profil) -> u16 {
        match profil {
            Profil::Personnel => self.quota_personnel_jour,
            Profil::Responsable => self.quota_famille_jour,
            Profil::EleveMajeur | Profil::EleveMineur => self.quota_eleve_jour,
        }
    }
}

/// Une ligne de `ent_ia_tache_ouverte`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ouverture {
    pub tache_code: String,
    pub profil: Profil,
    pub ouverte: bool,
    pub niveau_minimal: Option<NiveauConfirmation>,
}

/// Ce que le service a lu et compté avant de décider.
#[derive(Debug, Clone)]
pub struct Etat<'a> {
    pub reglage: &'a Reglage,
    pub ouvertures: &'a [Ouverture],
    /// Le plafond mensuel de l'établissement est atteint (coupe-circuit du modèle seulement).
    pub plafond_atteint: bool,
    /// La personne a épuisé son quota du jour avec modèle.
    pub quota_atteint: bool,
    /// Un fournisseur est en vigueur pour la classe de la tâche (lu dans `ent_ia_fournisseur_autorise`).
    pub fournisseur_disponible: bool,
}

/// La personne qui demande : son profil actif et les droits que le moteur D-017 lui reconnaît **à cet instant**.
#[derive(Debug, Clone, Copy)]
pub struct Acteur<'a> {
    pub profil: Profil,
    pub droits: &'a [Action],
}

impl Acteur<'_> {
    pub fn a(&self, droit: Action) -> bool {
        self.droits.contains(&droit)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    AvecModele,
    SansModele,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub mode: Mode,
    /// Niveau de confirmation minimal imposé par l'établissement (monter seulement).
    pub plancher: Option<NiveauConfirmation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// Coupe-circuit ou IA jamais activée.
    IaDesactivee,
    DroitAbsent(Action),
    ProfilNonPrevu,
    TacheFermee,
    /// Formation obligatoire non suivie (AST-226), exigée avant tout usage du modèle.
    FormationRequise,
    /// Modèle indisponible (plafond, quota ou fournisseur) pour une tâche sans repli.
    ModeleIndisponible,
}

/// Ouverture par défaut (cœur §17) : les tâches **sans modèle** sont ouvertes au personnel dès que l'IA est active ; toute autre
/// ouverture (rédaction, résumé, familles, élèves) est explicite, profil par profil.
pub fn decider(etat: &Etat<'_>, acteur: &Acteur<'_>, tache: &Tache) -> Result<Decision, Refus> {
    if !etat.reglage.actif {
        return Err(Refus::IaDesactivee);
    }
    if !acteur.a(Action::IaUtiliser) {
        return Err(Refus::DroitAbsent(Action::IaUtiliser));
    }
    if !tache.profils.contains(&acteur.profil) {
        return Err(Refus::ProfilNonPrevu);
    }
    let ligne = etat
        .ouvertures
        .iter()
        .find(|o| o.tache_code == tache.code && o.profil == acteur.profil);
    // Ouverture par défaut : voir ci-dessus.
    let ouverte_par_defaut = !tache.avec_modele && acteur.profil == Profil::Personnel;
    let est_ouverte = ligne.map_or(ouverte_par_defaut, |o| o.ouverte);
    if !est_ouverte {
        return Err(Refus::TacheFermee);
    }
    for droit in tache.droits_requis() {
        if !acteur.a(droit) {
            return Err(Refus::DroitAbsent(droit));
        }
    }
    let plancher = ligne.and_then(|o| o.niveau_minimal);
    let mode = if !tache.avec_modele {
        Mode::SansModele
    } else if etat.plafond_atteint || etat.quota_atteint || !etat.fournisseur_disponible {
        if tache.degradable {
            Mode::SansModele
        } else {
            return Err(Refus::ModeleIndisponible);
        }
    } else {
        Mode::AvecModele
    };
    Ok(Decision { mode, plancher })
}

/// Coût estimé en centimes d'euro pour un volume de jetons. **Estimation prudente** (surestimée) : 1 centime pour 10 000 jetons, entrée et
/// sortie confondues, arrondi au centime supérieur. Sert au plafond mensuel ; la facture du fournisseur fait foi.
pub fn cout_estime_centimes(jetons_entree: u64, jetons_sortie: u64) -> u64 {
    jetons_entree.saturating_add(jetons_sortie).div_ceil(10_000)
}

#[cfg(test)]
mod tests_cout {
    use super::cout_estime_centimes;

    #[test]
    fn cout_arrondi_au_centime_superieur() {
        assert_eq!(cout_estime_centimes(0, 0), 0);
        assert_eq!(cout_estime_centimes(1, 0), 1);
        assert_eq!(cout_estime_centimes(5_000, 5_000), 1);
        assert_eq!(cout_estime_centimes(5_000, 5_001), 2);
        assert_eq!(
            cout_estime_centimes(u64::MAX, u64::MAX),
            u64::MAX.div_ceil(10_000)
        );
    }
}
