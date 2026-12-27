//! `/web/etat-service` (socle 28, MS9) : incidents, maintenances, avis d'absence non partis ; et le bandeau posé en tête de
//! l'ENT quand quelque chose ne va pas. Les textes viennent de l'équipe ScolIA.

pub mod modele;

use ent_types::etat_service::{
    libelle_composant, libelle_gravite_incident, EtatService, Incident, Maintenance,
};
use ent_web_ui::{Alerte, Badge, Bouton, EnTetePage, LienBouton, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::composants_metier::avis_non_partis::ListeAvisNonPartis;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::portail::Portail;
use crate::noyau::temps::{date_heure_paris, date_heure_phrase};
use crate::noyau::{navigation, session};

/// Panne, ralentissement ou maintenance proche : une ligne, et la page qui dit tout.
#[component]
pub fn BandeauEtatService(portail: Portail, #[prop(into)] chemin: Signal<String>) -> impl IntoView {
    let bandeau = Memo::new(move |_| {
        portail
            .session
            .with(|s| s.as_ref().and_then(|s| s.service.clone()))
            .filter(|_| chemin.with(|c| c != navigation::ETAT_SERVICE))
    });
    move || {
        bandeau.get().map(|b| {
            let niveau = modele::niveau_bandeau(b.panne);
            view! {
                <div class="mes-regime">
                    <Alerte niveau=niveau titre=b.titre>
                        <p><a href=navigation::ETAT_SERVICE>"Voir l'état du service"</a></p>
                    </Alerte>
                </div>
            }
        })
    }
}

#[component]
pub fn PageEtatService() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().etat_service().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="État du service"/>
        <EnTetePage
            surtitre="Aide".to_string()
            titre="État du service".to_string()
            sous_titre="Ce qui ne va pas en ce moment, et les coupures prévues.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de l'état du service…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(e)) => view! { <Contenu etat=e recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(etat: EtatService, recharger: Callback<()>) -> impl IntoView {
    let (niveau, phrase) = modele::phrase_generale(&etat.en_cours);
    let rien_prevu = etat.maintenances.is_empty();
    let rien_passe = etat.passes.is_empty();
    let signaler = format!("{}?ecran=etat-service", navigation::SIGNALER);
    view! {
        {etat.avis.map(|a| view! { <ListeAvisNonPartis avis=a recharger=recharger/> })}
        <Alerte niveau=niveau titre=phrase/>
        {etat.en_cours.into_iter().map(|i| view! { <VueIncident incident=i/> }).collect_view()}
        <section class="mac-section" aria-labelledby="ets-prevu">
            <h2 id="ets-prevu">"Maintenances prévues"</h2>
            {rien_prevu.then(|| view! { <p class="texte-attenue">"Aucune coupure prévue."</p> })}
            <ul class="ui-liste">
                {etat.maintenances.into_iter().map(|m| view! { <LigneMaintenance m=m/> }).collect_view()}
            </ul>
        </section>
        <section class="mac-section" aria-labelledby="ets-passe">
            <h2 id="ets-passe">"Incidents des trois derniers mois"</h2>
            {rien_passe.then(|| view! { <p class="texte-attenue">"Aucun incident."</p> })}
            {etat.passes.into_iter().map(|i| view! { <VueIncident incident=i/> }).collect_view()}
        </section>
        {etat.peut_alerter.then(|| view! { <Alertes recues=etat.alerte recharger=recharger/> })}
        <p class="mac-liens">
            <LienBouton href=signaler variante=Variante::Secondaire>"Signaler un problème"</LienBouton>
        </p>
    }
}

#[component]
fn VueIncident(incident: Incident) -> impl IntoView {
    let ton = match incident.gravite.as_str() {
        _ if incident.fin_le.is_some() => TonEtat::Neutre,
        "panne" => TonEtat::Mal,
        "degrade" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    };
    let quand = modele::duree(incident.debut_le, incident.fin_le);
    view! {
        <article class="mac-retour">
            <div class="mac-retour__tete">
                <strong>{incident.titre}</strong>
                <Badge libelle=libelle_gravite_incident(&incident.gravite) ton=ton/>
                <span class="texte-attenue">{libelle_composant(&incident.composant)}</span>
            </div>
            <p class="texte-attenue">{quand}</p>
            {incident.points.into_iter().map(|p| view! {
                <p class="mac-retour__texte"><span class="texte-attenue">{format!("{} : ", date_heure_paris(p.le))}</span>{p.texte}</p>
            }).collect_view()}
            {incident.compte_rendu.map(|c| view! { <p class="mac-retour__texte"><strong>"Ce qui s'est passé : "</strong>{c}</p> })}
            {incident.donnees_touchees.then(|| view! {
                <p><strong>"Des données ont été touchées : l'établissement est informé séparément."</strong></p>
            })}
        </article>
    }
}

#[component]
fn LigneMaintenance(m: Maintenance) -> impl IntoView {
    let quand = format!(
        "Du {} au {}",
        date_heure_phrase(m.debut_le),
        date_heure_phrase(m.fin_le)
    );
    view! { <li class="ui-ligne"><span>{m.description}</span><span class="texte-attenue">{quand}</span></li> }
}

#[component]
fn Alertes(recues: bool, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let (phrase, bouton) = if recues {
        (
            "Vous recevez un courriel à chaque incident et à chaque maintenance.",
            "Ne plus recevoir ces courriels",
        )
    } else {
        (
            "Soyez prévenu par courriel des incidents et des maintenances.",
            "Me prévenir par courriel",
        )
    };
    view! {
        <section class="mac-section" aria-labelledby="ets-alerte">
            <h2 id="ets-alerte">"Être prévenu"</h2>
            <p>{phrase}</p>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().etat_service_alerte(!recues).await?;
                    Ok("C'est enregistré.".to_string())
                }))>{bouton}</Bouton>
        </section>
    }
}
