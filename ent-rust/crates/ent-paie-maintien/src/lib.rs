//! Maintien de salaire pendant un arrêt de travail (socle 49, lot RH13a ; `docs/socles/49_PAIE.md` §34.3, R-RH53).
//!
//! **Aucune valeur réglementaire dans le code** : franchise, taux et durées par palier d'ancienneté viennent d'une `Regle` lue dans le
//! référentiel de RH11 (CCN EPNL et loi, avec leur source et leur date). Ce crate ne contient que le mécanisme : il compte les jours
//! d'arrêt un à un, applique la franchise, consomme les jours indemnisables par palier (plein tarif puis tarif réduit), déduit les IJSS
//! perçues par l'employeur (subrogation) et rend la retenue d'absence, le maintien et le complément.
//!
//! Fonction pure sur des entiers : montants en centimes, taux en points de base (10 000 = 100 %), jours entiers. Le mécanisme est
//! rejouable ; **la justesse juridique des paliers est à valider** (K-RH10, Q-RH5), pas celle du code.

/// Palier d'ancienneté : à partir de `anciennete_mini_mois`, `jours_plein` jours au taux plein puis `jours_reduit` au taux réduit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palier {
    pub anciennete_mini_mois: u32,
    pub jours_plein: u32,
    pub jours_reduit: u32,
}

/// Règle de maintien lue dans le référentiel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regle {
    /// Jours d'arrêt (depuis son début) qui ne donnent lieu à aucun maintien.
    pub franchise_jours: u32,
    pub taux_plein_bp: i64,
    pub taux_reduit_bp: i64,
    pub paliers: Vec<Palier>,
}

/// L'arrêt vu du mois calculé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arret {
    /// Jours d'absence dans le mois (calendaires ou ouvrés, au choix de la règle d'appel : même unité que la franchise et les paliers).
    pub jours_dans_le_mois: u32,
    /// Jours d'arrêt écoulés depuis son début, avant le premier jour du mois.
    pub jours_ecoules_avant: u32,
    /// Jours déjà indemnisés par l'employeur sur la période de référence (12 mois glissants) avant le mois.
    pub jours_indemnises_avant: u32,
    pub anciennete_mois: u32,
    /// Salaire brut du jour de référence (déjà ramené à la journée par l'appelant).
    pub salaire_jour_centimes: i64,
    /// IJSS journalières perçues par l'employeur (subrogation) ; 0 sans subrogation.
    pub ijss_jour_centimes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Maintien {
    pub jours_franchise: u32,
    pub jours_plein: u32,
    pub jours_reduit: u32,
    pub jours_non_maintenus: u32,
    /// Retenue d'absence : tous les jours d'arrêt du mois au salaire du jour (montant positif à retrancher du brut).
    pub retenue_centimes: i64,
    /// Maintien brut dû par l'employeur pour les jours maintenus.
    pub maintien_centimes: i64,
    /// IJSS perçues pour les jours maintenus, à déduire du maintien.
    pub ijss_deduites_centimes: i64,
    /// Complément à verser : maintien moins IJSS, jamais négatif.
    pub complement_centimes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erreur {
    TauxHorsBornes,
    MontantNegatif,
    PaliersNonTries,
    JoursImpossibles,
}

/// Arrondi au centime, demi vers l'extérieur, de `montant * bp / 10 000`.
fn prorata(montant: i64, bp: i64) -> i64 {
    let n = i128::from(montant) * i128::from(bp);
    let q = n / 10_000;
    let r = n % 10_000;
    let q = if r.abs() * 2 >= 10_000 {
        q + n.signum()
    } else {
        q
    };
    q as i64
}

fn palier_de(regle: &Regle, anciennete: u32) -> Option<Palier> {
    regle
        .paliers
        .iter()
        .copied()
        .filter(|p| p.anciennete_mini_mois <= anciennete)
        .max_by_key(|p| p.anciennete_mini_mois)
}

pub fn calculer(regle: &Regle, a: &Arret) -> Result<Maintien, Erreur> {
    if !(0..=10_000).contains(&regle.taux_plein_bp) || !(0..=10_000).contains(&regle.taux_reduit_bp)
    {
        return Err(Erreur::TauxHorsBornes);
    }
    if a.salaire_jour_centimes < 0 || a.ijss_jour_centimes < 0 {
        return Err(Erreur::MontantNegatif);
    }
    if regle
        .paliers
        .windows(2)
        .any(|w| w[0].anciennete_mini_mois >= w[1].anciennete_mini_mois)
    {
        return Err(Erreur::PaliersNonTries);
    }
    if a.jours_dans_le_mois > 366 {
        return Err(Erreur::JoursImpossibles);
    }
    let palier = palier_de(regle, a.anciennete_mois);
    let (plein_max, reduit_max) = palier.map_or((0, 0), |p| {
        (u64::from(p.jours_plein), u64::from(p.jours_reduit))
    });
    let mut m = Maintien::default();
    let mut indemnises = u64::from(a.jours_indemnises_avant);
    for i in 1..=a.jours_dans_le_mois {
        let rang = u64::from(a.jours_ecoules_avant) + u64::from(i);
        if rang <= u64::from(regle.franchise_jours) {
            m.jours_franchise += 1;
            continue;
        }
        indemnises += 1;
        if indemnises <= plein_max {
            m.jours_plein += 1;
        } else if indemnises <= plein_max + reduit_max {
            m.jours_reduit += 1;
        } else {
            // le décompte ne progresse plus au-delà des paliers : un jour non maintenu ne consomme rien
            indemnises -= 1;
            m.jours_non_maintenus += 1;
        }
    }
    m.retenue_centimes = a
        .salaire_jour_centimes
        .saturating_mul(i64::from(a.jours_dans_le_mois));
    let plein = prorata(a.salaire_jour_centimes, regle.taux_plein_bp)
        .saturating_mul(i64::from(m.jours_plein));
    let reduit = prorata(a.salaire_jour_centimes, regle.taux_reduit_bp)
        .saturating_mul(i64::from(m.jours_reduit));
    m.maintien_centimes = plein.saturating_add(reduit);
    m.ijss_deduites_centimes = a
        .ijss_jour_centimes
        .saturating_mul(i64::from(m.jours_plein + m.jours_reduit));
    m.complement_centimes = (m.maintien_centimes - m.ijss_deduites_centimes).max(0);
    Ok(m)
}
