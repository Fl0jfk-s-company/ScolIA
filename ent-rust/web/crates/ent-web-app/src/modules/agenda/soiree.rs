//! Campagnes de rendez-vous (AG5) : « ma soirée » de l'hôte, planning à imprimer et duplication.

use ent_types::agenda::LigneSoiree;
use ent_web_ui::{Bouton, ChampTexte, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_heure_paris;

fn echapper(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Une ligne lisible : heure, élève, salle ou modalité.
pub fn ligne_soiree(l: &LigneSoiree) -> String {
    let lieu = match (l.modalite.as_str(), &l.salle) {
        ("visio", _) => "visio".to_string(),
        ("telephone", _) => "téléphone".to_string(),
        (_, Some(s)) => s.clone(),
        _ => "sur place".to_string(),
    };
    format!(
        "{} · {} · {lieu}",
        date_heure_paris(l.debut),
        l.eleve_nom.as_deref().unwrap_or("élève non précisé"),
    )
}

/// Page autonome à imprimer, un tableau par soirée (tout est échappé).
pub fn planning_a_imprimer(titre: &str, lignes: &[LigneSoiree]) -> String {
    let corps: String = lignes
        .iter()
        .map(|l| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                echapper(&date_heure_paris(l.debut)),
                echapper(l.hote_nom.as_deref().unwrap_or("")),
                echapper(l.eleve_nom.as_deref().unwrap_or("")),
                echapper(l.salle.as_deref().unwrap_or("")),
            )
        })
        .collect();
    format!(
        "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><title>Planning</title>\
         <style>body{{font-family:sans-serif}}table{{width:100%;border-collapse:collapse}}\
         td,th{{border:1px solid #000;padding:6px;text-align:left}}</style><h1>{}</h1>\
         <table><caption>Planning</caption><tr><th scope=\"col\">Heure</th><th scope=\"col\">Personnel</th><th scope=\"col\">Élève</th><th scope=\"col\">Salle</th></tr>{corps}</table></html>",
        echapper(titre),
    )
}

/// Mes rendez-vous à venir des campagnes, pour l'hôte (rien ne s'affiche s'il n'y en a pas).
#[component]
pub fn MaSoiree() -> impl IntoView {
    let lignes =
        LocalResource::new(|| async { session::client().agenda_campagne_ma_soiree().await });
    view! {
        {move || lignes.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="agd-rdv">
                <h2>{format!("Mes rendez-vous de campagne à venir ({})", l.len())}</h2>
                <ul class="ui-liste">
                    {l.iter().map(|x| view! { <li class="ui-liste__element">{ligne_soiree(x)}</li> }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// Organisateur : imprimer le planning d'une campagne, ou la reprendre pour une nouvelle.
#[component]
pub fn SuitesCampagne(campagne: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let copie = RwSignal::new(format!("{nom} (copie)"));
    let titre = StoredValue::new(nom);
    view! {
        <p>
            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let l = session::client().agenda_campagne_planning(campagne).await?;
                    let page = titre.with_value(|t| planning_a_imprimer(t, &l));
                    Ok(match enregistrer_telechargement("planning.html", "text/html;charset=utf-8", page.as_bytes()) {
                        Ok(()) => "Planning téléchargé : ouvrez-le pour l'imprimer.".to_string(),
                        Err(e) => e,
                    })
                }))>
                "Planning à imprimer"
            </Bouton>
        </p>
        <details>
            <summary>"Reprendre pour une nouvelle campagne"</summary>
            <ChampTexte id=format!("camp-{campagne}-copie") libelle="Nom de la nouvelle campagne" valeur=copie/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let n = copie.get_untracked();
                    ecriture.lancer(async move {
                        session::client().agenda_campagne_dupliquer(campagne, &n).await?;
                        Ok("Campagne copiée en brouillon : générez ses créneaux.".to_string())
                    });
                })>
                "Copier avec les mêmes personnels"
            </Bouton>
        </details>
    }
}
