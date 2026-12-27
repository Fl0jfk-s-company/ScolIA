//! Messagerie de l'infirmerie (socle 34, lot S10) : `/web/sante/messagerie`. Avertissement permanent, contrôle
//! d'un texte (rappel, jamais un refus) et alignement des membres de la boîte sur le cercle de soins. Les fils
//! restent ceux de la messagerie ; le serveur décide des droits.

pub mod modele;

use ent_web_api::{EtatBoiteInfirmerie, PersonneBoiteInfirmerie};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, EnTetePage, Niveau, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{a_aligner, texte_a_verifier};

#[component]
pub fn PageMessagerieSante() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Messagerie de l'infirmerie"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Messagerie de l'infirmerie".to_string()
            sous_titre="La boîte sert à s'organiser ; ses membres sont le cercle de soins.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel
                || !(moteur.get().a("sante.cercle.gerer") || moteur.get().peut_lire_sante()) => view! {
                <AccesRefuse message="Cette page est réservée à la direction et au cercle de soins."/>
            }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let avertissement =
        LocalResource::new(|| async { session::client().sante_messagerie_avertissement().await });
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_messagerie_etat().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || avertissement.get().and_then(Result::ok).map(|a| view! {
            <Alerte niveau=Niveau::Info titre=a.avertissement/>
        })}
        <section class="classe-section" aria-labelledby="msi-etat">
            <h2 id="msi-etat">"Membres de la boîte"</h2>
            {move || match etat.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la boîte…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(e)) => view! { <Etat etat=e ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <Verification/>
    }
}

#[component]
fn Etat(etat: EtatBoiteInfirmerie, ecriture: Ecriture) -> impl IntoView {
    let gere = use_droits_moteur().get_untracked().a("sante.cercle.gerer");
    let aligner = a_aligner(&etat);
    let libelle = match (etat.boite_id.is_some(), etat.boite_active) {
        (false, _) => "Boîte non créée",
        (true, true) => "Boîte active",
        (true, false) => "Boîte inactive",
    };
    view! {
        <Badge libelle=libelle ton=if etat.boite_active { TonEtat::Ok } else { TonEtat::Neutre }/>
        <Noms titre="Cercle de soins" liste=etat.cercle/>
        <Noms titre="Du cercle, absents de la boîte" liste=etat.manquants/>
        <Noms titre="Dans la boîte, hors cercle (à examiner)" liste=etat.hors_cercle/>
        {(gere && aligner).then(|| view! {
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().sante_messagerie_aligner().await.map(|_| "Boîte alignée sur le cercle.".to_string())
            }))>"Aligner la boîte sur le cercle"</Bouton>
        })}
    }
}

#[component]
fn Noms(titre: &'static str, liste: Vec<PersonneBoiteInfirmerie>) -> impl IntoView {
    (!liste.is_empty()).then(|| {
        view! {
            <h3>{titre}</h3>
            <ul>{liste.into_iter().map(|p| view! { <li>{p.nom_affiche}</li> }).collect_view()}</ul>
        }
    })
}

#[component]
fn Verification() -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let retour = RwSignal::new(None::<(bool, String)>);
    let verifier = Callback::new(move |_| {
        let t = match texte_a_verifier(&texte.get_untracked()) {
            Ok(t) => t.to_string(),
            Err(m) => {
                retour.set(Some((true, m.to_string())));
                return;
            }
        };
        spawn_local(async move {
            let r = match session::client().sante_messagerie_verifier(&t).await {
                Ok(v) => match v.rappel {
                    Some(r) => (true, r),
                    None => (false, "Aucun détail de santé repéré.".to_string()),
                },
                Err(e) => (true, message_echec(e)),
            };
            let _ = retour.try_set(Some(r));
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="msi-verif">
            <h2 id="msi-verif">"Vérifier un texte avant de l'envoyer"</h2>
            <ZoneTexte id="msi-texte" libelle="Texte du message" valeur=texte aide="Le texte n'est ni conservé ni envoyé."/>
            <Bouton variante=Variante::Secondaire on_click=verifier>"Vérifier"</Bouton>
            <div aria-live="polite">
                {move || retour.get().map(|(alerte, m)| view! {
                    <Alerte niveau=if alerte { Niveau::Avertissement } else { Niveau::Succes } titre=m/>
                })}
            </div>
        </section>
    }
}
