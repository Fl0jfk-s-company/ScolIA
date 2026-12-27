//! Aperçu du solde de sortie d'un élève (socle 24, F16) : `/web/comptabilite/solde-sortie`. La comptabilité choisit un
//! élève et une date de départ et voit, sans rien écrire, les avoirs que la sortie proposerait et les prélèvements encore à
//! venir. L'enregistrement de la sortie reste dans le dossier de l'élève ; le serveur calcule, l'écran affiche.
//!
//! Route d'`ent-api` : `GET /scolarite/eleves/{id}/sortie/apercu?date=`.

pub mod modele;

use ent_web_api::types_finances::ApercuSortieDto;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_web_ui::Confirmation;
use modele::{lire_date, phrase_arret, phrase_prelevements, phrase_synthese};

pub const ADRESSE_SOLDE_SORTIE: &str = "/web/comptabilite/solde-sortie";

#[component]
pub fn PageSoldeSortie() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Solde de sortie"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Solde de sortie d'un élève".to_string()
            sous_titre="Ce qu'un départ à une date donnée rendrait à la famille, avant de l'enregistrer.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Apercu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Apercu() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultat = RwSignal::new(None::<Result<ApercuSortieDto, ent_web_api::ApiError>>);
    let en_cours = RwSignal::new(false);
    let calculer = move || {
        erreur.set(None);
        let Some((id, _)) = eleve.get_untracked() else {
            return erreur.set(Some("Choisissez l'élève.".into()));
        };
        let d = match lire_date(&date.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        en_cours.set(true);
        leptos::task::spawn_local(async move {
            let r = session::client().apercu_sortie(id, d).await;
            // Un autre élève choisi pendant le calcul : ce résultat n'est plus le sien.
            if eleve.try_get_untracked().flatten().map(|e| e.0) == Some(id) {
                resultat.try_set(Some(r));
            }
            en_cours.try_set(false);
        });
    };
    let confirmer = RwSignal::new(false);
    // Après l'arrêt, l'aperçu est recalculé : il montre ce qui reste.
    let ecriture = Ecriture::nouveau(Callback::new(move |_| calculer()));
    let arreter = Callback::new(move |_| {
        let (Some((id, _)), Ok(d)) = (eleve.get_untracked(), lire_date(&date.get_untracked()))
        else {
            return;
        };
        ecriture.lancer(async move {
            let r = session::client().arreter_prelevements_depart(id, d).await?;
            Ok(phrase_arret(&r))
        });
    });
    view! {
        <section class="fgc-section" aria-labelledby="sortie-titre">
            <h2 id="sortie-titre" class="vs-section-titre">"Élève et date de départ"</h2>
            <RechercheEleve id="sortie-eleve" libelle="Rechercher l'élève"
                on_choisir=Callback::new(move |e: (Uuid, String)| { eleve.set(Some(e)); resultat.set(None); })/>
            {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève : {nom}")}</p> })}
            <form on:submit=move |ev| { ev.prevent_default(); calculer(); }>
                <ChampTexte id="sortie-date" libelle="Date de sortie" valeur=date requis=true aide="AAAA-MM-JJ"/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Voir l'aperçu"</Bouton>
            </form>
            <Confirmation ouvert=confirmer id="sortie-arret" titre="Arrêter les prélèvements ?"
                message="Les prélèvements encore « prévus » de cet élève, dès la date de sortie, seront annulés. Ceux déjà remis à la banque et ceux d'une facture partagée ne sont jamais modifiés."
                libelle_confirmer="Arrêter les prélèvements" on_confirmer=arreter/>
            <RetourEcriture ecriture=ecriture/>
            {move || match resultat.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.to_string()/> }.into_any(),
                Some(Ok(a)) => {
                    let prelev = phrase_prelevements(&a);
                    let a_arreter = a.prelevements_a_venir > 0 && !a.arret_automatique;
                    view! {
                        <h3 class="vs-section-titre">"Aperçu"</h3>
                        <p>{phrase_synthese(&a)}</p>
                        <ul>{a.avoirs.iter().map(|l| view! { <li>{format!("{} · {}", l.libelle, euros(l.credit_centimes))}</li> }).collect_view()}</ul>
                        {prelev.map(|p| view! { <Alerte niveau=Niveau::Avertissement titre=p/> })}
                        {a_arreter.then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| confirmer.set(true))>"Arrêter ces prélèvements"</Bouton>
                        })}
                        <p class="texte-attenue">"Estimation : les avoirs réels sont proposés en brouillon à l'enregistrement de la sortie et validés par la comptabilité."</p>
                    }.into_any()
                }
            }}
        </section>
    }
}
