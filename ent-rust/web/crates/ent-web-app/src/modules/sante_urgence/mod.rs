//! Ouverture en urgence de la fiche minimale d'un élève (socle 34, lot S1, SAN-307) : `/web/sante/urgence`.
//! Chaque ouverture porte un motif, est tracée et signalée au cercle de soins. La fiche n'est affichée qu'à
//! l'écran ; droits et contenu minimal sont décidés par le serveur.

pub mod modele;

use ent_types::sante::{FicheUrgenceDto, PersonneUrgenceDto};
use ent_web_ui::{AccesRefuse, Alerte, Bouton, EnTetePage, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{motif_choisi, options_motifs};

#[component]
pub fn PageUrgenceSante() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Fiche d'urgence"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Ouvrir une fiche d'urgence".to_string()
            sous_titre="Contacts et consignes minimales d'un élève. Chaque ouverture est tracée et signalée au cercle de soins.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().a("sante.urgence.ouvrir") => view! {
                <AccesRefuse message="L'ouverture en urgence est réservée à la vie scolaire."/>
            }.into_any(),
            Some(Ok(_)) => view! { <Ouverture/> }.into_any(),
        }}
    }
}

#[component]
fn Ouverture() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let motif = RwSignal::new(String::new());
    let fiche = RwSignal::new(None::<FicheUrgenceDto>);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let ouvrir = Callback::new(move |_| {
        let Some((id, _)) = choisi.get_untracked() else {
            return;
        };
        let m = motif.get_untracked();
        let m = match motif_choisi(&m) {
            Ok(m) => m.to_string(),
            Err(e) => {
                erreur.set(Some(e.to_string()));
                return;
            }
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().sante_urgence_ouvrir(id, &m).await;
            let _ = en_cours.try_set(false);
            match r {
                Ok(f) => {
                    // Un autre élève a pu être choisi pendant l'attente : ne pas afficher la mauvaise fiche.
                    if choisi.try_get_untracked().flatten().map(|c| c.0) == Some(id) {
                        let _ = fiche.try_set(Some(f));
                    }
                }
                Err(e) => {
                    let _ = erreur.try_set(Some(message_echec(e)));
                }
            }
        });
    });
    view! {
        <RechercheEleve id="urg-eleve" libelle="Rechercher un élève" action="Choisir l'élève" on_choisir=Callback::new(move |e| {
            fiche.set(None);
            erreur.set(None);
            motif.set(String::new());
            choisi.set(Some(e));
        })/>
        {move || choisi.get().map(|(_, nom)| view! {
            <p>{format!("Élève choisi : {nom}")}</p>
            <Selection id="urg-motif" libelle="Motif de l'urgence" valeur=motif options=options_motifs() requis=true/>
            <Bouton variante=Variante::Primaire en_cours=en_cours on_click=ouvrir>"Ouvrir la fiche d'urgence"</Bouton>
        })}
        {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
        {move || fiche.get().map(|f| view! { <Fiche f=f/> })}
    }
}

#[component]
fn Fiche(f: FicheUrgenceDto) -> impl IntoView {
    let trousse = f
        .trousse_urgence
        .then(|| format!("Trousse d'urgence : {}", f.trousse_lieu));
    view! {
        <article aria-labelledby="urg-titre">
            <h2 id="urg-titre">{format!("{} {}", f.prenom, f.nom)}</h2>
            <p class="texte-attenue">{f.classe.clone().unwrap_or_default()}</p>
            <Alerte niveau=Niveau::Avertissement titre=f.consigne_generale.clone()/>
            {trousse.map(|t| view! { <p><strong>{t}</strong></p> })}
            <h3>"Responsables"</h3>
            <Personnes liste=f.responsables.clone()/>
            <h3>"Autres contacts d'urgence"</h3>
            <Personnes liste=f.contacts.clone()/>
            <h3>"À respecter"</h3>
            {if f.contraintes.is_empty() {
                view! { <p>"Aucune contrainte publiée."</p> }.into_any()
            } else {
                view! { <ul>{f.contraintes.iter().map(|c| view! { <li>{c.libelle.clone()}</li> }).collect_view()}</ul> }.into_any()
            }}
        </article>
    }
}

#[component]
fn Personnes(liste: Vec<PersonneUrgenceDto>) -> impl IntoView {
    if liste.is_empty() {
        return view! { <p>"Aucune."</p> }.into_any();
    }
    view! {
        <ul class="ui-liste">
            {liste.into_iter().map(|p| {
                let tel = [p.telephone, p.telephone_2].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__titre">{format!("{} ({})", p.nom, p.relation)}</span>
                        <span class="ui-liste__detail">{format!("{tel}{}", if p.peut_recuperer { " · peut venir chercher" } else { " · ne peut pas venir chercher" })}</span>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}
