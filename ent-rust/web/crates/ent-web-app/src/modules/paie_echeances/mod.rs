//! Échéances RH (socle 49, lot RH-W3) : `/web/rh/echeances`. Le tableau des échéances du personnel, dépassées d'abord ;
//! la gestionnaire recalcule et marque une échéance faite avec sa preuve. Aucun nom, aucun NIR : le matricule seulement.
//! Le serveur reste l'autorité (droits, preuve obligatoire, jamais sur sa propre échéance).

pub mod modele;

use ent_types::paie_rh6::EcheanceSuiviDto;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    libelle_nature, libelle_niveau, phrase_concerne, phrase_date, phrase_delai, phrase_recalcul,
    ton_niveau,
};

#[component]
pub fn PageEcheances() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Échéances RH"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Échéances RH".to_string()
            sous_titre="Ce qui arrive ou qui est dépassé : déclarations, essais, fins de contrat, visites, entretiens.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_lire_echeances_rh() {
            view! { <Tableau/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui suit les échéances du personnel."/> }.into_any()
        }}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let horizon = RwSignal::new(60i64);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let h = horizon.get();
        async move { session::client().rh_tableau_echeances(h).await }
    });
    let choisie = RwSignal::new(None::<EcheanceSuiviDto>);
    let note = RwSignal::new(String::new());
    let recalculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().rh_recalculer_echeances().await?;
            Ok(phrase_recalcul(
                r.creees,
                r.deplacees,
                r.rouvertes,
                r.closes,
            ))
        });
    });
    let valider = Callback::new(move |_| {
        if let Some(e) = choisie.get_untracked() {
            let texte = note.get_untracked();
            ecriture.lancer(async move {
                session::client()
                    .rh_echeance_faite(e.id, texte.trim())
                    .await?;
                choisie.set(None);
                note.set(String::new());
                Ok("Échéance marquée faite.".to_string())
            });
        }
    });
    let gerer = move || moteur.get().peut_gerer_dossiers_rh();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="rhe-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| horizon.set(30))>"30 jours"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| horizon.set(60))>"60 jours"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| horizon.set(180))>"6 mois"</Bouton>
            {move || gerer().then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=recalculer>"Recalculer les échéances"</Bouton>
            })}
        </div>
        {move || choisie.get().map(|e| view! {
            <section class="rhe-preuve" aria-label="Marquer faite">
                <strong>{format!("{} — {}", libelle_nature(&e.nature), phrase_concerne(e.matricule.as_deref()))}</strong>
                <ChampTexte id="rhe-note" libelle="Preuve (référence de l'accusé, du document…)" valeur=note requis=true/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=valider>"Marquer faite"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisie.set(None))>"Annuler"</Bouton>
                </div>
            </section>
        })}
        <section class="rhe-section" aria-labelledby="rhe-titre">
            <h2 id="rhe-titre" class="vs-section-titre">"Échéances ouvertes"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des échéances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à signaler" message="Aucune échéance dépassée ou proche."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let pour_faite = e.clone();
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_nature(&e.nature)}</strong>
                                    <span>{phrase_concerne(e.matricule.as_deref())}</span>
                                    <span>{phrase_date(e.le)}</span>
                                    <Badge libelle=libelle_niveau(&e.niveau) ton=ton_niveau(&e.niveau)/>
                                    <span class="texte-attenue">{phrase_delai(e.jours_restants)}</span>
                                    {gerer().then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(pour_faite.clone())))>"Marquer faite"</Bouton>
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
