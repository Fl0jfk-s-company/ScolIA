//! Plans à étapes (CH6b) : domaine **pur**, sans base ni réseau.
//!
//! Un plan enchaîne 2 à 5 commandes du registre. Règles (R-CH17) : **une commande par carte** ; l'étape suivante n'est **préparée qu'après
//! l'exécution de la précédente**, sur l'état réel (jamais toutes d'avance sur un état supposé) ; abandonner ou échouer une étape
//! abandonne celles qui la suivent. Aucune étape ne s'exécute d'elle-même : l'exécution reste la confirmation de la personne (CH3b).

use crate::vocab::Genre;

pub const ETAPES_MIN: usize = 2;
pub const ETAPES_MAX: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatEtape {
    Prevue,
    Preparee,
    Executee,
    Abandonnee,
    Echec,
}

impl EtatEtape {
    pub fn code(self) -> &'static str {
        match self {
            Self::Prevue => "prevue",
            Self::Preparee => "preparee",
            Self::Executee => "executee",
            Self::Abandonnee => "abandonnee",
            Self::Echec => "echec",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        Some(match c {
            "prevue" => Self::Prevue,
            "preparee" => Self::Preparee,
            "executee" => Self::Executee,
            "abandonnee" => Self::Abandonnee,
            "echec" => Self::Echec,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurPlan {
    NombreDEtapes,
    CommandeInconnue(String),
    PasUneCommande(String),
    EtapeInexistante,
    TransitionRefusee,
    EtapePrecedenteNonExecutee,
}

/// Valide la liste des commandes d'un plan : 2 à 5, toutes des **commandes** du registre.
pub fn valider_commandes(commandes: &[&str]) -> Result<(), ErreurPlan> {
    if !(ETAPES_MIN..=ETAPES_MAX).contains(&commandes.len()) {
        return Err(ErreurPlan::NombreDEtapes);
    }
    for c in commandes {
        match crate::registre::capacite(c) {
            None => return Err(ErreurPlan::CommandeInconnue((*c).to_string())),
            Some(cap) if cap.genre != Genre::Commande => {
                return Err(ErreurPlan::PasUneCommande((*c).to_string()))
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Nouvel état de l'étape de rang `rang` (à partir de 1) après l'événement demandé, étant donné les états de toutes les étapes.
/// Renvoie la liste complète des nouveaux états (les étapes suivantes peuvent être abandonnées en cascade).
pub fn appliquer(
    etats: &[EtatEtape],
    rang: usize,
    vers: EtatEtape,
) -> Result<Vec<EtatEtape>, ErreurPlan> {
    if rang == 0 || rang > etats.len() {
        return Err(ErreurPlan::EtapeInexistante);
    }
    let i = rang - 1;
    let courant = etats[i];
    let licite = matches!(
        (courant, vers),
        (EtatEtape::Prevue, EtatEtape::Preparee)
            | (EtatEtape::Prevue, EtatEtape::Abandonnee)
            | (EtatEtape::Preparee, EtatEtape::Executee)
            | (EtatEtape::Preparee, EtatEtape::Abandonnee)
            | (EtatEtape::Preparee, EtatEtape::Echec)
    );
    if !licite {
        return Err(ErreurPlan::TransitionRefusee);
    }
    // Préparer : toutes les étapes précédentes doivent être exécutées (état réel, pas supposé).
    if vers == EtatEtape::Preparee && etats[..i].iter().any(|e| *e != EtatEtape::Executee) {
        return Err(ErreurPlan::EtapePrecedenteNonExecutee);
    }
    let mut n = etats.to_vec();
    n[i] = vers;
    if matches!(vers, EtatEtape::Abandonnee | EtatEtape::Echec) {
        for e in n.iter_mut().skip(i + 1) {
            if matches!(*e, EtatEtape::Prevue | EtatEtape::Preparee) {
                *e = EtatEtape::Abandonnee;
            }
        }
    }
    Ok(n)
}

/// Rang (à partir de 1) de la prochaine étape à préparer, s'il y en a une.
pub fn prochaine(etats: &[EtatEtape]) -> Option<usize> {
    let i = etats.iter().position(|e| *e != EtatEtape::Executee)?;
    (etats[i] == EtatEtape::Prevue).then_some(i + 1)
}

/// Le plan est terminé : toutes exécutées, ou plus rien à faire (abandon, échec).
pub fn termine(etats: &[EtatEtape]) -> bool {
    etats.iter().all(|e| {
        matches!(
            e,
            EtatEtape::Executee | EtatEtape::Abandonnee | EtatEtape::Echec
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use EtatEtape::*;

    #[test]
    fn deux_a_cinq_commandes_du_registre() {
        assert_eq!(valider_commandes(&[]), Err(ErreurPlan::NombreDEtapes));
        assert_eq!(valider_commandes(&["x"]), Err(ErreurPlan::NombreDEtapes));
        let cmd = crate::registre::REGISTRE
            .iter()
            .find(|c| c.genre == Genre::Commande);
        if let Some(c) = cmd {
            assert!(valider_commandes(&[c.id, c.id]).is_ok());
            assert_eq!(
                valider_commandes(&[c.id; 6]),
                Err(ErreurPlan::NombreDEtapes)
            );
        }
        assert!(matches!(
            valider_commandes(&["inconnue.a", "inconnue.b"]),
            Err(ErreurPlan::CommandeInconnue(_))
        ));
        let lecture = crate::registre::REGISTRE
            .iter()
            .find(|c| c.genre == Genre::Lecture)
            .unwrap();
        assert!(matches!(
            valider_commandes(&[lecture.id, lecture.id]),
            Err(ErreurPlan::PasUneCommande(_))
        ));
    }

    #[test]
    fn la_suivante_se_prepare_apres_la_precedente() {
        let e = [Prevue, Prevue, Prevue];
        assert_eq!(prochaine(&e), Some(1));
        assert_eq!(
            appliquer(&e, 2, Preparee),
            Err(ErreurPlan::EtapePrecedenteNonExecutee)
        );
        let e = appliquer(&e, 1, Preparee).unwrap();
        assert_eq!(
            appliquer(&e, 2, Preparee),
            Err(ErreurPlan::EtapePrecedenteNonExecutee)
        );
        assert_eq!(prochaine(&e), None);
        let e = appliquer(&e, 1, Executee).unwrap();
        assert_eq!(prochaine(&e), Some(2));
        let e = appliquer(&e, 2, Preparee).unwrap();
        let e = appliquer(&e, 2, Executee).unwrap();
        let e = appliquer(&e, 3, Preparee).unwrap();
        let e = appliquer(&e, 3, Executee).unwrap();
        assert!(termine(&e));
    }

    #[test]
    fn abandon_ou_echec_abandonne_la_suite() {
        let e = appliquer(&[Prevue, Prevue, Prevue], 1, Abandonnee).unwrap();
        assert_eq!(e, vec![Abandonnee, Abandonnee, Abandonnee]);
        assert!(termine(&e));
        let e = appliquer(&[Executee, Preparee, Prevue], 2, Echec).unwrap();
        assert_eq!(e, vec![Executee, Echec, Abandonnee]);
        assert!(termine(&e));
    }

    #[test]
    fn transitions_illicites_et_rangs() {
        assert_eq!(
            appliquer(&[Executee, Prevue], 1, Preparee),
            Err(ErreurPlan::TransitionRefusee)
        );
        assert_eq!(
            appliquer(&[Prevue, Prevue], 0, Preparee),
            Err(ErreurPlan::EtapeInexistante)
        );
        assert_eq!(
            appliquer(&[Prevue, Prevue], 3, Preparee),
            Err(ErreurPlan::EtapeInexistante)
        );
        assert_eq!(
            appliquer(&[Prevue, Prevue], 1, Executee),
            Err(ErreurPlan::TransitionRefusee)
        );
        assert_eq!(EtatEtape::depuis_code("executee"), Some(Executee));
        assert_eq!(EtatEtape::depuis_code("x"), None);
    }
}
