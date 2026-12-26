//! `/web/direction/modules` (MS3) : fermer ce que l'établissement n'utilise pas, dire si un module est en usage réel, en doublon ou
//! en simple suivi. Un module fermé reste lisible : rien n'est effacé.

use ent_types::mise_en_service::*;
use ent_web_ui::{Badge, Bouton, Case, EnTetePage, Selection, Squelette, Taille, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::portail::use_portail;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageModules() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().modules_etablissement().await }
    });
    let portail = use_portail();
    // Le menu et les bandeaux suivent tout de suite.
    let recharger = Callback::new(move |_| {
        version.update(|v| *v += 1);
        if let Some(p) = portail {
            p.rafraichir();
        }
    });
    view! {
        <Title text="Modules"/>
        <EnTetePage
            surtitre="Mise en service".to_string()
            titre="Modules".to_string()
            sous_titre="Tout est ouvert au départ. Fermez ce que vous n'utilisez pas : le menu s'allège, rien n'est effacé.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des modules…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="mes-modules">
                    {l.into_iter().map(|m| view! { <Module m=m recharger=recharger/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Module(m: ModuleVue, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let code = StoredValue::new(m.code.clone());
    let actif = m.actif;
    let regime = RwSignal::new(m.regime.clone());
    let essai = RwSignal::new(m.essai);
    let regler = move |actif: bool| {
        let b = ReglerModule { actif, regime: regime.get_untracked(), essai: essai.get_untracked() };
        ecriture.lancer(async move {
            session::client().module_regler(&code.get_value(), &b).await?;
            Ok("Module enregistré.".to_string())
        });
    };
    let badge = if !actif {
        ("Fermé", TonEtat::Neutre)
    } else {
        match m.regime.as_str() {
            "doublon" => ("Doublon", TonEtat::Avertissement),
            "suivi" => ("Suivi", TonEtat::Info),
            _ => ("Usage réel", TonEtat::Ok),
        }
    };
    let options: Vec<(String, String)> = REGIMES.iter().map(|(c, l)| ((*c).into(), (*l).into())).collect();
    let trace = m.modifie_le.map(|le| format!("Réglé le {} par {}.", date_heure_paris(le), m.modifie_par.unwrap_or_default()));
    let bouton = if actif { "Fermer" } else { "Rouvrir" };
    let accessible = format!("{bouton} le module {}", m.titre);
    let (id_regime, id_essai) = (format!("mod-regime-{}", m.code), format!("mod-essai-{}", m.code));
    view! {
        <li class="mes-module">
            <div class="mes-porte__tete">
                <h2 class="mes-module__titre">{m.titre}</h2>
                <Badge libelle=badge.0 ton=badge.1/>
                {m.essai.then(|| view! { <Badge libelle="Essai" ton=TonEtat::Info/> })}
            </div>
            <p class="texte-attenue">{m.description}</p>
            {trace.map(|t| view! { <p class="texte-attenue">{t}</p> })}
            <RetourEcriture ecriture=ecriture/>
            <div class="mac-liens">
                {m.fermable.then(|| view! {
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=accessible
                        en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| regler(!actif))>{bouton}</Bouton>
                })}
            </div>
            {actif.then(|| view! {
                <details class="mac-details">
                    <summary>"Usage réel, doublon ou suivi"</summary>
                    <Selection id=id_regime libelle="Régime" valeur=regime options=options
                        aide="En doublon ou en suivi, un bandeau le rappelle sur chaque écran du module."/>
                    <Case id=id_essai libelle="Module à l'essai (affiche « Essai »)" coche=essai/>
                    <p><Bouton taille=Taille::Compacte on_click=Callback::new(move |_| regler(true))>"Enregistrer"</Bouton></p>
                </details>
            })}
        </li>
    }
}
