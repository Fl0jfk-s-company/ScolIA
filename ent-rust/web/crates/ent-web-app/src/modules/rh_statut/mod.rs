//! Ressources humaines : rapports (RH9), régimes et engagements (RH23), états aux payeurs (RH24), contrats publics
//! (RH25) et agents de la collectivité (RH26). Chaque section n'apparaît qu'avec le droit correspondant ; le serveur
//! reste l'autorité (un 403 est affiché tel quel).

pub mod collectivite;
pub mod engagements;
pub mod etats;
pub mod modele;
pub mod publics;
pub mod rapports;
pub mod regimes;

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::paie_rh_listes::EngagementNommeDto;
use ent_web_ui::{AccesRefuse, EnTetePage};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::telechargement::enregistrer_telechargement;

/// Au moins une des actions.
pub(crate) fn a_l_un(moteur: &DroitsMoteur, actions: &[&str]) -> bool {
    actions.iter().any(|a| moteur.a(a))
}

/// En-tête et garde commune : personnel avec au moins un des droits de la page.
#[component]
pub(crate) fn Page(
    titre: &'static str,
    sous_titre: &'static str,
    actions: &'static [&'static str],
    children: ChildrenFn,
) -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let autorise = Memo::new(move |_| droits.get().personnel && a_l_un(&moteur.get(), actions));
    view! {
        <Title text=titre/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre=titre.to_string()
            sous_titre=sous_titre.to_string()
        />
        {move || if autorise.get() {
            children().into_any()
        } else {
            view! { <AccesRefuse message="Vos droits ne donnent pas accès à cette page."/> }.into_any()
        }}
    }
}

/// « Nom (nature) » d'un engagement, sinon « Agent non listé » : jamais un identifiant à l'écran.
pub(crate) fn noms_engagements(l: &[EngagementNommeDto]) -> HashMap<Uuid, String> {
    l.iter()
        .map(|e| {
            (
                e.engagement_id,
                format!(
                    "{} ({})",
                    e.nom,
                    modele::libelle(&modele::NATURES_ENGAGEMENT, &e.nature)
                ),
            )
        })
        .collect()
}

pub(crate) fn nom_de(noms: &HashMap<Uuid, String>, id: Uuid) -> String {
    noms.get(&id)
        .cloned()
        .unwrap_or_else(|| "Agent non listé".to_string())
}

/// Agents distincts (identifiant d'agent, nom), pour les listes de choix.
pub(crate) fn options_agents(l: &[EngagementNommeDto]) -> Vec<(String, String)> {
    let mut vus = std::collections::HashSet::new();
    std::iter::once((String::new(), "Choisir un agent".to_string()))
        .chain(
            l.iter()
                .filter(|e| vus.insert(e.agent_id))
                .map(|e| (e.agent_id.to_string(), e.nom.clone())),
        )
        .collect()
}

pub(crate) fn options_engagements(l: &[EngagementNommeDto]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir un engagement".to_string()))
        .chain(l.iter().map(|e| {
            let libelle = format!(
                "{} ({}, {})",
                e.nom,
                modele::libelle(&modele::NATURES_ENGAGEMENT, &e.nature),
                modele::periode(e.du, e.au),
            );
            (e.engagement_id.to_string(), libelle)
        }))
        .collect()
}

/// Une saisie invalide est dite dans la zone d'erreur commune, sans rien envoyer.
pub(crate) fn refuser(e: Ecriture, message: &str) {
    e.erreur.set(Some(message.to_string()));
}

pub(crate) fn date_saisie(s: RwSignal<String>) -> Option<NaiveDate> {
    modele::lire_date(&s.get_untracked())
}

pub(crate) fn exporter(e: Ecriture, nom: &str, contenu: &str) {
    if let Err(m) = enregistrer_telechargement(nom, "text/csv;charset=utf-8", contenu.as_bytes()) {
        e.erreur.set(Some(m));
    }
}
