//! Équipe de classe (socle 50, E50-5 et E50-8) : titulaire, remplaçant, décloisonnement, décharge et ATSEM d'une classe
//! du premier degré. Données : routes `/ecoles/classes/{classe}/equipe` et `/ecoles/equipe/{id}/annuler`, annuaire du
//! personnel pour les noms et le choix de la personne. Le serveur reste seul juge (affectation : gestion du référentiel ;
//! un seul titulaire à la fois ; classe d'une école seulement) : l'écran affiche ses refus.

use ent_types::personnels::AgentResumeDto;
use ent_web_api::MembreEquipeClasseApi;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_equipe::{
    candidats, composer, en_poste, libelle_fonction, libelle_periode, nom_membre, resume, trier,
    FONCTIONS,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Écran « Équipe de classe ».
#[component]
pub fn PageEquipeEcole() -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes_ecole(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    view! {
        <Title text="Équipe de classe"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Équipe de classe".to_string()
            sous_titre="Qui tient la classe : titulaire, remplaçant, décloisonnement, décharge de direction, ATSEM.".to_string()
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe" message="Aucune classe ne vous est rattachée."/> }.into_any(),
            Some(Ok(l)) => {
                if classe.get_untracked().is_empty() {
                    classe.set(l[0].id.to_string());
                }
                let options: Vec<(String, String)> =
                    l.iter().map(|c| (c.id.to_string(), c.libelle.clone())).collect();
                view! {
                    <div class="ui-barre-filtres">
                        <Selection id="eq-classe" libelle="Classe" valeur=classe options=options/>
                    </div>
                    {move || Uuid::parse_str(&classe.get()).ok().map(|id| view! { <EquipeClasse classe=id/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn EquipeClasse(classe: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let equipe = LocalResource::new(move || {
        version.track();
        async move { session::client().equipe_classe_ecole(classe).await }
    });
    // Un refus de l'annuaire (droits) ne bloque pas l'écran : l'équipe porte les noms de ses membres.
    let annuaire = LocalResource::new(|| async {
        session::client()
            .annuaire_personnel("", "actif,prevu,suspendu")
            .await
            .unwrap_or_default()
    });
    let moteur = use_droits_moteur();
    let peut_gerer = Signal::derive(move || moteur.get().peut_gerer_referentiel());
    view! {
        {move || match equipe.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'équipe…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| equipe.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let agents = annuaire.get().unwrap_or_default();
                view! {
                    <ListeEquipe classe=classe equipe=l agents=agents.clone() peut_gerer=peut_gerer version=version/>
                    {move || peut_gerer.get().then(|| view! { <FormulaireAffectation classe=classe agents=agents.clone() version=version/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn ListeEquipe(
    classe: Uuid,
    equipe: Vec<MembreEquipeClasseApi>,
    agents: Vec<AgentResumeDto>,
    peut_gerer: Signal<bool>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let _ = classe;
    let jour = aujourdhui();
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let resume_equipe = resume(&equipe, jour);
    let equipe = trier(equipe);
    let annuler = move |id: Uuid| {
        en_cours.set(true);
        spawn_local(async move {
            match session::client().annuler_equipe_ecole(id).await {
                Ok(()) => {
                    erreur.set(None);
                    message.set("Affectation annulée.".into());
                    version.update(|v| *v += 1);
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };
    if equipe.is_empty() {
        return view! {
            <EtatVide
                titre="Aucune affectation"
                message="Aucune personne n'est affectée à cette classe. L'affectation se fait depuis la gestion du référentiel."
            />
        }
        .into_any();
    }
    view! {
        <Annonce message=Signal::derive(move || message.get())/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <p>{resume_equipe}</p>
        <div class="ui-tableau-cadre">
            <div class="ui-tableau-defile">
                <table class="ui-tableau">
                    <caption class="ui-sr">"Équipe de la classe"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Personne"</th>
                            <th scope="col">"Fonction"</th>
                            <th scope="col">"Période"</th>
                            <th scope="col">"État"</th>
                            <th scope="col"><span class="ui-sr">"Action"</span></th>
                        </tr>
                    </thead>
                    <tbody>
                        {equipe.into_iter().map(|m| {
                            let id = m.id;
                            let etat = if en_poste(&m, jour) {
                                view! { <Badge libelle="En poste" ton=TonEtat::Ok/> }.into_any()
                            } else {
                                view! { <Badge libelle="Hors période" ton=TonEtat::Neutre/> }.into_any()
                            };
                            view! {
                                <tr>
                                    <th scope="row">{m.nom.clone().unwrap_or_else(|| nom_membre(&agents, m.user_id))}</th>
                                    <td>{libelle_fonction(&m.fonction)}</td>
                                    <td>{libelle_periode(&m)}</td>
                                    <td>{etat}</td>
                                    <td>
                                        {move || peut_gerer.get().then(|| view! {
                                            <Bouton
                                                variante=Variante::Discret
                                                en_cours=en_cours
                                                on_click=Callback::new(move |_| annuler(id))
                                            >"Annuler"</Bouton>
                                        })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </div>
    }
    .into_any()
}

#[component]
fn FormulaireAffectation(
    classe: Uuid,
    agents: Vec<AgentResumeDto>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let options = candidats(&agents);
    let personne = RwSignal::new(options.first().map(|(v, _)| v.clone()).unwrap_or_default());
    let fonction = RwSignal::new("titulaire".to_string());
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let fonctions: Vec<(String, String)> = FONCTIONS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let affecter = Callback::new(move |_| {
        let saisie = match composer(
            &personne.get_untracked(),
            &fonction.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
        ) {
            Ok(s) => s,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client()
                .affecter_equipe_ecole(classe, &saisie)
                .await
            {
                Ok(_) => {
                    notifications.succes("Affectation enregistrée.");
                    au.set(String::new());
                    version.update(|v| *v += 1);
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    if options.is_empty() {
        return view! {
            <Alerte
                niveau=Niveau::Info
                titre="Aucune personne à affecter : l'annuaire du personnel ne liste aucun agent avec un compte de connexion.".to_string()
            />
        }
        .into_any();
    }
    view! {
        <h2>"Affecter une personne"</h2>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <div class="ui-barre-filtres">
            <Selection id="eq-personne" libelle="Personne" valeur=personne options=options requis=true/>
            <Selection id="eq-fonction" libelle="Fonction" valeur=fonction options=fonctions requis=true/>
            <ChampTexte id="eq-du" libelle="À partir du" valeur=du genre="date" requis=true/>
            <ChampTexte id="eq-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            <Bouton en_cours=en_cours on_click=affecter>"Affecter"</Bouton>
        </div>
    }
    .into_any()
}
