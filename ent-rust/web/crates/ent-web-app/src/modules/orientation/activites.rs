//! Activités d'orientation : création, public visé, publication, clôture, annulation, participants et pointage.

use ent_web_api::{ActiviteOri, SaisieActiviteOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::{ChoixEleve, ChoixPersonnel};
use super::gestes::{EquipeRetraits, ModifierActivite};
use super::intervenants::{Annuaire, Invitations};
use super::modele::{
    instant_depuis_saisie, libelle_etat_activite, libelle_mode_public, libelle_presence, plage_fr,
    ETATS_PRESENCE,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn opt(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|x| !x.is_empty())
}

#[component]
pub fn Activites() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_activites().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-act">
            <h2 id="ori-act" class="vs-section-titre">"Activités d'orientation"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune activité" message="Créez une première activité (forum, stage, visite…)."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <Fiche a=a ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Nouvelle activité"</summary>
                <Nouvelle ecriture=ecriture/>
            </details>
            <Annuaire/>
        </section>
    }
}

#[component]
fn Nouvelle(ecriture: Ecriture) -> impl IntoView {
    let types = LocalResource::new(|| async { session::client().ori_types().await });
    let type_id = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let mode = RwSignal::new("impose".to_string());
    view! {
        {move || match types.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| types.refetch())/> }.into_any(),
            Some(Ok(t)) => {
                let options: Vec<(String, String)> = t.iter().filter(|x| !x.archive).map(|x| (x.id.to_string(), x.libelle.clone())).collect();
                // Le premier type est proposé d'office : une liste vide à l'écran faisait échouer « Créer » sans un mot.
                if type_id.get_untracked().is_empty() {
                    if let Some((id, _)) = options.first() {
                        type_id.set(id.clone());
                    }
                }
                view! {
                    <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                        ev.prevent_default();
                        let Ok(t) = type_id.get_untracked().parse::<Uuid>() else {
                            ecriture.erreur.set(Some("Choisissez le type d'activité.".into()));
                            return;
                        };
                        let (j, d, f) = (jour.get_untracked(), debut.get_untracked(), fin.get_untracked());
                        let (Some(di), Some(fi)) = (instant_depuis_saisie(&j, &d), instant_depuis_saisie(&j, &f)) else {
                            ecriture.erreur.set(Some("Indiquez le jour, l'heure de début et l'heure de fin.".into()));
                            return;
                        };
                        ecriture.erreur.set(None);
                        let s = SaisieActiviteOri {
                            type_id: t,
                            titre: titre.get_untracked().trim().to_string(),
                            description: opt(&description.get_untracked()),
                            debut: di,
                            fin: fi,
                            lieu: opt(&lieu.get_untracked()),
                            capacite: capacite.get_untracked().trim().parse().ok(),
                            mode_public: mode.get_untracked(),
                        };
                        ecriture.lancer(async move {
                            session::client().ori_activite_creer(&s).await?;
                            Ok("Activité créée en brouillon.".to_string())
                        });
                    }>
                        <Selection id="ori-act-type" libelle="Type d'activité" valeur=type_id options=options/>
                        <ChampTexte id="ori-act-titre" libelle="Titre" valeur=titre requis=true/>
                        <ZoneTexte id="ori-act-desc" libelle="Description" valeur=description/>
                        <ChampTexte id="ori-act-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                        <ChampTexte id="ori-act-debut" libelle="Début (heure de Paris)" valeur=debut genre="time" requis=true/>
                        <ChampTexte id="ori-act-fin" libelle="Fin (heure de Paris)" valeur=fin genre="time" requis=true/>
                        <ChampTexte id="ori-act-lieu" libelle="Lieu" valeur=lieu/>
                        <Selection id="ori-act-mode" libelle="Public" valeur=mode options=vec![
                            ("impose".to_string(), "Imposée à tout le public visé".to_string()),
                            ("volontaires".to_string(), "Sur inscription (capacité obligatoire)".to_string()),
                        ]/>
                        <ChampTexte id="ori-act-capacite" libelle="Capacité" valeur=capacite genre="number"/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton>
                        </div>
                    </form>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Fiche(a: ActiviteOri, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let etat = a.etat.clone();
    let brouillon = etat == "brouillon";
    let publiee = etat == "publiee";
    let ton = match etat.as_str() {
        "annulee" => TonEtat::Avertissement,
        "publiee" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    };
    let niveaux = LocalResource::new(|| async { session::client().ori_plan().await });
    let niveau = RwSignal::new(String::new());
    let modifiable = a.clone();
    view! {
        <details>
            <summary>
                <strong>{a.titre.clone()}</strong> " "
                <Badge libelle=libelle_etat_activite(&etat) ton=ton/> " "
                {plage_fr(a.debut, a.fin)}
            </summary>
            {a.description.clone().map(|d| view! { <p>{d}</p> })}
            <p>
                {libelle_mode_public(&a.mode_public)}
                {a.lieu.clone().map(|l| view! { " · " {l} })}
                {a.capacite.map(|c| view! { " · capacité " {c} })}
                " · " {a.participants} " participant(s)"
                {(a.en_attente > 0).then(|| view! { ", " {a.en_attente} " en attente" })}
            </p>
            {brouillon.then(|| view! {
                <Alerte niveau=Niveau::Info titre="Choisissez le public visé avant de publier : les participants sont calculés à la publication."/>
                {move || niveaux.get().and_then(Result::ok).map(|l| {
                    let options: Vec<(String, String)> = l.iter().map(|n| (n.niveau_id.to_string(), n.niveau.clone())).collect();
                    view! {
                        <Selection id=format!("ori-act-{id}-niveau") libelle="Niveau visé" valeur=niveau options=options/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let Ok(n) = niveau.get_untracked().parse::<Uuid>() else { return };
                                ecriture.lancer(async move {
                                    session::client().ori_public_niveau(id, n).await?;
                                    Ok("Niveau ajouté au public visé.".to_string())
                                });
                            })>"Ajouter ce niveau"</Bouton>
                        </div>
                    }
                })}
            })}
            <div class="fgc-actions">
                {brouillon.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_activite_publier(id).await?;
                            Ok("Activité publiée.".to_string())
                        });
                    })>"Publier"</Bouton>
                })}
                {publiee.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_activite_clore(id).await?;
                            Ok("Activité clôturée.".to_string())
                        });
                    })>"Clôturer (activité tenue)"</Bouton>
                })}
                {(brouillon || publiee).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_activite_annuler(id).await?;
                            Ok("Activité annulée.".to_string())
                        });
                    })>"Annuler l'activité"</Bouton>
                })}
            </div>
            {(brouillon || publiee).then(|| view! {
                <ModifierActivite a=modifiable ecriture=ecriture/>
                <EquipeRetraits id=id ecriture=ecriture/>
                <Invitations activite=id/>
                <Equipe id=id ecriture=ecriture volontaires=a.mode_public == "volontaires"/>
            })}
            {(!brouillon).then(|| view! { <Participants id=id/> })}
        </details>
    }
}

#[component]
fn Participants(id: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().ori_participants(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <h4 class="vs-sous-titre">"Participants"</h4>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun participant."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| {
                let eleve = p.eleve_id;
                view! {
                    <p>
                        <strong>{p.nom.clone()} " " {p.prenom.clone()}</strong> " — "
                        {libelle_presence(&p.presence)} " "
                        {ETATS_PRESENCE.iter().map(|(code, lib)| {
                            let code = *code;
                            view! {
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().ori_pointer(id, eleve, code).await?;
                                        Ok("Présence enregistrée.".to_string())
                                    });
                                })>{*lib}</Bouton> " "
                            }
                        }).collect_view()}
                    </p>
                }
            }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Equipe(id: Uuid, ecriture: Ecriture, volontaires: bool) -> impl IntoView {
    let encadrant = RwSignal::new(None::<(Uuid, String)>);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <h4 class="vs-sous-titre">"Encadrant"</h4>
        <ChoixPersonnel id=format!("ori-act-{id}-enc") choisi=encadrant/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Some((u, _)) = encadrant.get_untracked() else { return };
                ecriture.lancer(async move {
                    session::client().ori_encadrant_ajouter(id, u).await?;
                    Ok("Encadrant ajouté.".to_string())
                });
            })>"Ajouter comme encadrant"</Bouton>
        </div>
        {volontaires.then(|| view! {
            <h4 class="vs-sous-titre">"Inscrire un élève"</h4>
            <ChoixEleve id=format!("ori-act-{id}-ins") choisi=eleve/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some((e, _)) = eleve.get_untracked() else { return };
                    ecriture.lancer(async move {
                        session::client().ori_inscrire(id, e).await?;
                        Ok("Élève inscrit (ou placé en attente si la capacité est atteinte).".to_string())
                    });
                })>"Inscrire"</Bouton>
            </div>
        })}
    }
}
