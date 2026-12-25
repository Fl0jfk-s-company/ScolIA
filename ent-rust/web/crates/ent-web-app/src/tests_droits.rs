//! Rendu serveur sous un contexte de droits fourni : la section paraît avec le droit, pas sans.

use ent_web_api::{ApiError, DroitEffectif, Moi, MoiSecurite};
use ent_web_ui::fournir_notifications;
use leptos::prelude::*;
use leptos_meta::provide_meta_context;

use crate::modules::discipline::{PageAccueil, PageSuivis};
use crate::modules::evaluations_rattrapages::PageDispenses;
use crate::modules::evaluations_seances::PageSeances;
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::session::ContexteSession;

fn rendu<V: IntoView>(role: &str, droits: &[&str], page: impl FnOnce() -> V) -> String {
    let owner = Owner::new();
    owner.with(|| {
        provide_meta_context();
        fournir_notifications();
        let droits: Vec<DroitEffectif> = droits
            .iter()
            .map(|a| DroitEffectif {
                action: a.to_string(),
                portee: "etablissement".to_string(),
                cibles: Vec::new(),
            })
            .collect();
        let moteur = DroitsMoteur::new(droits);
        provide_context(Signal::derive(move || moteur.clone()));
        let securite: MoiSecurite = serde_json::from_value(serde_json::json!({
            "user_id": "00000000-0000-0000-0000-000000000001",
            "email": "test@example.invalid",
            "etablissement_id": "00000000-0000-0000-0000-000000000002",
            "role": role,
        }))
        .expect("profil de test");
        provide_context(ContexteSession {
            moi: LocalResource::new(|| async { Err::<Moi, _>(ApiError::NonConnecte) }),
            securite: RwSignal::new(Some(securite)),
        });
        page().into_view().to_html()
    })
}

#[test]
fn accueil_seances_selon_les_droits() {
    let avec = rendu("cpe", &["discipline.execution.suivre"], || {
        view! { <PageAccueil/> }
    });
    assert!(avec.contains("Accueil des exclus de la classe"));
    assert!(!avec.contains("Créer la séance"));
    let gere = rendu("cpe", &["discipline.retenues.gerer"], || {
        view! { <PageAccueil/> }
    });
    assert!(gere.contains("Créer la séance"));
    let sans = rendu("prof", &[], || view! { <PageAccueil/> });
    assert!(!sans.contains("Accueil des exclus de la classe"));
}

#[test]
fn accueil_suspension_reservee_a_la_direction() {
    let droits = ["discipline.mesures_conservatoires"];
    let avec = rendu("direction", &droits, || view! { <PageAccueil/> });
    assert!(avec.contains("Suspension conservatoire"));
    let sans = rendu("cpe", &droits, || view! { <PageAccueil/> });
    assert!(!sans.contains("Suspension conservatoire"));
}

#[test]
fn suivis_ouverture_et_catalogue_selon_les_droits() {
    let avec = rendu(
        "cpe",
        &["discipline.suivi.gerer", "discipline.parametrer"],
        || view! { <PageSuivis/> },
    );
    assert!(avec.contains("Ouvrir le suivi"));
    assert!(avec.contains("Ajouter au catalogue"));
    let sans = rendu("prof", &[], || view! { <PageSuivis/> });
    assert!(!sans.contains("Ouvrir le suivi"));
    assert!(!sans.contains("Ajouter au catalogue"));
}

#[test]
fn dispenses_selon_les_droits() {
    let avec = rendu("cpe", &["notes.lire"], || view! { <PageDispenses/> });
    assert!(avec.contains("Dispenses d"));
    assert!(avec.contains("dsp-eleve-q"));
    let sans = rendu("prof", &[], || view! { <PageDispenses/> });
    assert!(!sans.contains("dsp-eleve-q"));
}

#[test]
fn organisation_des_seances_selon_les_droits() {
    let avec = rendu("cpe", &["absences.justifier"], || view! { <PageSeances/> });
    assert!(avec.contains("Organiser une séance"));
    let sans = rendu("prof", &[], || view! { <PageSeances/> });
    assert!(!sans.contains("Organiser une séance"));
}
