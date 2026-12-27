//! Côté famille (ou élève majeur) : choix alimentaires non médicaux (lot R7) et demandes de remise (lot R6). Placé
//! sous le calendrier des repas. Aucune case n'est cochée d'avance.

use ent_web_api::repas_gestion::PreferencesEleveDto;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::{libelle, lire_date, options};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_longue;

const CODES: [&str; 4] = ["vegetarien", "sans_viande", "sans_porc", "sans_poisson"];

#[component]
pub fn PreferencesEtRemises(eleve: Uuid) -> impl IntoView {
    view! {
        <details>
            <summary>"Choix alimentaires et remises"</summary>
            <Preferences eleve=eleve/>
            <Remises eleve=eleve/>
        </details>
    }
}

#[component]
fn Preferences(eleve: Uuid) -> impl IntoView {
    let actuelles = LocalResource::new(move || async move {
        session::client().repas_preferences_eleve(eleve).await
    });
    view! {
        {move || match actuelles.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            // Élève mineur : la déclaration revient à la famille, rien n'est proposé.
            Some(Err(_)) => ().into_any(),
            Some(Ok(p)) if !p.actives && p.codes.is_empty() => ().into_any(),
            Some(Ok(p)) => view! { <Formulaire eleve=eleve p=p/> }.into_any(),
        }}
    }
}

#[component]
fn Formulaire(eleve: Uuid, p: PreferencesEleveDto) -> impl IntoView {
    let coches: [RwSignal<bool>; 4] =
        std::array::from_fn(|i| RwSignal::new(p.codes.iter().any(|c| c == CODES[i])));
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let enregistrer = Callback::new(move |_| {
        let codes: Vec<String> = (0..4)
            .filter(|i| coches[*i].get_untracked())
            .map(|i| CODES[i].to_string())
            .collect();
        ecriture.lancer(async move {
            session::client()
                .repas_preferences_poser(eleve, &codes)
                .await?;
            Ok("Choix enregistrés.".to_string())
        });
    });
    view! {
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Choix alimentaires (vus de la seule restauration)"</legend>
            <p class="texte-attenue">"Ce n'est pas un droit à un plat de remplacement. Une allergie se signale à l'infirmerie, pas ici."</p>
            {(0..4).map(|i| view! { <Case id=format!("pref-{eleve}-{i}") libelle=libelle(CODES[i]).to_string() coche=coches[i]/> }).collect_view()}
        </fieldset>
        <Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer les choix"</Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn Remises(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().repas_remises_eleve(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new("absence_justifiee".to_string());
    let erreur = RwSignal::new(None::<String>);
    let demander = Callback::new(move |_| {
        let (Ok(d), Ok(a)) = (
            lire_date(&du.get_untracked()),
            lire_date(&au.get_untracked()),
        ) else {
            erreur.set(Some("Indiquez les deux dates.".to_string()));
            return;
        };
        erreur.set(None);
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .repas_remise_demander(eleve, d, a, &m)
                .await?;
            Ok(
                "Demande envoyée. Gardez le justificatif : la comptabilité peut le demander."
                    .to_string(),
            )
        });
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(_)) => ().into_any(),
            Some(Ok(l)) => view! {
                <h3>"Demander une remise de repas"</h3>
                <ul class="ui-liste">
                    {l.into_iter().map(|r| view! {
                        <li class="ui-liste__element">
                            {format!("Du {} au {} : {}", date_longue(r.du), date_longue(r.au), libelle(&r.statut))}
                        </li>
                    }).collect_view()}
                </ul>
                <ChampTexte id=format!("rem-du-{eleve}") libelle="Du" genre="date" valeur=du/>
                <ChampTexte id=format!("rem-au-{eleve}") libelle="Au" genre="date" valeur=au
                    erreur=Signal::derive(move || erreur.get())/>
                <Selection id=format!("rem-motif-{eleve}") libelle="Motif" valeur=motif
                    options=options(&["absence_justifiee", "stage", "depart", "autre"])/>
                <Bouton variante=Variante::Secondaire on_click=demander>"Demander la remise"</Bouton>
                <RetourEcriture ecriture=ecriture/>
            }.into_any(),
        }}
    }
}
