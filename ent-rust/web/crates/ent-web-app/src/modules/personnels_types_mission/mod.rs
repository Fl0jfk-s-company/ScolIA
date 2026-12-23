//! Types de mission du personnel (socle 6, lot P11h, PRS-64) : `/web/personnels/missions/types`. Les types fournis
//! par ScolIA sont en lecture seule ; l'établissement en crée d'autres avec `missions.types.gerer`. Le serveur reste
//! l'autorité (code, bornes, droits) ; l'écran n'affiche que ce qu'il reçoit.

pub mod modele;

use ent_types::personnels_missions::TypeMissionDto;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{corps_type, origine, resume_natures, NATURES};

#[component]
pub fn PageTypesMission() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Types de mission"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Types de mission".to_string()
            sous_titre="Professeur principal, référent, tuteur… et ceux propres à l'établissement.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Types/> }.into_any(),
        }}
    }
}

#[component]
fn Types() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let types = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().types_de_mission().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_gerer_types_mission().then(|| view! { <Creation ecriture=ecriture/> })}
        <section class="tym-section" aria-labelledby="tym-liste">
            <h2 id="tym-liste" class="vs-section-titre">"Types disponibles"</h2>
            {move || match types.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des types…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| types.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    view! { <EtatVide titre="Aucun type" message="Aucun type de mission n'est défini."/> }.into_any()
                }
                Some(Ok(l)) => view! { <ListeTypes types=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeTypes(types: Vec<TypeMissionDto>) -> impl IntoView {
    view! {
        <ul class="tym-liste">
            {types.into_iter().map(|t| view! {
                <li class="tym-ligne">
                    <div class="tym-ligne__tete">
                        <strong>{t.libelle.clone()}</strong>
                        <Badge libelle=origine(&t) ton=if t.fourni { TonEtat::Info } else { TonEtat::Neutre }/>
                        {(!t.actif).then(|| view! { <Badge libelle="Inactif" ton=TonEtat::Neutre/> })}
                        {t.porte_un_role.then(|| view! { <Badge libelle="Applique des droits" ton=TonEtat::Ok/> })}
                    </div>
                    {t.description.clone().map(|d| view! { <p>{d}</p> })}
                    <p class="texte-attenue">{format!("Périmètres : {}{}", resume_natures(&t), if t.annuelle { " — mission annuelle" } else { "" })}</p>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Creation(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let annuelle = RwSignal::new(true);
    let familles = RwSignal::new(false);
    let eleves = RwSignal::new(false);
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = NATURES
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let choix = cases.clone();
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let natures: Vec<String> = choix
            .iter()
            .filter(|(_, _, c)| c.get_untracked())
            .map(|(n, _, _)| n.to_string())
            .collect();
        match corps_type(
            &code.get_untracked(),
            &libelle.get_untracked(),
            &description.get_untracked(),
            &natures,
            annuelle.get_untracked(),
            familles.get_untracked(),
            eleves.get_untracked(),
        ) {
            Err(raison) => erreur.set(Some(raison.to_string())),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let t = session::client().creer_type_de_mission(&corps).await?;
                    Ok(format!("Type « {} » créé.", t.libelle))
                });
            }
        }
    };
    view! {
        <section class="tym-section" aria-labelledby="tym-creer">
            <h2 id="tym-creer" class="vs-section-titre">"Créer un type propre à l'établissement"</h2>
            <form class="tym-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="tym-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="tym-code" libelle="Code" valeur=code aide="Facultatif : proposé à partir du libellé."/>
                <ChampTexte id="tym-description" libelle="Description" valeur=description/>
                <fieldset class="tym-natures">
                    <legend>"Périmètres admis"</legend>
                    {cases.into_iter().map(|(n, l, c)| view! {
                        <Case id=format!("tym-nature-{n}") libelle=l coche=c/>
                    }).collect_view()}
                </fieldset>
                <Case id="tym-annuelle" libelle="Mission annuelle (fin à la fin de l'année scolaire)" coche=annuelle/>
                <Case id="tym-familles" libelle="Visible des familles" coche=familles/>
                <Case id="tym-eleves" libelle="Visible des élèves" coche=eleves/>
                {move || erreur.get().map(|m| view! { <p class="tym-erreur" role="alert">{m}</p> })}
                <div class="tym-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer le type"</Bouton>
                </div>
            </form>
        </section>
    }
}
