//! Journal des accès santé (socle 34, lot S1, R-S8) : `/web/sante/journal`. Lu par l'infirmerie du cercle de soins
//! et le DPO ; l'accusé d'une ouverture en urgence revient au cercle. Le serveur décide ; consulter le journal est
//! lui-même tracé.

pub mod modele;

use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, EnTetePage, EtatVide, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{a_accuser, est_urgence, resume};

#[component]
pub fn PageJournalSante() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Journal des accès santé"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Journal des accès santé".to_string()
            sous_titre="Qui a lu quoi, sans aucun contenu. Cette consultation est elle-même inscrite au journal.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().a("sante.journal.lire") => view! {
                <AccesRefuse message="Le journal des accès est réservé au cercle de soins et au délégué à la protection des données."/>
            }.into_any(),
            Some(Ok(_)) => view! { <Journal/> }.into_any(),
        }}
    }
}

#[component]
fn Journal() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let urgences = RwSignal::new(false);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let lignes = LocalResource::new(move || {
        let _ = version.get();
        let u = urgences.get();
        let e = eleve.get().map(|c| c.0);
        async move { session::client().sante_journal_acces(e, u).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Case id="jsa-urgences" libelle="Ouvertures en urgence seulement" coche=urgences/>
        <RechercheEleve id="jsa-eleve" libelle="Limiter à un élève" action="Choisir l'élève" on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
        {move || eleve.get().map(|(_, nom)| view! {
            <p>{format!("Élève : {nom}")}</p>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| eleve.set(None))>"Tous les élèves"</Bouton>
        })}
        {move || match lignes.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accès" message="Aucune ligne pour ce filtre."/> }.into_any(),
            Some(Ok(l)) => view! { <Lignes lignes=l ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Lignes(lignes: Vec<ent_web_api::AccesSante>, ecriture: Ecriture) -> impl IntoView {
    // L'accusé revient au cercle de soins : le DPO lit sans le bouton (le serveur tranche de toute façon).
    let soignant = use_droits_moteur().get_untracked().peut_lire_sante();
    view! {
        <ul class="ui-liste">
            {lignes.into_iter().map(|l| {
                let id = l.id;
                let texte = resume(&l);
                let urgence = est_urgence(&l);
                let accuser = soignant && a_accuser(&l);
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{texte}</span>
                            {l.eleve_id.map(|e| view! { <a href=format!("/web/eleves/{e}")>"Voir l'élève"</a> })}
                        </div>
                        {urgence.then(|| view! { <Badge libelle="Urgence" ton=TonEtat::Mal/> })}
                        {l.seuil_depasse.then(|| view! { <Badge libelle="Seuil dépassé" ton=TonEtat::Avertissement/> })}
                        {(urgence && l.vu_le.is_some()).then(|| view! { <Badge libelle="Vu par le cercle" ton=TonEtat::Ok/> })}
                        {accuser.then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().sante_urgence_accuser(id).await.map(|_| "Accusé enregistré.".to_string())
                            }))>"Accuser réception"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
