//! Intervenants extérieurs (forums, ateliers, anciens élèves, professionnels) : fiche minimale, archivage, jamais de suppression.
//! Un intervenant n'a pas de compte et ne voit aucune donnée d'élève (R-OR6).

use ent_web_api::{IntervenantOri, SaisieIntervenantOri};
use ent_web_ui::{Badge, Bouton, Case, ChampTexte, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn opt(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|x| !x.is_empty())
}

#[component]
pub fn Intervenants() -> impl IntoView {
    let archives = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let a = archives.get();
        async move { session::client().ori_intervenants(a).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-iv">
            <h2 id="ori-iv" class="vs-section-titre">"Intervenants extérieurs"</h2>
            <Case id="ori-iv-archives" libelle="Afficher les intervenants archivés" coche=archives/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun intervenant" message="Ajoutez les professionnels et partenaires qui interviennent."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|i| view! { <Fiche i=i ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Nouvel intervenant"</summary>
                <Formulaire existant=None ecriture=ecriture/>
            </details>
        </section>
    }
}

#[component]
fn Fiche(i: IntervenantOri, ecriture: Ecriture) -> impl IntoView {
    let (id, archive) = (i.id, i.archive);
    view! {
        <details>
            <summary>
                <strong>{i.nom.clone()}</strong>
                {i.structure.clone().map(|s| view! { " (" {s} ")" })}
                {archive.then(|| view! { " " <Badge libelle="Archivé" ton=TonEtat::Neutre/> })}
            </summary>
            <Formulaire existant=Some(i) ecriture=ecriture/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_intervenant_archiver(id, !archive).await?;
                        Ok(if archive { "Intervenant restauré.".to_string() } else { "Intervenant archivé.".to_string() })
                    });
                })>{if archive { "Restaurer" } else { "Archiver" }}</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Formulaire(existant: Option<IntervenantOri>, ecriture: Ecriture) -> impl IntoView {
    let id = existant.as_ref().map(|i| i.id);
    let champ = |f: fn(&IntervenantOri) -> Option<String>| {
        RwSignal::new(existant.as_ref().and_then(f).unwrap_or_default())
    };
    let nom = RwSignal::new(existant.as_ref().map(|i| i.nom.clone()).unwrap_or_default());
    let structure = champ(|i| i.structure.clone());
    let domaine = champ(|i| i.domaine.clone());
    let courriel = champ(|i| i.courriel_pro.clone());
    let tel = champ(|i| i.telephone_pro.clone());
    let pre = id.map_or_else(|| "nouv".to_string(), |i| i.to_string());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = SaisieIntervenantOri {
            nom: nom.get_untracked().trim().to_string(),
            structure: opt(&structure.get_untracked()),
            domaine: opt(&domaine.get_untracked()),
            courriel_pro: opt(&courriel.get_untracked()),
            telephone_pro: opt(&tel.get_untracked()),
        };
        ecriture.lancer(async move {
            match id {
                Some(i) => {
                    session::client().ori_intervenant_modifier(i, &s).await?;
                    Ok("Intervenant enregistré.".to_string())
                }
                None => {
                    session::client().ori_intervenant_creer(&s).await?;
                    Ok("Intervenant créé.".to_string())
                }
            }
        });
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id=format!("ori-iv-{pre}-nom") libelle="Nom" valeur=nom requis=true/>
            <ChampTexte id=format!("ori-iv-{pre}-structure") libelle="Structure ou entreprise" valeur=structure/>
            <ChampTexte id=format!("ori-iv-{pre}-domaine") libelle="Domaine ou métier" valeur=domaine/>
            <ChampTexte id=format!("ori-iv-{pre}-courriel") libelle="Courriel professionnel" valeur=courriel genre="email"/>
            <ChampTexte id=format!("ori-iv-{pre}-tel") libelle="Téléphone professionnel" valeur=tel genre="tel"/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}
