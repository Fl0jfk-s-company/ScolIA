//! Déclarations sociales nominatives (socle 49, lot RH17) : `/web/paie/dsn`. La liste des déclarations, leurs anomalies et
//! le dépôt manuel : ScolIA ne connaît jamais les identifiants net-entreprises, la gestionnaire dépose sur le portail puis
//! enregistre ici la date. Le serveur reste l'autorité (droits, anomalie bloquante, motivation des non bloquantes).

pub mod modele;

use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Confirmation, EnTetePage, EtatVide, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    deposable, libelle_etat, libelle_nature, phrase_anomalies, phrase_depot, phrase_mois, ton_etat,
};

#[component]
pub fn PageDsn() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="DSN"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Déclarations sociales nominatives".to_string()
            sous_titre="Les DSN du mois et les signalements : contrôle, dépôt manuel sur net-entreprises, retours.".to_string()
        />
        {move || {
            let m = moteur.get();
            if droits.get().personnel && (m.peut_generer_dsn() || m.peut_deposer_dsn()) {
                view! { <Liste/> }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à qui prépare et dépose les DSN."/> }.into_any()
            }
        }}
    }
}

#[component]
fn Liste() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let dialogue = RwSignal::new(false);
    let a_deposer = RwSignal::new(None::<uuid::Uuid>);
    let deposer = Callback::new(move |_| {
        let Some(id) = a_deposer.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .paie_dsn_deposer(id, aujourdhui(), &[])
                .await?;
            Ok("DSN marquée déposée.".to_string())
        });
    });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_dsn_liste().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Confirmation
            ouvert=dialogue
            id="dsn-depot"
            titre="Marquer la DSN déposée ?"
            message="Confirmez que le fichier a bien été déposé sur net-entreprises aujourd'hui. Cette marque ne peut pas être annulée."
            libelle_confirmer="Marquer déposée"
            on_confirmer=deposer
        />
        <section class="rhe-section" aria-labelledby="dsn-titre">
            <h2 id="dsn-titre" class="vs-section-titre">"Déclarations"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des déclarations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune DSN" message="ScolIA ne produit pas encore le fichier DSN : il reste établi et déposé par le logiciel de paie ou le cabinet."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|d| {
                            let id = d.id;
                            let peut = deposable(&d.etat, d.controle_bloquants);
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{format!("{} — {}", libelle_nature(&d.nature), phrase_mois(d.annee, d.mois))}</strong>
                                    <Badge libelle=libelle_etat(&d.etat) ton=ton_etat(&d.etat)/>
                                    <span>{phrase_anomalies(d.controle_bloquants, d.controle_non_bloquants)}</span>
                                    <span class="texte-attenue">{phrase_depot(d.deposee_le)}</span>
                                    {(peut && moteur.get().peut_deposer_dsn() && d.controle_non_bloquants == 0).then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            a_deposer.set(Some(id));
                                            dialogue.set(true);
                                        })>"Marquer déposée aujourd'hui"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
