//! **Correspondants et tiers autorisés** (socle 41, lot I3) : désigner, suspendre, reprendre ou terminer un correspondant
//! de l'élève ; poser, révoquer ou faire trancher un tiers autorisé à récupérer. Page `/web/internat/personnes`.
//!
//! Les personnes proposées viennent du dossier de l'élève (socle 4) : validées et autorisées à récupérer
//! (`SelecteurPersonneRecuperation`), titulaires actifs pour le demandeur d'un tiers. Chaque geste qui engage demande une
//! confirmation. Le serveur décide des droits, de la validité des personnes et de l'effet d'une opposition.

use ent_types::internat_sorties::{CorrespondantSuspensionDto, TrancheDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::personnes_recuperation::{
    SelecteurPersonneRecuperation, SelecteurTitulaire,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use super::confirme::BoutonConfirme;
use super::modele_demandes::options_eleves;
use super::modele_famille::{
    composer_correspondant, composer_tiers, jours_correspondant, libelle_statut_correspondant,
    libelle_statut_tiers_personnel, resume_tiers, JOURS,
};

#[component]
pub fn PagePersonnesInternat() -> impl IntoView {
    let presents =
        LocalResource::new(move || async move { session::client().internat_presents().await });
    view! {
        <Title text="Internat : correspondants et tiers"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Correspondants et tiers autorisés".to_string()
            sous_titre="Qui peut accueillir ou récupérer un interne, et quand.".to_string()
        />
        {move || match presents.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des internes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presents.refetch())/> }.into_any(),
            Some(Ok(p)) => {
                let choix = RwSignal::new(String::new());
                let mut options = vec![(String::new(), "Choisir un élève…".to_string())];
                options.extend(options_eleves(&p));
                view! {
                    <Selection id="pe-eleve" libelle="Élève" valeur=choix options=options/>
                    {move || Uuid::parse_str(&choix.get()).ok().map(|id| view! {
                        <Correspondants eleve=id/>
                        <Tiers eleve=id/>
                    })}
                }.into_any()
            }
        }}
    }
}

fn motif_de(saisie: &str) -> CorrespondantSuspensionDto {
    let t = saisie.trim();
    CorrespondantSuspensionDto {
        motif_texte: (!t.is_empty()).then(|| t.to_string()),
    }
}

#[component]
fn Correspondants(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_correspondants_eleve(eleve).await }
    });
    let personne = RwSignal::new(String::new());
    let jours: Vec<RwSignal<bool>> = JOURS.iter().map(|_| RwSignal::new(false)).collect();
    let (du, au) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let jours_lus = jours.clone();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let mut j = [false; 7];
        for (i, s) in jours_lus.iter().enumerate() {
            j[i] = s.get_untracked();
        }
        match composer_correspondant(
            eleve,
            &personne.get_untracked(),
            j,
            &du.get_untracked(),
            &au.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .internat_designer_correspondant(&s)
                        .await?;
                    Ok("Correspondant désigné.".to_string())
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="pe-cor">
            <h2 id="pe-cor">"Correspondants"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun correspondant."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            let statut = c.statut.clone();
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {}", c.prenom, c.nom)}</span>
                                        <span class="ui-liste__detail">{jours_correspondant(&c)}</span>
                                        <span class="ui-liste__detail"><Badge libelle=libelle_statut_correspondant(&statut)
                                            ton=if statut == "valide" { TonEtat::Ok } else { TonEtat::Avertissement }/></span>
                                    </div>
                                    <div class="ui-liste__actions" role="group" aria-label="Gestes sur ce correspondant">
                                        {(statut == "valide").then(|| view! {
                                            <BoutonConfirme id=format!("pe-su-{id}") libelle="Suspendre" titre="Suspendre le correspondant"
                                                message="Le correspondant ne pourra plus accueillir l'élève tant qu'il est suspendu. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_geste_correspondant(id, "suspension", &motif_de("")).await?;
                                                    Ok("Correspondant suspendu.".to_string())
                                                }))/>
                                        })}
                                        {(statut == "suspendu").then(|| view! {
                                            <BoutonConfirme id=format!("pe-re-{id}") libelle="Reprendre" titre="Reprendre le correspondant"
                                                message="Le correspondant pourra de nouveau accueillir l'élève. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_geste_correspondant(id, "reprise", &motif_de("")).await?;
                                                    Ok("Correspondant repris.".to_string())
                                                }))/>
                                        })}
                                        {(statut != "termine").then(|| view! {
                                            <BoutonConfirme id=format!("pe-fi-{id}") libelle="Terminer" titre="Mettre fin au rôle" danger=true
                                                message="Le rôle de correspondant prend fin. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_terminer_correspondant(id, &motif_de("")).await?;
                                                    Ok("Rôle terminé.".to_string())
                                                }))/>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Désigner un correspondant"</h3>
            <form on:submit=envoyer novalidate=true>
                <SelecteurPersonneRecuperation eleve=eleve id="pe-cor-pers" libelle="Personne" valeur=personne/>
                <fieldset>
                    <legend>"Jours d'accueil"</legend>
                    {jours.iter().zip(JOURS.iter()).map(|(s, n)| view! {
                        <Case id=format!("pe-j-{n}") libelle=*n coche=*s/>
                    }).collect_view()}
                </fieldset>
                <ChampTexte id="pe-cor-du" libelle="Du (facultatif)" valeur=du genre="date"/>
                <ChampTexte id="pe-cor-au" libelle="Au (facultatif)" valeur=au genre="date"/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Désigner"
                </Bouton>
            </form>
        </section>
    }
}

#[component]
fn Tiers(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_tiers_eleve(eleve).await }
    });
    let personne = RwSignal::new(String::new());
    let demandeur = RwSignal::new(String::new());
    let (demande, du, au) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        motif.set(String::new());
        version.update(|v| *v += 1);
    }));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_tiers(
            eleve,
            &personne.get_untracked(),
            &demandeur.get_untracked(),
            &demande.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &motif.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().internat_poser_tiers(&s).await?;
                    Ok("Tiers autorisé enregistré.".to_string())
                });
            }
        }
    };
    let desactive = Signal::derive(move || ecriture.en_cours.get());
    view! {
        <section class="classe-section" aria-labelledby="pe-tie">
            <h2 id="pe-tie">"Tiers autorisés à récupérer"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun tiers autorisé."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|t| {
                            let id = t.id;
                            let statut = t.statut.clone();
                            let resume = resume_tiers(&t);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {}", t.prenom, t.nom)}</span>
                                        <span class="ui-liste__detail">{resume}</span>
                                        <span class="ui-liste__detail"><Badge libelle=libelle_statut_tiers_personnel(&statut)
                                            ton=if t.remettable_aujourdhui { TonEtat::Ok } else { TonEtat::Avertissement }/></span>
                                        {t.motif_texte.clone().map(|m| view! { <span class="ui-liste__detail">{format!("Motif : {m}")}</span> })}
                                    </div>
                                    <div class="ui-liste__actions" role="group" aria-label="Gestes sur ce tiers">
                                        {(statut == "conteste").then(|| view! {
                                            <BoutonConfirme id=format!("pe-tm-{id}") libelle="Maintenir le blocage" titre="Maintenir le blocage" danger=true
                                                message="Le tiers restera bloqué. La direction tranche. Continuer ?" desactive=desactive
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_trancher_tiers(id, &TrancheDto { decision: "maintenir".into(), motif_texte: None }).await?;
                                                    Ok("Blocage maintenu.".to_string())
                                                }))/>
                                            <BoutonConfirme id=format!("pe-tl-{id}") libelle="Lever le blocage" titre="Lever le blocage"
                                                message="Le tiers sera de nouveau autorisé. La direction tranche. Continuer ?" desactive=desactive
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_trancher_tiers(id, &TrancheDto { decision: "lever".into(), motif_texte: None }).await?;
                                                    Ok("Blocage levé.".to_string())
                                                }))/>
                                        })}
                                        {(statut != "revoque").then(|| view! {
                                            <BoutonConfirme id=format!("pe-tr-{id}") libelle="Révoquer" titre="Révoquer le tiers" danger=true
                                                message="Le tiers ne pourra plus récupérer l'élève. Continuer ?" desactive=desactive
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_revoquer_tiers(id, &CorrespondantSuspensionDto::default()).await?;
                                                    Ok("Tiers révoqué.".to_string())
                                                }))/>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Poser un tiers autorisé"</h3>
            <p class="texte-attenue">"À la demande écrite d'un titulaire de l'autorité parentale, pour un an au plus."</p>
            <form on:submit=envoyer novalidate=true>
                <SelecteurPersonneRecuperation eleve=eleve id="pe-tie-pers" libelle="Personne autorisée" valeur=personne/>
                <SelecteurTitulaire eleve=eleve id="pe-tie-dem" libelle="Titulaire qui demande" valeur=demandeur/>
                <ChampTexte id="pe-tie-dd" libelle="Date de la demande écrite" valeur=demande genre="date" requis=true/>
                <ChampTexte id="pe-tie-du" libelle="Du" valeur=du genre="date" requis=true/>
                <ChampTexte id="pe-tie-au" libelle="Au" valeur=au genre="date" requis=true/>
                <ZoneTexte id="pe-tie-mo" libelle="Motif" valeur=motif requis=true/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=desactive>"Poser le tiers"</Bouton>
            </form>
        </section>
    }
}
