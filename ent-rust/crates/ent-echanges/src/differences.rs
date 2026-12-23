//! Différence à trois voies (§6.6, R-X8) — table de vérité pure.
//!
//! Trois valeurs, comparées par **empreinte** (jamais par valeur) : B ce que la source disait la
//! dernière fois (`ent_ech_valeur_source`), L ce que ScolIA contient (port du domaine), E ce que la
//! source dit maintenant. La table décide la **classe** et l'**action** ; elle n'écrit rien.

/// Valeur d'un champ, réduite à son empreinte (calculée par `memoire_source::empreinte_champ`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Val {
    Vide,
    Valeur(String),
}

/// Ce que la source dit maintenant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entrant {
    /// L'entité n'est plus dans le fichier.
    Absente,
    Champ(Val),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Classe {
    Nouveau,
    DejaAligne,
    EcartInitial,
    Inchange,
    SourceModifiee,
    CorrectionLocaleMaintenue,
    Convergence,
    Conflit,
    Disparu,
    /// La source a vidé un champ que l'établissement avait : toujours en revue humaine.
    SourceVidee,
}

/// Ce que fait le moteur de la différence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Rien à proposer ni à noter.
    Rien,
    /// Rien à proposer ; mémoriser B := E (la source et ScolIA sont d'accord).
    Memoriser,
    /// Proposition au domaine ; peut s'appliquer seule si, et seulement si, la règle le permet.
    ProposerAutoPossible,
    /// Proposition au domaine, décision humaine obligatoire.
    ProposerHumain,
    /// Rien n'est proposé ; un écart persistant est ouvert (« corrigez dans la source »).
    OuvrirEcart,
    /// La source a rejoint la correction locale : clore l'écart persistant.
    ClorEcart,
    /// Arbitrage humain obligatoire, jamais automatique.
    Arbitrage,
    /// Entité disparue du fichier : jamais d'effacement ; signaler ou proposer une sortie (R-X10).
    Signaler,
}

/// Classe une différence (table du §6.6).
pub fn classer(b: Option<&Val>, l: &Val, e: &Entrant) -> (Classe, Action) {
    use Action::*;
    use Classe::*;
    let e = match e {
        Entrant::Absente => return (Disparu, Signaler),
        Entrant::Champ(v) => v,
    };
    match b {
        // Jamais reçu : on ne sait pas qui a raison.
        None => match (l, e) {
            (_, Val::Vide) => (Inchange, Rien),
            (Val::Vide, Val::Valeur(_)) => (Nouveau, ProposerAutoPossible),
            (l, e) if l == e => (DejaAligne, Memoriser),
            _ => (EcartInitial, ProposerHumain),
        },
        Some(b) => {
            if *e == Val::Vide && *b != Val::Vide {
                // La source vide un champ.
                return if *l == Val::Vide {
                    (Convergence, ClorEcart)
                } else {
                    (SourceVidee, ProposerHumain)
                };
            }
            if l == b {
                if e == b {
                    (Inchange, Rien)
                } else {
                    (SourceModifiee, ProposerAutoPossible)
                }
            } else if e == b {
                (CorrectionLocaleMaintenue, OuvrirEcart)
            } else if e == l {
                (Convergence, ClorEcart)
            } else {
                (Conflit, Arbitrage)
            }
        }
    }
}

/// Conditions de l'application automatique (§6.7) : **toutes** doivent tenir.
#[derive(Debug, Clone, Copy)]
pub struct ConditionsAuto {
    /// Le domaine dit que la source fait foi pour ce champ dans ce profil.
    pub source_fait_foi: bool,
    /// La modification locale du champ n'est pas interdite par le domaine.
    pub modification_locale_permise: bool,
    /// Le lot a passé le garde-fou de volume.
    pub garde_fou_volume_passe: bool,
    /// La règle n'est pas suspendue par l'établissement.
    pub regle_active: bool,
    /// Champ à confidentialité renforcée (identité d'un élève protégé…) : jamais automatique.
    pub confidentialite_renforcee: bool,
}

/// Peut-on appliquer seule cette différence ? Seules les classes `nouveau` et `source_modifiee`
/// sont éligibles ; tout le reste est humain.
pub fn application_automatique(classe: Classe, action: Action, c: &ConditionsAuto) -> bool {
    matches!(classe, Classe::Nouveau | Classe::SourceModifiee)
        && action == Action::ProposerAutoPossible
        && c.source_fait_foi
        && c.modification_locale_permise
        && c.garde_fou_volume_passe
        && c.regle_active
        && !c.confidentialite_renforcee
}

/// Décision prise sur une proposition : détermine quand B s'écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Acceptee,
    /// Refusée : B := E aussi (la source a dit E, l'établissement a dit non).
    Refusee,
    AppliqueeParRegle,
    /// Toujours en attente : B ne bouge pas.
    EnAttente,
}

/// B n'est **jamais** mis à jour à la réception : il prend E quand la différence est décidée.
/// `true` si B := E à ce stade. (`Memoriser` écrit B := E sans proposition.)
pub fn b_devient_e(action: Action, decision: Option<Decision>) -> bool {
    action == Action::Memoriser
        || matches!(
            decision,
            Some(Decision::Acceptee | Decision::Refusee | Decision::AppliqueeParRegle)
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Classe::*;

    fn v(s: &str) -> Val {
        Val::Valeur(s.into())
    }
    fn ch(s: &str) -> Entrant {
        Entrant::Champ(v(s))
    }

    #[test]
    fn jamais_recu() {
        assert_eq!(
            classer(None, &Val::Vide, &ch("e")),
            (Nouveau, ProposerAutoPossible)
        );
        assert_eq!(classer(None, &v("e"), &ch("e")), (DejaAligne, Memoriser));
        assert_eq!(
            classer(None, &v("l"), &ch("e")),
            (EcartInitial, ProposerHumain)
        );
        assert_eq!(
            classer(None, &v("l"), &Entrant::Champ(Val::Vide)),
            (Inchange, Rien)
        );
    }

    #[test]
    fn source_stable_ou_modifiee() {
        let b = v("b");
        assert_eq!(classer(Some(&b), &v("b"), &ch("b")), (Inchange, Rien));
        assert_eq!(
            classer(Some(&b), &v("b"), &ch("e")),
            (SourceModifiee, ProposerAutoPossible)
        );
    }

    #[test]
    fn correction_locale_maintenue_ne_propose_rien() {
        let b = v("b");
        assert_eq!(
            classer(Some(&b), &v("l"), &ch("b")),
            (CorrectionLocaleMaintenue, OuvrirEcart)
        );
        // Une correction locale qui vide le champ est aussi maintenue.
        assert_eq!(
            classer(Some(&b), &Val::Vide, &ch("b")),
            (CorrectionLocaleMaintenue, OuvrirEcart)
        );
    }

    #[test]
    fn convergence_et_conflit() {
        let b = v("b");
        assert_eq!(
            classer(Some(&b), &v("l"), &ch("l")),
            (Convergence, ClorEcart)
        );
        assert_eq!(classer(Some(&b), &v("l"), &ch("e")), (Conflit, Arbitrage));
    }

    #[test]
    fn la_source_qui_vide_un_champ_va_en_revue_humaine() {
        let b = v("b");
        assert_eq!(
            classer(Some(&b), &v("b"), &Entrant::Champ(Val::Vide)),
            (SourceVidee, ProposerHumain)
        );
        assert_eq!(
            classer(Some(&b), &v("l"), &Entrant::Champ(Val::Vide)),
            (SourceVidee, ProposerHumain)
        );
        assert_eq!(
            classer(Some(&b), &Val::Vide, &Entrant::Champ(Val::Vide)),
            (Convergence, ClorEcart)
        );
    }

    #[test]
    fn entite_absente_du_fichier_est_signalee_jamais_effacee() {
        let b = v("b");
        assert_eq!(
            classer(Some(&b), &v("b"), &Entrant::Absente),
            (Disparu, Signaler)
        );
        assert_eq!(
            classer(None, &v("l"), &Entrant::Absente),
            (Disparu, Signaler)
        );
    }

    fn tout_ok() -> ConditionsAuto {
        ConditionsAuto {
            source_fait_foi: true,
            modification_locale_permise: true,
            garde_fou_volume_passe: true,
            regle_active: true,
            confidentialite_renforcee: false,
        }
    }

    #[test]
    fn application_automatique_seulement_nouveau_ou_source_modifiee_et_toutes_conditions() {
        assert!(application_automatique(
            Nouveau,
            ProposerAutoPossible,
            &tout_ok()
        ));
        assert!(application_automatique(
            SourceModifiee,
            ProposerAutoPossible,
            &tout_ok()
        ));
        for (classe, action) in [
            (EcartInitial, ProposerHumain),
            (Conflit, Arbitrage),
            (SourceVidee, ProposerHumain),
            (CorrectionLocaleMaintenue, OuvrirEcart),
        ] {
            assert!(
                !application_automatique(classe, action, &tout_ok()),
                "{classe:?}"
            );
        }
        let mut c = tout_ok();
        c.source_fait_foi = false;
        assert!(!application_automatique(
            SourceModifiee,
            ProposerAutoPossible,
            &c
        ));
        let mut c = tout_ok();
        c.garde_fou_volume_passe = false;
        assert!(!application_automatique(Nouveau, ProposerAutoPossible, &c));
        let mut c = tout_ok();
        c.confidentialite_renforcee = true;
        assert!(!application_automatique(Nouveau, ProposerAutoPossible, &c));
        let mut c = tout_ok();
        c.regle_active = false;
        assert!(!application_automatique(Nouveau, ProposerAutoPossible, &c));
        let mut c = tout_ok();
        c.modification_locale_permise = false;
        assert!(!application_automatique(Nouveau, ProposerAutoPossible, &c));
    }

    #[test]
    fn b_ne_s_ecrit_qu_a_la_decision() {
        assert!(!b_devient_e(ProposerHumain, None));
        assert!(!b_devient_e(ProposerHumain, Some(Decision::EnAttente)));
        assert!(b_devient_e(ProposerHumain, Some(Decision::Acceptee)));
        // Refusée : B := E aussi, donc plus reproposé tant que la source répète E.
        assert!(b_devient_e(ProposerHumain, Some(Decision::Refusee)));
        assert!(b_devient_e(
            ProposerAutoPossible,
            Some(Decision::AppliqueeParRegle)
        ));
        assert!(b_devient_e(Memoriser, None));
        assert!(!b_devient_e(OuvrirEcart, None));
    }

    /// Un refus n'est pas reproposé : B := E, puis la source répète E, donc L ≠ B n'est plus vrai
    /// côté source (E = B) : la différence devient `correction_locale_maintenue`, sans proposition.
    #[test]
    fn un_refus_n_est_pas_repropose() {
        let (_, a) = classer(Some(&v("b")), &v("b"), &ch("e"));
        assert_eq!(a, ProposerAutoPossible);
        // Après refus : B = "e", L = "b" (l'établissement a gardé sa valeur).
        assert_eq!(
            classer(Some(&v("e")), &v("b"), &ch("e")),
            (CorrectionLocaleMaintenue, OuvrirEcart)
        );
        // Si la source change encore, on repropose (conflit : les deux ont changé).
        assert_eq!(
            classer(Some(&v("e")), &v("b"), &ch("f")),
            (Conflit, Arbitrage)
        );
    }
}
