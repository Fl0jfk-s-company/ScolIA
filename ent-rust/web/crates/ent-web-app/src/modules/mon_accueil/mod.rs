//! **Mon accueil** (socle 29, lots P8 à P13) : ordre des tuiles, mode discret, langue, assistant et mesure ; rappels
//! personnels ; signalements ; et, pour qui en a le droit, l'accueil proposé à chaque profil. Le serveur décide de tout.

mod gestion;
pub mod modele;
mod rappels;
mod retours;

pub use gestion::PageGestionAccueils;
pub use rappels::PageMesRappels;
pub use retours::{PageRetoursATraiter, PageSignaler};

use ent_types::portail_perso::{EnregistrerPreferences, PreferencesPortail, TuilePreference};
use ent_web_ui::{Bouton, Case, EnTetePage, LienBouton, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::portail::use_portail;
use crate::noyau::{navigation, session};

/// Liste ordonnable au clavier : monter, descendre, et masquer quand `masquer` est vrai.
#[component]
pub(crate) fn OrdreTuiles(tuiles: RwSignal<Vec<TuilePreference>>, masquer: bool) -> impl IntoView {
    view! {
        <ol class="mac-tuiles">
            {move || {
                let l = tuiles.get();
                let total = l.len();
                l.into_iter().enumerate().map(|(i, t)| {
                    let titre = t.titre.clone();
                    let etat = if t.masquee { "Montrer" } else { "Masquer" };
                    let (monter, descendre) = (i == 0, i + 1 == total);
                    let (l_monter, l_descendre, l_masquer) = (
                        format!("Monter {titre}"),
                        format!("Descendre {titre}"),
                        format!("{etat} {titre}"),
                    );
                    let montrer_bouton = masquer && t.masquable;
                    let imposee = masquer && !t.masquable;
                    view! {
                        <li class="mac-tuile" class:mac-tuile--masquee=t.masquee>
                            <span class="mac-tuile__titre">
                                {titre}
                                {t.masquee.then(|| view! { <span class="texte-attenue">" (masquée)"</span> })}
                                {imposee.then(|| view! { <span class="texte-attenue">" (toujours affichée)"</span> })}
                            </span>
                            <span class="mac-tuile__actions">
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire desactive=Signal::stored(monter)
                                    libelle_accessible=l_monter
                                    on_click=Callback::new(move |_| tuiles.update(|l| modele::deplacer(l, i, true)))>"↑"</Bouton>
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire desactive=Signal::stored(descendre)
                                    libelle_accessible=l_descendre
                                    on_click=Callback::new(move |_| tuiles.update(|l| modele::deplacer(l, i, false)))>"↓"</Bouton>
                                {masquer.then(|| {
                                    let texte = if t.epinglee { "Désépingler" } else { "Épingler" };
                                    view! {
                                        <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=format!("{texte} {}", t.titre)
                                            on_click=Callback::new(move |_| tuiles.update(|l| modele::epingler(l, i)))>
                                            {texte}
                                        </Bouton>
                                    }
                                })}
                                {(montrer_bouton && !t.epinglee).then(|| view! {
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=l_masquer
                                        on_click=Callback::new(move |_| tuiles.update(|l| modele::basculer(l, i)))>{etat}</Bouton>
                                })}
                            </span>
                        </li>
                    }
                }).collect_view()
            }}
        </ol>
    }
}

#[component]
pub fn PageMonAccueil() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().portail_preferences().await }
    });
    let portail = use_portail();
    let recharger = Callback::new(move |_| {
        version.update(|v| *v += 1);
        if let Some(p) = portail {
            p.rafraichir();
        }
    });
    view! {
        <Title text="Mon accueil"/>
        <EnTetePage
            surtitre="Compte".to_string()
            titre="Mon accueil".to_string()
            sous_titre="Ce que vous voyez en arrivant, et dans quel ordre.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de vos réglages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(p)) => view! { <Reglages prefs=p recharger=recharger/> }.into_any(),
        }}
        <MesEtablissements/>
        <p class="mac-liens">
            <LienBouton href=navigation::MES_RAPPELS variante=Variante::Secondaire>"Mes rappels"</LienBouton>
            <LienBouton href=navigation::SIGNALER variante=Variante::Secondaire>"Signaler un problème ou proposer une idée"</LienBouton>
        </p>
    }
}

#[component]
fn Reglages(prefs: PreferencesPortail, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let tuiles = RwSignal::new(prefs.tuiles);
    let discret = RwSignal::new(prefs.mode_discret);
    let langue = RwSignal::new(prefs.langue);
    let ia_exclue = RwSignal::new(prefs.ia_exclue);
    let mesure_refusee = RwSignal::new(prefs.mesure_refusee);
    let personnalise = prefs.personnalise;
    let choix_langue: Vec<(String, String)> =
        prefs.langues.into_iter().map(|l| (l.code, l.nom)).collect();
    let plusieurs_langues = choix_langue.len() > 1;
    let options_langue = StoredValue::new(choix_langue);
    let envoyer = move |ordre: Option<Vec<TuilePreference>>, message: &'static str| {
        let b = EnregistrerPreferences {
            tuiles: ordre,
            mode_discret: Some(discret.get_untracked()),
            langue: plusieurs_langues.then(|| langue.get_untracked()),
            ia_exclue: Some(ia_exclue.get_untracked()),
            mesure_refusee: Some(mesure_refusee.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .portail_preferences_enregistrer(&b)
                .await?;
            Ok(message.to_string())
        });
    };
    let ordre_modifie = RwSignal::new(false);
    Effect::new(move |avant: Option<()>| {
        tuiles.track();
        if avant.is_some() {
            ordre_modifie.set(true);
        }
    });
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let ordre = ordre_modifie
            .get_untracked()
            .then(|| tuiles.get_untracked());
        envoyer(ordre, "Votre accueil est enregistré.");
    };
    view! {
        <form class="mac-formulaire" on:submit=enregistrer novalidate>
            <fieldset>
                <legend>"Ce qui s'affiche"</legend>
                {move || tuiles.with(Vec::is_empty).then(|| view! {
                    <p class="texte-attenue">"Votre accueil n'a pas de tuile à ranger pour le moment."</p>
                })}
                <OrdreTuiles tuiles=tuiles masquer=true/>
                {personnalise.then(|| view! {
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| envoyer(Some(Vec::new()), "Votre accueil suit à nouveau l'ordre de l'établissement."))>
                        "Revenir à l'ordre de l'établissement"
                    </Bouton>
                })}
            </fieldset>
            <fieldset>
                <legend>"Confidentialité"</legend>
                <Case id="mac-discret" libelle="Mode discret : l'accueil ne montre que des nombres, sans nom ni détail" coche=discret/>
                <Case id="mac-ia" libelle="Ne pas laisser l'assistant lire mon accueil" coche=ia_exclue/>
                <Case id="mac-mesure" libelle="Ne pas compter mes ouvertures d'écran (le comptage ne dit jamais qui)" coche=mesure_refusee/>
            </fieldset>
            {plusieurs_langues.then(|| view! {
                <fieldset>
                    <legend>"Langue"</legend>
                    <Selection id="mac-langue" libelle="Langue de l'accueil" valeur=langue options=options_langue.get_value()
                        aide="Les titres et les boutons de l'accueil sont traduits. Ce que l'établissement écrit reste dans la langue où il l'a écrit."/>
                </fieldset>
            })}
            <RetourEcriture ecriture=ecriture/>
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer"</Bouton>
        </form>
    }
}

/// Plusieurs établissements (P9) : une adresse par établissement, sans aucun nombre (l'un n'apprend rien de l'autre).
#[component]
fn MesEtablissements() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().portail_etablissements().await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if l.len() > 1 => view! {
                <section class="mac-section" aria-labelledby="mac-etabs">
                    <h2 id="mac-etabs">"Mes établissements"</h2>
                    <ul class="ui-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal"><span class="ui-liste__titre">{e.nom}</span></span>
                                {match (e.actuel, e.adresse) {
                                    (true, _) => view! { <span class="texte-attenue">"Vous y êtes"</span> }.into_any(),
                                    (false, Some(a)) => view! { <a href=a rel="noreferrer">"Ouvrir"</a> }.into_any(),
                                    (false, None) => view! { <span class="texte-attenue">"Adresse non renseignée"</span> }.into_any(),
                                }}
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
