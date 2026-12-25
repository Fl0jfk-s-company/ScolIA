//! « Mes variables du mois » (`/web/rh/mes-variables`) : le salarié voit les éléments variables qui le concernent et peut
//! en contester un tant que la période est ouverte. Le serveur ne rend que les siens (404 à qui n'a pas de fiche).

use ent_types::paie_rh::{PeriodeDto, VariableDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    libelle_etat_periode, libelle_etat_variable, libelle_mois_annee, libelle_source, motif_valide,
    peut_contester, phrase_quantite, ton_variable,
};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMesVariables() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mes variables de paie"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Mes variables de paie".to_string()
            sous_titre="Les éléments du mois qui entrent dans votre paie : heures, absences, retenues, primes. Vous pouvez en contester un.".to_string()
        />
        {move || if droits.get().personnel {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().paie_mes_periodes().await });
    view! {
        {move || match periodes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Aucune fiche de salarié" message="Votre compte n'est rattaché à aucune fiche de salarié : adressez-vous au secrétariat des ressources humaines."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune variable" message="Aucun élément variable n'est enregistré à votre nom pour le moment."/>
            }.into_any(),
            Some(Ok(l)) => view! { <Periodes liste=l/> }.into_any(),
        }}
    }
}

#[component]
fn Periodes(liste: Vec<PeriodeDto>) -> impl IntoView {
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|p| {
            (
                p.id.to_string(),
                format!(
                    "{} ({})",
                    libelle_mois_annee(p.mois),
                    libelle_etat_periode(&p.etat)
                ),
            )
        })
        .collect();
    let choix = RwSignal::new(liste.first().map(|p| p.id.to_string()).unwrap_or_default());
    let liste = StoredValue::new(liste);
    view! {
        <Selection id="mv-periode" libelle="Mois" valeur=choix options=options/>
        {move || {
            let id: Option<Uuid> = choix.get().parse().ok();
            id.and_then(|id| liste.get_value().into_iter().find(|p| p.id == id))
                .map(|p| view! { <Mois periode=p/> })
        }}
    }
}

#[component]
fn Mois(periode: PeriodeDto) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let id = periode.id;
    let etat = periode.etat.clone();
    let variables = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_mes_variables(id).await }
    });
    let contestee = RwSignal::new(None::<Uuid>);
    let motif = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let (Some(v), m) = (contestee.get_untracked(), motif.get_untracked()) else {
            return;
        };
        if !motif_valide(&m) {
            ecriture
                .erreur
                .set(Some("Indiquez un motif de 3 à 300 caractères.".into()));
            return;
        }
        contestee.set(None);
        motif.set(String::new());
        ecriture.lancer(async move {
            session::client().paie_contester(v, m.trim()).await?;
            Ok("Votre contestation est enregistrée : la gestion va vous répondre.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {(etat != "ouverte").then(|| view! {
            <p role="status" class="rh-etat rh-etat-attention">"Ce mois est arrêté : les variables ne peuvent plus être contestées. Écrivez à la gestion si vous constatez une erreur."</p>
        })}
        {move || contestee.get().map(|_| view! {
            <section class="rh-section" aria-label="Contester une variable">
                <strong>"Contester cette variable"</strong>
                <p>"Expliquez ce qui ne va pas (3 à 300 caractères). La gestion vous répondra ; rien n'est modifié tant qu'elle n'a pas répondu."</p>
                <ChampTexte id="mv-motif" libelle="Motif de la contestation" valeur=motif requis=true/>
                <div class="rh-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Envoyer la contestation"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| contestee.set(None))>"Renoncer"</Bouton>
                </div>
            </section>
        })}
        <section class="rh-section" aria-labelledby="mv-liste">
            <h2 id="mv-liste" class="vs-section-titre">"Variables du mois"</h2>
            {move || {
                let etat = etat.clone();
                match variables.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des variables…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| variables.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune variable" message="Rien n'est enregistré à votre nom pour ce mois."/> }.into_any(),
                    Some(Ok(l)) => vue_variables(l, etat, contestee).into_any(),
                }
            }}
        </section>
    }
}

fn vue_variables(
    liste: Vec<VariableDto>,
    etat_periode: String,
    contestee: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    view! {
        <ul class="rh-liste">
            {liste.into_iter().map(|v| {
                let quantite = phrase_quantite(&v.unite, v.quantite);
                let contestable = peut_contester(&etat_periode, &v);
                let id = v.id;
                let titre = if v.regularisation {
                    format!("{} (régularisation d'un mois précédent)", v.rubrique_libelle)
                } else {
                    v.rubrique_libelle.clone()
                };
                view! {
                    <li class="rh-carte">
                        <strong>{titre}</strong>
                        <span>{quantite}</span>
                        <span class="texte-attenue">{libelle_source(&v.source_type)}</span>
                        <Badge libelle=libelle_etat_variable(&v.etat).to_string() ton=ton_variable(&v.etat)/>
                        {contestable.then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| contestee.set(Some(id)))>"Contester"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
