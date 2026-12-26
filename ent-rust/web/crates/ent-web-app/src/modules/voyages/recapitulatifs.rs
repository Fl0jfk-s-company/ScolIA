//! Récapitulatifs de l'année, à la demande : élèves partis par commune (subventions des communes) et
//! participation de l'APEL. Les boutons suivent les droits, que le serveur revérifie.

use ent_web_api::RecapCommunesDto;
use ent_web_ui::{Bouton, Variante};
use leptos::prelude::*;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub(super) fn Recapitulatifs() -> impl IntoView {
    let moteur = use_droits_moteur();
    let communes = move || {
        let m = moteur.get();
        m.a("voyages.autoriser") || m.a("voyages.budget_valider") || m.a("voyages.remise")
    };
    let apel = move || moteur.get().a("voyages.budget_valider");
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let recap = RwSignal::new(None::<RecapCommunesDto>);
    let telecharger = move |apel: bool| {
        ecriture.lancer(async move {
            let (nom, octets) = if apel {
                (
                    "synthese-apel.csv",
                    session::client().voyages_apel_csv().await?,
                )
            } else {
                (
                    "sorties-par-commune.csv",
                    session::client().voyages_recap_communes_csv().await?,
                )
            };
            match enregistrer_telechargement(nom, "text/csv", &octets) {
                Ok(()) => Ok("Fichier téléchargé.".to_string()),
                Err(m) => Ok(m),
            }
        });
    };
    view! {
        {move || communes().then(|| view! {
            <section aria-labelledby="voy-recaps">
                <h2 id="voy-recaps" class="vs-section-titre">"Récapitulatifs de l'année scolaire"</h2>
                <RetourEcriture ecriture=ecriture/>
                <div class="voy-barre">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            recap.set(Some(session::client().voyages_recap_communes().await?));
                            Ok("Récapitulatif par commune affiché.".to_string())
                        });
                    })>"Élèves partis, par commune"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| telecharger(false))>"Par commune (CSV)"</Bouton>
                    {move || apel().then(|| view! {
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| telecharger(true))>"Participation APEL (CSV)"</Bouton>
                    })}
                </div>
                {move || recap.get().map(|r| view! {
                    <p>{format!("Année {} · {} commune(s)", r.annee_libelle, r.communes.len())}</p>
                    <p class="texte-attenue">"Un élève dont la fiche est protégée n'apparaît que pour la direction : demandez-lui le total complet."</p>
                    <ul class="voy-liste voy-liste--simple">
                        {r.communes.into_iter().map(|c| view! {
                            <li><details>
                                <summary>{format!("{} · {} élève(s) · {} participation(s)", c.commune, c.eleves.len(), c.participations)}</summary>
                                <ul>
                                    {c.eleves.into_iter().map(|e| view! {
                                        <li>{format!("{} {} ({}) : {}", e.nom, e.prenom, e.classe, e.sorties.join(", "))}</li>
                                    }).collect_view()}
                                </ul>
                            </details></li>
                        }).collect_view()}
                    </ul>
                })}
            </section>
        })}
    }
}
