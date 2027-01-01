//! Réunions (AG7) : délais de convocation réglables par type et feuille d'émargement à imprimer.

use ent_types::agenda_reunion::*;
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

fn echapper(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// La feuille d'émargement, page autonome à imprimer (les noms et le titre sont échappés).
pub fn feuille_emargement(d: &ReunionDetail) -> String {
    let lignes: String = d
        .participants
        .iter()
        .map(|p| {
            format!(
                "<tr><td>{}</td><td></td><td></td></tr>",
                echapper(p.nom.as_deref().unwrap_or("(sans nom)"))
            )
        })
        .collect();
    let lieu = d
        .lieu
        .as_deref()
        .map(|l| format!(" · {}", echapper(l)))
        .unwrap_or_default();
    format!(
        "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><title>Émargement</title>\
         <style>body{{font-family:sans-serif}}table{{width:100%;border-collapse:collapse}}\
         td,th{{border:1px solid #000;padding:10px;text-align:left}}</style>\
         <h1>{}</h1><p>{}{lieu}</p>\
         <table><caption>Émargement</caption><tr><th scope=\"col\">Nom</th><th scope=\"col\">Signature</th><th scope=\"col\">Observation</th></tr>{lignes}</table></html>",
        echapper(&d.titre),
        d.jour.format("%d/%m/%Y"),
    )
}

#[component]
pub fn FeuilleEmargement(d: ReunionDetail) -> impl IntoView {
    let page = StoredValue::new(feuille_emargement(&d));
    let erreur = RwSignal::new(None::<String>);
    view! {
        <p>
            <Bouton
                variante=Variante::Discret
                on_click=Callback::new(move |_| {
                    let resultat = page.with_value(|p| {
                        enregistrer_telechargement("emargement.html", "text/html;charset=utf-8", p.as_bytes())
                    });
                    erreur.set(resultat.err());
                })
            >
                "Feuille d'émargement à imprimer"
            </Bouton>
        </p>
        {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
    }
}

#[component]
pub fn ReglagesDelais() -> impl IntoView {
    let delais = LocalResource::new(|| async { session::client().reunion_delais().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| delais.refetch()));
    view! {
        <details>
            <summary>"Délais de convocation"</summary>
            <p class="texte-attenue">
                "En jours avant la réunion. 0 : aucun délai. Le délai d'urgence, facultatif, permet de convoquer plus tard avec un motif."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || delais.get().and_then(Result::ok).map(|liste| {
                liste
                    .into_iter()
                    .map(|d| view! { <LigneDelai d=d ecriture=ecriture/> })
                    .collect_view()
            })}
        </details>
    }
}

#[component]
fn LigneDelai(d: DelaiReunion, ecriture: Ecriture) -> impl IntoView {
    let code = d.type_reunion.clone();
    let libelle = TYPES_REUNION
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code.clone(), |(_, l)| l.to_string());
    let jours = RwSignal::new(d.delai_jours.to_string());
    let urgence = RwSignal::new(d.urgence_jours.map(|u| u.to_string()).unwrap_or_default());
    let type_reunion = StoredValue::new(code.clone());
    view! {
        <form on:submit=move |ev| {
            ev.prevent_default();
            let (Ok(delai_jours), urgence_saisie) =
                (jours.get_untracked().trim().parse::<i16>(), urgence.get_untracked())
            else {
                ecriture.manque("Indiquez un nombre de jours.");
                return;
            };
            let n = DelaiReunion {
                type_reunion: type_reunion.get_value(),
                delai_jours,
                urgence_jours: urgence_saisie.trim().parse::<i16>().ok(),
            };
            ecriture.lancer(async move {
                session::client().reunion_delai_regler(&n).await?;
                Ok("Délai enregistré.".to_string())
            });
        }>
            <fieldset>
                <legend>{libelle}</legend>
                <ChampTexte id=format!("reu-delai-{code}") libelle="Délai (jours)" genre="number" valeur=jours/>
                <ChampTexte id=format!("reu-urgence-{code}") libelle="En urgence (jours)" genre="number" valeur=urgence/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </fieldset>
        </form>
    }
}
