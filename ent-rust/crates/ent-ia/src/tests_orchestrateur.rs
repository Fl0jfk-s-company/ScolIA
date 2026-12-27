//! Tests du lot CH4a : orchestrateur, fournisseurs nul et simulé. Aucun réseau : les futures sont prêtes immédiatement.

use crate::capacite::Capacite;
use crate::fournisseur::{Fournisseur, FournisseurNul, FournisseurSimule, RequeteModele};
use crate::orchestrateur::{
    executer_tache, ErreurCapacite, Executeur, Limites, Motif, Origine, VueCapacite, VueFuture,
};
use crate::politique::{Decision, Mode};
use crate::tache::{tache, valider_taches, Tache};
use crate::vocab::{ClasseTraitement, Profil};
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicU8, Ordering};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

fn bloquer<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

pub(crate) const NONCE: &str = "0123456789abcdef0123456789abcdef";

async fn exec(
    l: &Limites,
    t: &'static Tache,
    d: &Decision,
    demande: &str,
    x: &dyn Executeur,
    f: &dyn Fournisseur,
) -> crate::orchestrateur::SortieTache {
    let pseudo = crate::pseudonymisation::Pseudonymiseur::new();
    let garde = crate::orchestrateur::Garde {
        pseudo: &pseudo,
        nonce: NONCE,
    };
    executer_tache(l, t, d, demande, &garde, x, f).await
}

/// Exécuteur de test : rend un texte fixe par capacité, refuse celles listées, compte les appels.
struct Faux {
    refus: &'static [&'static str],
    tronque: bool,
    appels: AtomicU8,
}

fn faux() -> Faux {
    Faux {
        refus: &[],
        tronque: false,
        appels: AtomicU8::new(0),
    }
}

impl Executeur for Faux {
    fn lire<'a>(&'a self, c: &'static Capacite) -> VueFuture<'a> {
        self.appels.fetch_add(1, Ordering::SeqCst);
        let r = if self.refus.contains(&c.id) {
            Err(ErreurCapacite::Refusee)
        } else {
            Ok(VueCapacite {
                capacite: c.id,
                texte: format!("vue {}", c.id),
                lignes: 1,
                tronquee: self.tronque,
            })
        };
        Box::pin(async move { r })
    }
}

static T_MODELE: Tache = Tache {
    code: "assistant.demo",
    capacites: &["assistant.etat.lire", "assistant.journal.resumer"],
    classe: ClasseTraitement::Standard,
    avec_modele: true,
    degradable: true,
    profils: &[Profil::Personnel],
    budget_appels_capacites: 2,
    budget_jetons: 400,
    version_consignes: 1,
};
static T_MODELE_SANS_REPLI: Tache = Tache {
    degradable: false,
    ..T_MODELE
};
static T_BUDGET_1: Tache = Tache {
    budget_appels_capacites: 1,
    ..T_MODELE
};

const AVEC: Decision = Decision {
    mode: Mode::AvecModele,
    plancher: None,
};
const SANS: Decision = Decision {
    mode: Mode::SansModele,
    plancher: None,
};

#[test]
fn tache_de_test_valide_contre_le_registre() {
    for t in [T_MODELE, T_MODELE_SANS_REPLI, T_BUDGET_1] {
        valider_taches(&[t]).expect("tâche de test valide");
    }
}

#[test]
fn sans_modele_le_deterministe_repond_et_le_fournisseur_nest_pas_appele() {
    let t = tache("assistant.etat").unwrap();
    let f = faux();
    // Un fournisseur qui répondrait : il ne doit jamais être interrogé.
    let simule = FournisseurSimule::vide().avec("assistant.etat", "*", "NE DOIT PAS PARAITRE");
    let s = bloquer(exec(&Limites::default(), t, &SANS, "", &f, &simule));
    assert_eq!(s.origine, Origine::Deterministe);
    assert_eq!(s.reponse.as_deref(), Some("vue assistant.etat.lire"));
    assert_eq!(s.appels_modele, 0);
    assert!(s.fournisseur.is_none());
    assert!(!s.partielle);
}

#[test]
fn modele_coupe_le_deterministe_repond_encore() {
    // Tâche avec modèle, dégradable, fournisseur nul : repli déterministe.
    let s = bloquer(exec(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "où en est l'assistant ?",
        &faux(),
        &FournisseurNul,
    ));
    assert_eq!(s.origine, Origine::Deterministe);
    assert!(s.motifs.contains(&Motif::ModeleIndisponible));
    assert!(s.reponse.unwrap().contains("vue assistant.etat.lire"));
    assert_eq!(s.appels_modele, 1);
}

#[test]
fn sans_repli_la_panne_du_modele_ne_donne_aucune_reponse() {
    let s = bloquer(exec(
        &Limites::default(),
        &T_MODELE_SANS_REPLI,
        &AVEC,
        "",
        &faux(),
        &FournisseurNul,
    ));
    assert_eq!(s.origine, Origine::Aucune);
    assert!(s.reponse.is_none());
}

#[test]
fn le_simule_est_reproductible_et_compte_les_jetons() {
    let simule = FournisseurSimule::canonique();
    let a = bloquer(exec(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "q",
        &faux(),
        &simule,
    ));
    let b = bloquer(exec(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "q",
        &faux(),
        &simule,
    ));
    assert_eq!(a, b);
    assert_eq!(a.origine, Origine::Modele);
    assert_eq!(a.fournisseur, Some("simule"));
    assert!(a.jetons_sortie > 0 && a.jetons_entree > 0);
    assert!(a.reponse.unwrap().starts_with("Réponse simulée"));
}

#[test]
fn le_simule_sans_reponse_prevue_est_indisponible_jamais_invente() {
    let simule = FournisseurSimule::vide();
    let r = RequeteModele {
        tache_code: "assistant.demo",
        messages: vec![],
        max_jetons_sortie: 10,
    };
    assert!(bloquer(simule.completer(&r)).is_err());
    assert!(bloquer(FournisseurNul.completer(&r)).is_err());
}

/// Fournisseur qui garde la dernière requête reçue.
struct Capture(std::sync::Mutex<Option<RequeteModele>>);
impl Fournisseur for Capture {
    fn code(&self) -> &'static str {
        "capture"
    }
    fn completer<'a>(&'a self, r: &'a RequeteModele) -> crate::fournisseur::ReponseFuture<'a> {
        *self.0.lock().unwrap() = Some(r.clone());
        Box::pin(async { Err(crate::fournisseur::ErreurModele::Indisponible) })
    }
}

#[test]
fn le_simule_cherche_l_empreinte_exacte_avant_la_reponse_par_defaut() {
    let f = faux();
    let capture = Capture(std::sync::Mutex::new(None));
    let _ = bloquer(exec(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "x",
        &f,
        &capture,
    ));
    let empreinte = capture.0.lock().unwrap().clone().unwrap().empreinte();
    let exact = FournisseurSimule::vide()
        .avec("assistant.demo", "*", "par défaut")
        .avec("assistant.demo", &empreinte, "exacte");
    let s = bloquer(exec(&Limites::default(), &T_MODELE, &AVEC, "x", &f, &exact));
    assert_eq!(s.reponse.as_deref(), Some("exacte"));
    // Une autre demande retombe sur le défaut.
    let s = bloquer(exec(&Limites::default(), &T_MODELE, &AVEC, "y", &f, &exact));
    assert_eq!(s.reponse.as_deref(), Some("par défaut"));
}

#[test]
fn budget_de_capacites_depasse_reponse_partielle_annoncee() {
    let f = faux();
    let s = bloquer(exec(
        &Limites::default(),
        &T_BUDGET_1,
        &SANS,
        "",
        &f,
        &FournisseurNul,
    ));
    assert!(s.partielle);
    assert!(s.motifs.contains(&Motif::BudgetCapacites));
    assert_eq!(
        f.appels.load(Ordering::SeqCst),
        1,
        "une seule capacité appelée"
    );
    assert_eq!(s.capacites_appelees, vec!["assistant.etat.lire"]);
    assert!(s.reponse.is_some());
}

#[test]
fn duree_depassee_reponse_partielle_sans_appel() {
    let f = faux();
    let l = Limites {
        duree_max: Duration::ZERO,
    };
    let s = bloquer(exec(
        &l,
        &T_MODELE,
        &AVEC,
        "",
        &f,
        &FournisseurSimule::canonique(),
    ));
    assert!(s.partielle);
    assert!(s.motifs.contains(&Motif::Duree));
    assert_eq!(f.appels.load(Ordering::SeqCst), 0);
    assert_eq!(s.appels_modele, 0);
}

#[test]
fn capacite_refusee_les_autres_repondent() {
    let f = Faux {
        refus: &["assistant.etat.lire"],
        ..faux()
    };
    let s = bloquer(exec(
        &Limites::default(),
        &T_MODELE,
        &SANS,
        "",
        &f,
        &FournisseurNul,
    ));
    assert!(s.partielle);
    assert!(s
        .motifs
        .contains(&Motif::CapaciteEnEchec("assistant.etat.lire")));
    assert_eq!(s.reponse.as_deref(), Some("vue assistant.journal.resumer"));
}

#[test]
fn toutes_les_capacites_refusees_aucune_reponse_et_le_modele_nest_pas_appele() {
    let f = Faux {
        refus: &["assistant.etat.lire", "assistant.journal.resumer"],
        ..faux()
    };
    let simule = FournisseurSimule::canonique();
    let s = bloquer(exec(&Limites::default(), &T_MODELE, &AVEC, "", &f, &simule));
    assert_eq!(s.origine, Origine::Aucune);
    assert_eq!(s.appels_modele, 0, "rien à donner au modèle");
}

#[test]
fn vue_tronquee_est_signalee() {
    let f = Faux {
        tronque: true,
        ..faux()
    };
    let s = bloquer(exec(
        &Limites::default(),
        tache("assistant.etat").unwrap(),
        &SANS,
        "",
        &f,
        &FournisseurNul,
    ));
    assert!(s
        .motifs
        .contains(&Motif::VueTronquee("assistant.etat.lire")));
}

#[test]
fn le_debug_ne_montre_jamais_le_contenu() {
    let m = crate::fournisseur::MessageModele {
        role: crate::fournisseur::RoleModele::Utilisateur,
        contenu: "Camille Durand, 5e B".into(),
    };
    assert!(!format!("{m:?}").contains("Camille"));
    let r = crate::fournisseur::ReponseModele {
        texte: "Camille Durand".into(),
        jetons_entree: 1,
        jetons_sortie: 1,
        tronquee: false,
    };
    assert!(!format!("{r:?}").contains("Camille"));
}

#[test]
fn reponse_du_modele_avec_nombre_invente_est_rejetee_et_le_deterministe_repond() {
    let simule = FournisseurSimule::vide().avec("assistant.demo", "*", "Il y a 99 absences.");
    let s = bloquer(exec(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "",
        &faux(),
        &simule,
    ));
    assert_eq!(s.origine, Origine::Deterministe);
    assert!(s.motifs.contains(&Motif::SortieRejetee));
    assert!(s.reponse.unwrap().starts_with("vue assistant"));
}

#[test]
fn le_modele_ne_voit_que_des_jetons_et_la_reponse_restitue_les_noms() {
    use crate::pseudonymisation::{Categorie, Pseudonymiseur};
    let mut pseudo = Pseudonymiseur::new();
    pseudo.enregistrer(Categorie::Eleve, "Camille Durand");
    let garde = crate::orchestrateur::Garde {
        pseudo: &pseudo,
        nonce: NONCE,
    };
    let capture = Capture(std::sync::Mutex::new(None));
    let _ = bloquer(executer_tache(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "Que devient Camille Durand ? Son IBAN FR7630006000011234567890189",
        &garde,
        &faux(),
        &capture,
    ));
    let r = capture.0.lock().unwrap().clone().unwrap();
    let tout: String = r.messages.iter().map(|m| m.contenu.clone()).collect();
    assert!(tout.contains("ELEVE_1") && tout.contains("[IBAN]"));
    assert!(!tout.contains("Camille") && !tout.contains("FR7630006000011234567890189"));
    // Réponse du modèle avec jeton : le nom est restitué à l'affichage.
    let simule = FournisseurSimule::vide().avec("assistant.demo", "*", "ELEVE_1 est suivi.");
    let s = bloquer(executer_tache(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "Que devient Camille Durand ?",
        &garde,
        &faux(),
        &simule,
    ));
    assert_eq!(s.reponse.as_deref(), Some("Camille Durand est suivi."));
    assert_eq!(s.origine, Origine::Modele);
}

#[test]
fn nom_ambigu_dans_la_demande_aucun_appel_au_modele() {
    use crate::pseudonymisation::{Categorie, Pseudonymiseur};
    let mut pseudo = Pseudonymiseur::new();
    pseudo.enregistrer(Categorie::Eleve, "Camille Durand");
    pseudo.enregistrer(Categorie::Eleve, "Camille Martin");
    let garde = crate::orchestrateur::Garde {
        pseudo: &pseudo,
        nonce: NONCE,
    };
    let capture = Capture(std::sync::Mutex::new(None));
    let s = bloquer(executer_tache(
        &Limites::default(),
        &T_MODELE,
        &AVEC,
        "Que devient Camille ?",
        &garde,
        &faux(),
        &capture,
    ));
    assert!(s.ambiguite.is_some());
    assert!(
        capture.0.lock().unwrap().is_none(),
        "le modèle n'a pas été appelé"
    );
    assert_eq!(s.origine, Origine::Deterministe);
}
