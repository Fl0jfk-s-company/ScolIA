//! Échéances réglementaires du bâtiment : `/web/batiment` (`batiment.lire`, écriture avec `batiment.gerer`).
//! ScolIA ne dit jamais « conforme » : elle dit ce qui a été saisi et quand. Droits et dates sont au serveur.

mod fiche;
pub mod modele;

use ent_types::batiment::*;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{compteurs, jour, ligne_controle, par_famille};

#[component]
pub fn PageBatiment() -> impl IntoView {
    let ctx = session::use_session();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Bâtiment"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Bâtiment : échéances".to_string()
            sous_titre="Contrôles, réserves à lever et registre.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().a_etablissement("batiment.lire") => {
                view! { <AccesRefuse message="Le suivi du bâtiment est réservé aux personnes désignées."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Tableau/> }.into_any(),
        }}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let choisi = RwSignal::new(None::<Uuid>);
    let donnees = LocalResource::new(move || {
        version.get();
        async move { session::client().batiment_tableau().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des contrôles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(t)) => view! { <Contenu t=t choisi=choisi recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(
    t: BatimentTableauDto,
    choisi: RwSignal<Option<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let c = compteurs(&t.controles);
    let batiment = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Tous les bâtiments".to_string())];
    options.extend(
        t.batiments
            .iter()
            .map(|b| (b.id.to_string(), b.libelle.clone())),
    );
    let peut_gerer = t.peut_gerer;
    let donnees = StoredValue::new(t.clone());
    let vide = t.controles.is_empty();
    let contrats = t.contrats.clone();
    view! {
        <p role="status">
            {format!("En retard : {} · À venir : {} · Réserves à lever : {} · À dater : {}", c.en_retard, c.bientot, c.reserves, c.a_dater)}
        </p>
        <Selection id="bat-batiment" libelle="Bâtiment" valeur=batiment options=options/>
        {vide.then(|| view! { <EtatVide titre="Aucun contrôle suivi" message="Commencez par les contrôles proposés ci-dessous."/> })}
        {move || {
            let filtre = batiment.get().parse::<Uuid>().ok();
            let liste = donnees.with_value(|d| d.controles.iter()
                .filter(|x| filtre.is_none_or(|b| x.batiment_id == Some(b))).cloned().collect::<Vec<_>>());
            par_famille(liste).into_iter().map(|(famille, l)| view! {
                <section class="classe-section">
                    <h2>{famille}</h2>
                    <ul class="ui-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let detail = ligne_controle(&x);
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__principal">{x.libelle.clone()}</span>
                                    <span>{detail}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        choisi.update(|c| *c = if *c == Some(id) { None } else { Some(id) })
                                    })>"Ouvrir ou fermer la fiche"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }).collect_view()
        }}
        {move || choisi.get().map(|id| view! { <fiche::Fiche id=id tableau=donnees recharger=recharger/> })}
        {peut_gerer.then(|| view! {
            <Modeles recharger=recharger/>
            <details>
                <summary>"Ajouter un contrôle"</summary>
                <fiche::Formulaire controle=None tableau=donnees recharger=recharger/>
            </details>
        })}
        <Registre/>
        {contrats.map(|l| view! {
            <section class="classe-section">
                <h2>"Contrats à échoir"</h2>
                {l.is_empty().then(|| view! { <p>"Aucun contrat à échoir dans l'année."</p> })}
                <ul class="ui-liste">
                    {l.into_iter().map(|c| {
                        let tacite = if c.reconduction_tacite { " (reconduction tacite)" } else { "" };
                        view! { <li class="ui-liste__element"><span class="ui-liste__principal">{c.objet.clone()}</span>
                            <span>{format!("fin le {}, résiliation avant le {}{tacite}", jour(c.date_fin), jour(c.date_limite_resiliation))}</span></li> }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Modeles(recharger: Callback<()>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let modeles = LocalResource::new(move || {
        version.get();
        async move { session::client().batiment_modeles().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        recharger.run(());
    }));
    // Les équipements cochés font apparaître leurs contrôles.
    let equipements = [
        ("ascenseur", "Un ascenseur"),
        ("cuisine", "Une cuisine"),
        ("gaz", "Le gaz"),
        ("gymnase", "Un gymnase ou des jeux"),
        ("internat", "Un internat"),
    ]
    .map(|(code, libelle)| (code, libelle, RwSignal::new(false)));
    view! {
        <details>
            <summary>"Contrôles proposés"</summary>
            <Alerte niveau=Niveau::Info titre="Périodicités indicatives, à vérifier avec votre bureau de contrôle ou la commission de sécurité."/>
            <fieldset><legend>"Votre établissement a-t-il…"</legend>
                {equipements.iter().map(|(code, libelle, coche)| view! {
                    <Case id=format!("bat-eq-{code}") libelle=*libelle coche=*coche/>
                }).collect_view()}
            </fieldset>
            {move || match modeles.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modeles.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let proposes: Vec<_> = l.into_iter().filter(|m| !m.deja && m.equipement.as_deref()
                        .is_none_or(|e| equipements.iter().any(|(c, _, v)| *c == e && v.get()))).collect();
                    let codes: Vec<String> = proposes.iter().map(|m| m.code.clone()).collect();
                    if codes.is_empty() {
                        view! { <p>"Tous les contrôles proposés sont déjà suivis."</p> }.into_any()
                    } else {
                        let n = codes.len();
                        view! {
                            <ul>{proposes.iter().map(|m| {
                                let p = m.periodicite_mois.map_or_else(|| "à dater".to_string(), |p| format!("tous les {p} mois"));
                                view! { <li>{format!("{} ({p})", m.libelle)}</li> }
                            }).collect_view()}</ul>
                            <Bouton on_click=Callback::new(move |_| {
                                let b = AppliquerModelesControleBody { codes: codes.clone() };
                                ecriture.lancer(async move {
                                    session::client().batiment_appliquer_modeles(&b).await?;
                                    Ok("Contrôles ajoutés, à dater.".to_string())
                                });
                            })>{format!("Suivre ces {n} contrôles")}</Bouton>
                        }.into_any()
                    }
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn Registre() -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let demande = RwSignal::new(None::<(String, String)>);
    let pdf = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                None => None,
                Some((du, au)) => Some(session::client().batiment_registre(&du, &au).await),
            }
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="bat-registre">
            <h2 id="bat-registre">"Registre pour la commission"</h2>
            <ChampTexte id="bat-du" libelle="Du" genre="date" valeur=du/>
            <ChampTexte id="bat-au" libelle="Au" genre="date" valeur=au/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(Some((du.get_untracked(), au.get_untracked()))))>"Préparer le PDF"</Bouton>
            {move || match pdf.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pdf.refetch())/> }.into_any(),
                Some(Ok(f)) => view! {
                    <p><a class="ui-btn ui-btn--secondaire" href=format!("data:{};base64,{}", f.mime, f.contenu_base64) download=f.nom.clone()>"Télécharger le registre"</a></p>
                }.into_any(),
            }}
        </section>
    }
}
