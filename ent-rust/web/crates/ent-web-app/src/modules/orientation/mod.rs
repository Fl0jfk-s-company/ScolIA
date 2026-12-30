//! Orientation (socle 37) : plan par niveau, activités et pointage, rencontres obligatoires, entretiens. `/web/orientation`.
//! Les droits (`orientation.gerer`, portée par élève) sont jugés par le serveur ; l'écran affiche.

mod activites;
mod admissions;
mod affelnet;
pub(crate) mod choix;
mod devenir;
mod entretiens;
mod famille;
mod gestes;
mod intervenants;
mod lien;
pub use famille::PageMonOrientation;
pub use lien::PageOrientationLien;
pub mod modele;
mod parametrage;
mod parcoursup;
mod plan;
mod psy;
mod rencontres;
mod sans_solution;
mod suivi;

use ent_web_ui::{AccesRefuse, EnTetePage, OptionSegment, Segmente, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_ORIENTATION: &str = "/web/orientation";

const SECTIONS: [(&str, &str); 13] = [
    ("psy", "Entretiens de la psychologue"),
    ("plan", "Plan de l'année"),
    ("activites", "Activités"),
    ("rencontres", "Rencontres obligatoires"),
    ("entretiens", "Entretiens"),
    ("suivi", "Suivi des élèves"),
    ("parcours", "Parcours d'un élève"),
    ("parcoursup", "Parcoursup"),
    ("admissions", "Admissions"),
    ("devenir", "Devenir des anciens"),
    ("parametrage", "Paramétrage"),
    ("affelnet", "Affelnet"),
    ("sans_solution", "Sans solution et réorientation"),
];

#[component]
pub fn PageOrientation() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Orientation"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Orientation".to_string()
            sous_titre="Plan d'orientation par niveau, activités, rencontres obligatoires (3e, 2de) et entretiens.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Sections/> }.into_any(),
        }}
    }
}

#[component]
fn Sections() -> impl IntoView {
    // Sans le droit de gérer, on est le professeur principal : le suivi et le parcours de ses élèves.
    let gestion = crate::noyau::coquille::use_droits_moteur()
        .with_untracked(|m| m.a_etablissement("orientation.gerer"));
    // La psychologue ne voit que le partage de ses entretiens (le serveur juge chaque appel).
    let psy = crate::noyau::coquille::use_droits_moteur()
        .with_untracked(|m| m.a_etablissement("suivi.psy.saisir"));
    let section = RwSignal::new(
        if gestion {
            "plan"
        } else if psy {
            "psy"
        } else {
            "suivi"
        }
        .to_string(),
    );
    let onglets = SECTIONS
        .iter()
        .filter(|(c, _)| {
            if *c == "psy" {
                psy
            } else {
                gestion || (!psy && matches!(*c, "suivi" | "parcours" | "entretiens"))
            }
        })
        .map(|(c, l)| OptionSegment::new(*c, *l))
        .collect::<Vec<_>>();
    view! {
        <Segmente nom="ori-section" legende="Section" options=onglets valeur=section/>
        {move || match section.get().as_str() {
            "psy" => view! { <psy::FaitsPsy/> }.into_any(),
            "activites" => view! { <activites::Activites/> }.into_any(),
            "rencontres" => view! { <rencontres::Rencontres/> }.into_any(),
            "entretiens" => view! { <entretiens::Entretiens/> }.into_any(),
            "affelnet" => view! { <affelnet::Affelnet/> <gestes::AffectationDossier/> }.into_any(),
            "sans_solution" => view! { <sans_solution::SansSolution/> }.into_any(),
            "suivi" => view! { <suivi::Suivi/> }.into_any(),
            "parcoursup" => view! { <parcoursup::Parcoursup/> }.into_any(),
            "admissions" => view! { <admissions::Admissions/> }.into_any(),
            "parametrage" => view! { <parametrage::Parametrage/> }.into_any(),
            "devenir" => view! { <devenir::Devenir/> }.into_any(),
            "parcours" => view! { <suivi::Parcours/> }.into_any(),
            _ => view! { <plan::Plan/> }.into_any(),
        }}
    }
}
