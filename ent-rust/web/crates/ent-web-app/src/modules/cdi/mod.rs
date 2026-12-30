//! CDI (socle 45) : catalogue, fiche d'un document et ses exemplaires, comptoir de prêt et de retour, séries de classe,
//! réglages, « mes prêts » et vue de la famille.
//!
//! Routes d'`ent-api` utilisées, inchangées : `/cdi/*` (lots BIB0 à BIB4). L'écran n'ajoute aucune règle : droits,
//! module actif, plafonds de prêt, dérogations motivées, transitions de statut, doublons et verrous de version sont
//! jugés par le serveur ; ici on propose, on explique et on traduit les refus. Le jeton d'une carte n'est gardé
//! que le temps du passage au comptoir (effacé par « Terminer ») et n'est jamais affiché ni journalisé. Le code d'une carte émise
//! (`/cdi/cartes`) est affiché une seule fois puis effacé.
//!
//! Pages : `/web/cdi` (personnel, sections selon les droits), `/web/cdi/mes-prets` (tout compte), `/web/famille/cdi`
//! (famille : nombres et échéance seulement, aucun titre, R-CDI3).

mod annee;
mod avis;
mod catalogue;
mod comptoir;
mod emprunteur;
mod fonds;
mod fusion;
mod infos;
mod lieu;
mod manuels;
mod manuels_suivi;
mod modele;
mod periodiques;
mod pertes;
mod portail;
mod projets;
mod reglages;
mod series;

use ent_web_ui::{EnTetePage, EtatVide, OptionSegment, Segmente};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::droits_moteur::DroitsMoteur;
use modele::{section_valide, sections, DroitsCdi};

pub use emprunteur::{PageCdiFamille, PageMesPretsCdi};
pub use portail::PagePortailCdi;

/// Droits du moteur utiles au CDI (affichage seulement : le serveur décide).
fn droits_cdi(m: &DroitsMoteur) -> DroitsCdi {
    DroitsCdi {
        lire: m.a("cdi.lire"),
        cataloguer: m.a("cdi.cataloguer"),
        exemplaires: m.a("cdi.exemplaires"),
        preter: m.a("cdi.preter"),
        parametrer: m.a("cdi.parametrer"),
        localiser: m.a("assiduite.suivre"),
    }
}

/// Liste fermée `(code, libellé)` → options d'une `Selection`, avec en tête une option vide si `vide` est donné.
pub(crate) fn options_de(liste: &[(&str, &str)], vide: Option<&str>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    if let Some(l) = vide {
        v.push((String::new(), l.to_string()));
    }
    v.extend(
        liste
            .iter()
            .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
    );
    v
}

#[component]
pub fn PageCdi() -> impl IntoView {
    let moteur = use_droits_moteur();
    let section = RwSignal::new("catalogue".to_string());
    view! {
        <Title text="CDI"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="CDI".to_string()
            sous_titre="Catalogue, prêts et retours, séries de classe.".to_string()
        />
        {move || {
            let d = droits_cdi(&moteur.get());
            let proposees = sections(d);
            if proposees.is_empty() {
                return view! {
                    <EtatVide
                        titre="Aucune rubrique du CDI n'est ouverte à votre profil."
                        message="Si vos droits sont en cours de chargement, patientez un instant."
                    />
                }
                .into_any();
            }
            let options: Vec<OptionSegment> = proposees.iter().map(|(c, l)| OptionSegment::new(*c, *l)).collect();
            view! {
                <div class="cdi-onglets">
                    <Segmente nom="cdi-section" legende="Rubrique" options=options valeur=section/>
                </div>
                {move || match section_valide(d, &section.get()) {
                    "comptoir" => view! { <comptoir::Comptoir droits=d/> }.into_any(),
                    "annee" => view! { <annee::Annee droits=d/> }.into_any(),
                    "bilan" => view! { <infos::Bilan droits=d/> }.into_any(),
                    "avis" => view! { <avis::Avis parametrer=d.parametrer/> }.into_any(),
                    "pertes" => view! { <pertes::Pertes droits=d/> }.into_any(),
                    "fonds" => view! { <fonds::Fonds cataloguer=d.cataloguer/> }.into_any(),
                    "periodiques" => view! { <periodiques::Periodiques cataloguer=d.cataloguer/> }.into_any(),
                    "manuels" => view! { <manuels::Manuels cataloguer=d.cataloguer/> }.into_any(),
                    "lieu" => view! { <lieu::Presences droits=d/> }.into_any(),
                    "series" => view! { <series::SeriesClasse/> }.into_any(),
                    "portail" => view! { <portail::Portail/> }.into_any(),
                    "mes-prets" => view! { <emprunteur::MesPrets/> }.into_any(),
                    "reglages" => view! { <reglages::Reglages/> }.into_any(),
                    _ => view! { <catalogue::Catalogue droits=d/> }.into_any(),
                }}
            }
            .into_any()
        }}
    }
}
