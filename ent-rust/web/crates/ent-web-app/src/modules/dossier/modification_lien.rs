//! Modifier la nature, les dates et les droits d'un lien existant (ADM-31, ADM-33).

use ent_web_api::{LienBody, ResponsableDto};
use ent_web_ui::{
    use_notifications, Alerte, Bouton, Case, ChampTexte, Dialogue, Niveau, Selection, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::modele::nom_personne;
use crate::noyau::session;

#[component]
pub fn DialogueModifierLien(
    lien: RwSignal<Option<ResponsableDto>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, lien);
    view! {
        <Dialogue ouvert=ouvert titre="Modifier le lien" id="fiche-modifier-lien">
            {move || lien.get().map(|r| view! { <Formulaire r=r ouvert=ouvert recharger=recharger/> })}
        </Dialogue>
    }
}

#[component]
fn Formulaire(r: ResponsableDto, ouvert: RwSignal<bool>, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let nature = RwSignal::new(r.lien.clone());
    let garde = RwSignal::new(r.garde.clone().unwrap_or_default());
    let debut = RwSignal::new(r.date_debut.map(|d| d.to_string()).unwrap_or_default());
    let fin = RwSignal::new(r.date_fin.map(|d| d.to_string()).unwrap_or_default());
    let autorite = RwSignal::new(r.autorite_parentale);
    let notes = RwSignal::new(r.peut_voir_notes);
    let vs = RwSignal::new(r.peut_voir_vs);
    let justifier = RwSignal::new(r.peut_justifier_absence);
    let sorties = RwSignal::new(r.peut_autoriser_sorties);
    let erreur = RwSignal::new(None::<String>);
    let (lien_id, foyer_id) = (r.lien_id, r.foyer_id);
    let nom = nom_personne(&r.personne);
    let enregistrer = Callback::new(move |_| {
        let date = |s: String| -> Result<Option<chrono::NaiveDate>, ()> {
            match s.trim() {
                "" => Ok(None),
                v => v.parse().map(Some).map_err(|_| ()),
            }
        };
        let (Ok(date_debut), Ok(date_fin)) =
            (date(debut.get_untracked()), date(fin.get_untracked()))
        else {
            return erreur.set(Some("Date invalide.".into()));
        };
        let g = garde.get_untracked();
        let b = LienBody {
            personne_id: None,
            foyer_id,
            lien: nature.get_untracked(),
            autorite_parentale: autorite.get_untracked(),
            garde: (!g.is_empty()).then_some(g),
            date_debut,
            date_fin,
            peut_voir_notes: notes.get_untracked(),
            peut_voir_vs: vs.get_untracked(),
            peut_justifier_absence: justifier.get_untracked(),
            peut_autoriser_sorties: sorties.get_untracked(),
        };
        spawn_local(async move {
            match session::client().modifier_lien(lien_id, &b).await {
                Ok(()) => {
                    ouvert.set(false);
                    notifications.succes("Lien modifié.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    let natures: Vec<(String, String)> = [
        ("mere", "Mère"),
        ("pere", "Père"),
        ("tuteur", "Tuteur ou tutrice"),
        ("autre", "Autre responsable"),
    ]
    .iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .chain(
        (!["mere", "pere", "tuteur", "autre"].contains(&r.lien.as_str()))
            .then(|| (r.lien.clone(), r.lien.clone())),
    )
    .collect();
    let gardes: Vec<(String, String)> = [
        ("", "Non renseignée"),
        ("exclusive", "Exclusive"),
        ("alternee", "Alternée"),
        ("aucune", "Sans garde"),
    ]
    .iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect();
    view! {
        <p>{nom}</p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Selection id="lien-nature" libelle="Nature du lien" valeur=nature options=natures/>
        <Selection id="lien-garde" libelle="Garde" valeur=garde options=gardes/>
        <ChampTexte id="lien-debut" libelle="Début du lien (facultatif)" genre="date" valeur=debut/>
        <ChampTexte id="lien-fin" libelle="Fin du lien (facultatif)" genre="date" valeur=fin/>
        <Case id="lien-autorite" libelle="Autorité parentale" coche=autorite/>
        <Case id="lien-notes" libelle="Voit les notes" coche=notes/>
        <Case id="lien-vs" libelle="Voit la vie scolaire" coche=vs/>
        <Case id="lien-justifier" libelle="Justifie les absences" coche=justifier/>
        <Case id="lien-sorties" libelle="Autorise les sorties" coche=sorties/>
        <div class="ui-dialogue__actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
            <Bouton variante=Variante::Primaire on_click=enregistrer>"Enregistrer"</Bouton>
        </div>
    }
}
