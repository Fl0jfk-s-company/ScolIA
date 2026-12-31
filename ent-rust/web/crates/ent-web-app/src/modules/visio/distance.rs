//! « Suit à distance » (VIS-246 à VIS-248) : la vie scolaire et la direction le posent pour un élève, sans motif, sur une
//! période datée, et le lèvent. Le serveur refuse qui n'a pas ce droit : le bloc ne s'affiche alors pas.

use chrono::NaiveDate;
use ent_web_ui::{Bouton, ChampTexte, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub(super) fn SuiviDistance() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        let j = aujourdhui();
        session::client()
            .visio_distances(j, j + chrono::Duration::days(60))
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let poser = move |_| {
        let Some((eleve, _)) = choisi.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez un élève.".into()));
            return;
        };
        let lire = |s: String| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok();
        let (Some(d), Some(a)) = (lire(du.get_untracked()), lire(au.get_untracked())) else {
            ecriture.erreur.set(Some("Indiquez les deux dates.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client().visio_distance_poser(eleve, d, a).await?;
            Ok("Noté : l'élève suit à distance sur la période.".to_string())
        });
    };
    view! {
        {move || liste.get().and_then(Result::ok).map(|l| view! {
            <section class="ra-section" aria-labelledby="visio-distance">
                <h2 id="visio-distance" class="vs-section-titre">"Élèves qui suivent à distance"</h2>
                <RetourEcriture ecriture=ecriture/>
                <ul class="jvs-liste">
                    {l.into_iter().map(|d| {
                        let id = d.id;
                        view! {
                            <li class="jvs-ligne">
                                <span>{format!("{} : du {} au {}", d.nom, d.du.format("%d/%m/%Y"), d.au.format("%d/%m/%Y"))}</span>
                                <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().visio_distance_lever(id).await?;
                                        Ok("Levé.".to_string())
                                    });
                                })>"Lever"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <details>
                    <summary>"Noter un élève qui suit à distance"</summary>
                    <RechercheEleve id="visio-distance-eleve" libelle="Élève" on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
                    {move || choisi.get().map(|(_, n)| view! { <p role="status">{format!("Élève choisi : {n}")}</p> })}
                    <ChampTexte id="visio-distance-du" libelle="Du" genre="date" valeur=du/>
                    <ChampTexte id="visio-distance-au" libelle="Au" genre="date" valeur=au/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(poser)>"Enregistrer"</Bouton>
                </details>
            </section>
        })}
    }
}
