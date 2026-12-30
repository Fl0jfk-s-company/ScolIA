//! L'assistant par domaine (`/web/assistant/metiers`) : la liste vient du serveur (droits, ouverture par l'établissement) ; chaque fonction
//! demande au plus un choix (élève, boîte) et un texte. La réponse est rendue en texte, jamais gardée.

use ent_web_api::ia_types::{
    ChoixMetierIaDto, DemandeMetierIaBody, MetierIaDto, ReponseTacheIaDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{self, metier_incomplet, par_domaine};
use super::MENTION;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMetiersIa() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ia_metiers().await });
    let choisi = RwSignal::new(None::<MetierIaDto>);
    view! {
        <Title text="L'assistant par domaine"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="L'assistant par domaine".to_string()
            sous_titre="Des réponses calculées par l'ENT avec vos droits, et des brouillons de texte à relire. L'assistant n'écrit et n'envoie rien à votre place.".to_string()
        />
        <Alerte niveau=Niveau::Info titre=MENTION.to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien pour l'instant" message="L'assistant est coupé, ou aucune fonction ne vous est ouverte."/>
            }.into_any(),
            Some(Ok(l)) => par_domaine(&l).into_iter().map(|(domaine, metiers)| view! {
                <section class="classe-section ia-section">
                    <h2>{domaine}</h2>
                    <ul>
                        {metiers.into_iter().map(|m| {
                            let pour_clic = m.clone();
                            view! {
                                <li>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(pour_clic.clone())))>
                                        {m.libelle.clone()}
                                    </Bouton>
                                    <span>{format!(" {}", m.description)}</span>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }).collect_view().into_any(),
        }}
        {move || choisi.get().map(|m| view! { <Formulaire metier=m/> })}
    }
}

#[component]
fn Formulaire(metier: MetierIaDto) -> impl IntoView {
    let cible = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<ReponseTacheIaDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));

    // Nouvelle recherche : l'élève choisi avant n'est plus à l'écran, il ne doit pas rester la cible.
    Effect::new(move |avant: Option<String>| {
        let q = recherche.get();
        if avant.is_some_and(|a| a != q) {
            cible.set(String::new());
            reponse.set(None);
        }
        q
    });

    let code = metier.code.clone();
    let type_cible = metier.cible.clone();
    let choix = LocalResource::new(move || {
        let (code, type_cible, q) = (code.clone(), type_cible.clone(), recherche.get());
        async move {
            // Une boîte se liste d'emblée ; un élève se cherche (deux lettres au moins).
            if type_cible == "aucune" || (type_cible == "eleve" && q.trim().chars().count() < 2) {
                return Ok(Vec::<ChoixMetierIaDto>::new());
            }
            session::client().ia_metier_choix(&code, q.trim()).await
        }
    });

    let pour_envoi = metier.clone();
    let envoyer = move |_| {
        if let Some(m) = metier_incomplet(&pour_envoi, &cible.get(), &texte.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = DemandeMetierIaBody {
            cible: cible.get().parse().ok(),
            texte: texte.get().trim().to_string(),
        };
        let code = pour_envoi.code.clone();
        reponse.set(None);
        ecriture.lancer(async move {
            session::client()
                .ia_metier_lancer(&code, &b)
                .await
                .map_err(modele::erreur_assistant)
                .map(|r| {
                    reponse.set(Some(r));
                    "Réponse prête.".to_string()
                })
        });
    };

    let avec_cible = metier.cible != "aucune";
    let eleve = metier.cible == "eleve";
    let saisie = metier.saisie.clone();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-metier">
            <h2 id="ia-metier">{metier.libelle.clone()}</h2>
            {eleve.then(|| view! {
                <ChampTexte id="ia-recherche".to_string() libelle="Nom de l'élève".to_string() valeur=recherche/>
            })}
            {avec_cible.then(|| view! {
                {move || match choix.get() {
                    None => view! { <Squelette lignes=1 libelle="Recherche…"/> }.into_any(),
                    Some(Err(e)) => view! {
                        <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/>
                    }.into_any(),
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Choisir…".to_string())];
                        options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                        view! {
                            <Selection id="ia-cible".to_string() libelle=if eleve { "Élève".to_string() } else { "Boîte".to_string() } valeur=cible options=options/>
                        }.into_any()
                    }
                }}
            })}
            {saisie.map(|libelle| view! {
                <ZoneTexte id="ia-metier-texte".to_string() libelle=libelle valeur=texte requis=true
                    aide="N'y mettez ni donnée de santé ni mot de passe. Le texte n'est pas gardé.".to_string()/>
            })}
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>
                "Lancer"
            </Bouton>
        </section>
        {move || reponse.get().map(|r| view! {
            <section class="classe-section ia-section" aria-live="polite">
                <h2>{if r.mode == "avec_modele" { "Proposition à relire " } else { "Calculé par l'ENT " }}
                    {(r.mode == "avec_modele").then(|| view! { <Badge libelle="Généré automatiquement" ton=TonEtat::Info/> })}
                </h2>
                // Texte seulement : jamais de HTML venu du modèle.
                <p class="ia-reponse" style="white-space: pre-wrap">{r.texte.clone()}</p>
                <p class="ia-mention">{r.mention.clone()}</p>
                {r.journal_id.map(|id| view! { <super::copilote::Avis journal_id=id/> })}
            </section>
        })}
    }
}
