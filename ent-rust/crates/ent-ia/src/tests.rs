//! Tests de garde du cœur IA (IA_COEUR §5.4, conception 30 §29) : sans base ni réseau.

use super::*;
use ent_auth::Action;

const BASE: Capacite = Capacite {
    id: "essai.lire",
    genre: Genre::Lecture,
    socle: 99,
    droits: &[Action::IaUtiliser],
    portee: PorteeCible::Etablissement,
    sensibilite: Sensibilite::C1,
    donnees_non_fiables: false,
    volume_max: 10,
    confirmation: None,
    reversibilite: None,
    simulation: false,
    ouverte_ia: true,
    description_modele: "Une lecture d'essai.",
};

const CMD: Capacite = Capacite {
    id: "essai.commander",
    genre: Genre::Commande,
    confirmation: Some(NiveauConfirmation::N2),
    reversibilite: Some(Reversibilite::Corrigeable),
    simulation: true,
    ..BASE
};

#[test]
fn le_registre_compile_est_valide() {
    assert_eq!(valider(REGISTRE), Ok(()));
    assert!(!REGISTRE.is_empty());
    for c in REGISTRE {
        assert!(
            !c.droits.is_empty(),
            "{} : aucune capacité sans droit",
            c.id
        );
    }
}

#[test]
fn les_taches_compilees_sont_valides() {
    assert_eq!(valider_taches(TACHES), Ok(()));
    for t in TACHES {
        assert!(!t.droits_requis().is_empty(), "{}", t.code);
    }
}

#[test]
fn une_capacite_sans_droit_est_refusee() {
    let c = Capacite {
        droits: &[],
        ..BASE
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::SansDroit("essai.lire")));
}

#[test]
fn une_commande_sans_simulation_est_refusee() {
    let c = Capacite {
        simulation: false,
        ..CMD
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::CommandeSansSimulation("essai.commander")));
    // Sans niveau de confirmation ni réversibilité non plus.
    let c = Capacite {
        confirmation: None,
        reversibilite: None,
        ..CMD
    };
    let v = valider(&[c]).unwrap_err();
    assert!(v.contains(&Violation::CommandeSansConfirmation("essai.commander")));
    assert!(v.contains(&Violation::CommandeSansReversibilite("essai.commander")));
    assert_eq!(valider(&[CMD]), Ok(()));
}

#[test]
fn une_lecture_ne_porte_aucun_champ_de_commande() {
    for c in [
        Capacite {
            confirmation: Some(NiveauConfirmation::N1),
            ..BASE
        },
        Capacite {
            reversibilite: Some(Reversibilite::Annulable),
            ..BASE
        },
        Capacite {
            simulation: true,
            ..BASE
        },
    ] {
        assert!(valider(&[c])
            .unwrap_err()
            .contains(&Violation::LectureAvecChampsDeCommande("essai.lire")));
    }
}

#[test]
fn identifiants_description_et_volume() {
    for id in ["", "sans_point", "Maj..vide", "a b.c", "x.", ".x"] {
        let c = Capacite { id, ..BASE };
        assert!(
            valider(&[c])
                .unwrap_err()
                .contains(&Violation::IdentifiantInvalide(id)),
            "{id:?}"
        );
    }
    // L'identifiant métier existant d'une commande est admis (ELV-19).
    assert_eq!(
        valider(&[Capacite {
            id: "ELV-19.proposition.decider",
            ..CMD
        }]),
        Ok(())
    );
    let c = Capacite {
        description_modele: "  ",
        ..BASE
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::DescriptionInvalide("essai.lire")));
    let longue: &'static str = Box::leak("é".repeat(301).into_boxed_str());
    let c = Capacite {
        description_modele: longue,
        ..BASE
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::DescriptionInvalide("essai.lire")));
    let c = Capacite {
        volume_max: 0,
        ..BASE
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::VolumeNul("essai.lire")));
    assert!(valider(&[BASE, BASE])
        .unwrap_err()
        .contains(&Violation::IdentifiantEnDouble("essai.lire")));
}

#[test]
fn sensibilite_secret_et_particulier() {
    // C4 : jamais au registre.
    let c = Capacite {
        sensibilite: Sensibilite::C4,
        ..BASE
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::SecretOuvertALIa("essai.lire")));
    // C3 : seulement avec le droit d'usage dédié.
    let c = Capacite {
        sensibilite: Sensibilite::C3,
        ..BASE
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::SensibleSansDroitDedie("essai.lire")));
    let c = Capacite {
        sensibilite: Sensibilite::C3,
        droits: &[Action::IaUtiliser, Action::IaDonneesSensibles],
        ..BASE
    };
    assert_eq!(valider(&[c]), Ok(()));
    // Une commande sur du C3 reste réservée à l'écran.
    let c = Capacite {
        sensibilite: Sensibilite::C3,
        droits: &[Action::IaDonneesSensibles],
        ..CMD
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::CommandeSensibleOuverte("essai.commander")));
    let c = Capacite {
        ouverte_ia: false,
        ..c
    };
    assert_eq!(valider(&[c]), Ok(()));
    // Au plus 50 éléments décochables.
    let c = Capacite {
        volume_max: 51,
        ..CMD
    };
    assert!(valider(&[c])
        .unwrap_err()
        .contains(&Violation::CommandeTropVolumineuse("essai.commander")));
}

#[test]
fn les_classes_de_traitement_bornent_la_sensibilite() {
    assert!(ClasseTraitement::Standard.admet(Sensibilite::C2));
    assert!(!ClasseTraitement::Standard.admet(Sensibilite::C3));
    assert!(ClasseTraitement::Sensible.admet(Sensibilite::C3));
    for c in [
        ClasseTraitement::Local,
        ClasseTraitement::Standard,
        ClasseTraitement::Sensible,
    ] {
        assert!(!c.admet(Sensibilite::C4), "C4 n'est admis nulle part");
    }
}

#[test]
fn le_niveau_de_confirmation_ne_fait_que_monter() {
    use NiveauConfirmation::*;
    assert_eq!(N1.avec_plancher(Some(N2)), N2);
    assert_eq!(N3.avec_plancher(Some(N1)), N3);
    assert_eq!(N2.avec_plancher(None), N2);
    assert_eq!(NiveauConfirmation::depuis("N2"), Some(N2));
    assert_eq!(NiveauConfirmation::depuis("N0"), None);
    for p in Profil::TOUS {
        assert_eq!(Profil::depuis(p.code()), Some(p));
    }
}

// --- tâches ---

fn tache_modele() -> Tache {
    Tache {
        code: "essai.resumer",
        capacites: &["assistant.etat.lire"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 3,
        budget_jetons: 2000,
        version_consignes: 1,
    }
}

#[test]
fn regles_de_garde_des_taches() {
    assert_eq!(valider_taches(&[tache_modele()]), Ok(()));
    let t = Tache {
        capacites: &["inconnue.lire"],
        ..tache_modele()
    };
    assert!(valider_taches(&[t])
        .unwrap_err()
        .contains(&ViolationTache::CapaciteInconnue(
            "essai.resumer",
            "inconnue.lire"
        )));
    // Une commande fermée à l'IA n'est jamais appelée par une tâche.
    let t = Tache {
        capacites: &["assistant.desactiver"],
        ..tache_modele()
    };
    assert!(valider_taches(&[t])
        .unwrap_err()
        .contains(&ViolationTache::CommandeFermeeAppelee(
            "essai.resumer",
            "assistant.desactiver"
        )));
    let t = Tache {
        profils: &[],
        capacites: &[],
        ..tache_modele()
    };
    let v = valider_taches(&[t]).unwrap_err();
    assert!(v.contains(&ViolationTache::SansProfil("essai.resumer")));
    assert!(v.contains(&ViolationTache::SansCapacite("essai.resumer")));
    // Sans modèle : classe locale, pas de repli, pas de jetons.
    let t = Tache {
        avec_modele: false,
        budget_jetons: 0,
        ..tache_modele()
    };
    let v = valider_taches(&[t]).unwrap_err();
    assert!(v.contains(&ViolationTache::SansModeleHorsLocal("essai.resumer")));
    assert!(v.contains(&ViolationTache::RepliSansModele("essai.resumer")));
    let t = Tache {
        budget_jetons: 0,
        ..tache_modele()
    };
    assert!(valider_taches(&[t])
        .unwrap_err()
        .contains(&ViolationTache::BudgetIncoherent("essai.resumer")));
    assert!(valider_taches(&[tache_modele(), tache_modele()])
        .unwrap_err()
        .contains(&ViolationTache::CodeEnDouble("essai.resumer")));
}

// --- politique ---

fn etat<'a>(reglage: &'a Reglage, ouvertures: &'a [Ouverture]) -> Etat<'a> {
    Etat {
        reglage,
        ouvertures,
        plafond_atteint: false,
        quota_atteint: false,
        fournisseur_disponible: true,
    }
}

fn actif() -> Reglage {
    Reglage {
        actif: true,
        ..Reglage::default()
    }
}

const DROITS: &[Action] = &[Action::IaUtiliser];
const DROITS_JOURNAL: &[Action] = &[Action::IaUtiliser, Action::IaJournalLire];

fn personnel(droits: &[Action]) -> Acteur<'_> {
    Acteur {
        profil: Profil::Personnel,
        droits,
    }
}

#[test]
fn par_defaut_lia_est_coupee() {
    let r = Reglage::default();
    assert!(!r.actif, "désactivée par défaut");
    let t = tache("assistant.etat").unwrap();
    assert_eq!(
        decider(&etat(&r, &[]), &personnel(DROITS), t),
        Err(Refus::IaDesactivee)
    );
}

#[test]
fn le_coupe_circuit_refuse_tout() {
    let r = Reglage {
        actif: false,
        ..actif()
    };
    for t in TACHES {
        assert_eq!(
            decider(&etat(&r, &[]), &personnel(DROITS_JOURNAL), t),
            Err(Refus::IaDesactivee),
            "{}",
            t.code
        );
    }
}

#[test]
fn une_tache_sans_modele_est_ouverte_au_personnel_quand_lia_est_active() {
    let r = actif();
    let t = tache("assistant.etat").unwrap();
    let d = decider(&etat(&r, &[]), &personnel(DROITS), t).unwrap();
    assert_eq!(
        d,
        Decision {
            mode: Mode::SansModele,
            plancher: None
        }
    );
}

#[test]
fn les_droits_se_cumulent_et_l_assistant_n_a_pas_plus_que_la_personne() {
    let r = actif();
    assert_eq!(
        decider(
            &etat(&r, &[]),
            &personnel(&[]),
            tache("assistant.etat").unwrap()
        ),
        Err(Refus::DroitAbsent(Action::IaUtiliser))
    );
    // La tâche du journal exige aussi `ia.journal.lire`.
    let t = tache("assistant.journal").unwrap();
    assert_eq!(
        decider(&etat(&r, &[]), &personnel(DROITS), t),
        Err(Refus::DroitAbsent(Action::IaJournalLire))
    );
    assert!(decider(&etat(&r, &[]), &personnel(DROITS_JOURNAL), t).is_ok());
}

#[test]
fn familles_et_eleves_restent_fermes_sans_ouverture() {
    let r = actif();
    let t = tache("assistant.etat").unwrap();
    for p in [
        Profil::Responsable,
        Profil::EleveMajeur,
        Profil::EleveMineur,
    ] {
        assert_eq!(
            decider(
                &etat(&r, &[]),
                &Acteur {
                    profil: p,
                    droits: DROITS
                },
                t
            ),
            Err(Refus::ProfilNonPrevu)
        );
    }
}

#[test]
fn l_etablissement_ferme_ou_releve_la_confirmation() {
    let r = actif();
    let t = tache("assistant.etat").unwrap();
    let fermee = [Ouverture {
        tache_code: t.code.into(),
        profil: Profil::Personnel,
        ouverte: false,
        niveau_minimal: None,
    }];
    assert_eq!(
        decider(&etat(&r, &fermee), &personnel(DROITS), t),
        Err(Refus::TacheFermee)
    );
    let relevee = [Ouverture {
        tache_code: t.code.into(),
        profil: Profil::Personnel,
        ouverte: true,
        niveau_minimal: Some(NiveauConfirmation::N3),
    }];
    let d = decider(&etat(&r, &relevee), &personnel(DROITS), t).unwrap();
    assert_eq!(d.plancher, Some(NiveauConfirmation::N3));
}

#[test]
fn le_modele_coupe_le_deterministe_continue() {
    let r = actif();
    let t = tache_modele();
    // Une tâche avec modèle n'est ouverte que par une ligne explicite.
    assert_eq!(
        decider(&etat(&r, &[]), &personnel(DROITS), &t),
        Err(Refus::TacheFermee)
    );
    let ouv = [Ouverture {
        tache_code: t.code.into(),
        profil: Profil::Personnel,
        ouverte: true,
        niveau_minimal: None,
    }];
    let ok = decider(&etat(&r, &ouv), &personnel(DROITS), &t).unwrap();
    assert_eq!(ok.mode, Mode::AvecModele);
    for coupe in [
        Etat {
            plafond_atteint: true,
            ..etat(&r, &ouv)
        },
        Etat {
            quota_atteint: true,
            ..etat(&r, &ouv)
        },
        Etat {
            fournisseur_disponible: false,
            ..etat(&r, &ouv)
        },
    ] {
        // Repli déterministe quand la tâche en a un…
        assert_eq!(
            decider(&coupe, &personnel(DROITS), &t).unwrap().mode,
            Mode::SansModele
        );
        // …refus net sinon.
        let sans_repli = Tache {
            degradable: false,
            ..t
        };
        assert_eq!(
            decider(&coupe, &personnel(DROITS), &sans_repli),
            Err(Refus::ModeleIndisponible)
        );
    }
}

#[test]
fn le_fournisseur_est_mistral_seulement() {
    assert_eq!(FOURNISSEURS_AUTORISES, &["mistral"]);
    assert!(fournisseur_autorise("mistral"));
    assert!(!fournisseur_autorise("openai") && !fournisseur_autorise("scaleway"));
}

#[test]
fn quotas_par_defaut() {
    let r = Reglage::default();
    assert_eq!(r.quota_jour(Profil::Personnel), 60);
    assert_eq!(r.quota_jour(Profil::Responsable), 20);
    assert_eq!(r.quota_jour(Profil::EleveMineur), 15);
    assert_eq!(r.plafond_mensuel_centimes, 5000);
    assert_eq!(r.conservation_jours, 30);
}

/// « Aucun réseau dans le crate » (critère de fin du lot CH1) : ni client HTTP ni E/S réseau ni base dans les dépendances ni dans les sources.
#[test]
fn aucun_reseau_dans_le_crate() {
    let cargo = include_str!("../Cargo.toml");
    let deps = cargo
        .split("[dependencies]")
        .nth(1)
        .expect("section dependencies");
    for interdit in [
        "reqwest", "hyper", "tokio", "sqlx", "ureq", "surf", "isahc", "openssl", "rustls", "tonic",
    ] {
        assert!(
            !deps.contains(interdit),
            "dépendance interdite : {interdit}"
        );
    }
    let sources = [
        include_str!("lib.rs"),
        include_str!("vocab.rs"),
        include_str!("capacite.rs"),
        include_str!("registre.rs"),
        include_str!("tache.rs"),
        include_str!("politique.rs"),
        include_str!("fournisseur.rs"),
        include_str!("orchestrateur.rs"),
        include_str!("comprehension.rs"),
        include_str!("contexte.rs"),
        include_str!("encadrement.rs"),
        include_str!("identifiants.rs"),
        include_str!("pseudonymisation.rs"),
        include_str!("validation_sortie.rs"),
    ];
    for s in sources {
        for interdit in [
            "std::net",
            "TcpStream",
            "UdpSocket",
            "reqwest::",
            "tokio::net",
            "sqlx::",
        ] {
            assert!(
                !s.contains(interdit),
                "usage interdit dans le crate : {interdit}"
            );
        }
    }
}

// ───────────────────────── CH6a : capacités des socles, P12 : paiements ─────────────────────────

#[test]
fn chaque_commande_des_socles_exige_une_simulation_et_n3_pour_tout_envoi() {
    for id in ["messagerie.reponse.preparer", "paiements.preparer_relance"] {
        let c = capacite(id).unwrap();
        assert_eq!(c.confirmation, Some(NiveauConfirmation::N3), "{id}");
        assert_eq!(c.reversibilite, Some(Reversibilite::Irreversible), "{id}");
        assert!(c.simulation);
    }
}

#[test]
fn p12_aucun_geste_interdit() {
    // Valider un lot, imputer, rembourser, envoyer une relance, choisir une situation, noter un risque : jamais au registre.
    for c in REGISTRE.iter().filter(|c| c.socle == 25) {
        for interdit in [
            "valider",
            "imputer",
            "rembourser",
            "envoyer",
            "situation",
            "risque",
            "iban",
        ] {
            assert!(!c.id.contains(interdit), "{} : geste interdit à l'IA", c.id);
        }
        assert!(c.sensibilite <= Sensibilite::C2, "{} : jamais de C3", c.id);
        if c.genre == Genre::Commande {
            assert!(c.ouverte_ia);
            assert!(c.simulation, "{}", c.id);
        }
        let d = c.description_modele.to_lowercase();
        assert!(!d.contains("lire un iban"), "{}", c.id);
    }
    let ids: Vec<_> = REGISTRE
        .iter()
        .filter(|c| c.socle == 25)
        .map(|c| c.id)
        .collect();
    assert_eq!(ids.len(), 5, "{ids:?}");
}

/// Les lectures P12 portent les droits `paiements.*` de la conception §14, pas ceux de la facturation.
#[test]
fn p12_les_lectures_portent_les_droits_des_paiements() {
    for (id, droit) in [
        (
            "paiements.suggerer_identification",
            Action::PaiementsEncaisser,
        ),
        ("paiements.resume_file", Action::PaiementsLire),
    ] {
        let c = capacite(id).unwrap();
        assert_eq!(c.droits, &[Action::IaUtiliser, droit], "{id}");
    }
}

#[test]
fn p12_les_taches_paiements_sont_a_modele_avec_repli_ou_brouillon() {
    for code in [
        "paiements.expliquer_rejet",
        "paiements.suggerer_identification",
        "paiements.resume_file",
    ] {
        let t = tache(code).unwrap();
        assert!(t.avec_modele && t.degradable, "{code}");
    }
    // Les brouillons n'ont pas de repli : sans modèle, pas de texte rédigé.
    for code in ["paiements.preparer_relance", "paiements.preparer_plan"] {
        let t = tache(code).unwrap();
        assert!(t.avec_modele && !t.degradable, "{code}");
    }
    // Le plan d'apurement est demandé par le payeur ; la relance est écrite par la comptabilité seulement.
    assert_eq!(
        tache("paiements.preparer_plan").unwrap().profils,
        &[Profil::Responsable]
    );
    assert_eq!(
        tache("paiements.preparer_relance").unwrap().profils,
        &[Profil::Personnel]
    );
}

#[test]
fn les_taches_a_venir_sont_declarees() {
    for code in TACHES_A_VENIR {
        assert!(tache(code).is_some(), "{code}");
    }
    assert!(!TACHES_A_VENIR.contains(&"classes.lister"));
}

#[test]
fn les_taches_de_comprehension_sans_modele_sont_locales() {
    let t = tache("liste.filtrer").unwrap();
    assert!(!t.avec_modele);
    assert_eq!(t.classe, ClasseTraitement::Local);
}

#[test]
fn l_absence_annoncee_peut_s_enchainer() {
    assert_eq!(
        crate::plan::valider_commandes(&["assiduite.absence.declarer", "message.envoyer_brouillon"]),
        Ok(())
    );
}
