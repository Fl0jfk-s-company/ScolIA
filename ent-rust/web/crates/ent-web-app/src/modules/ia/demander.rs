//! « Demandez à l'assistant » (lot CH6a) : ce qui est reconnaissable sans modèle (aller à un écran, question fréquente,
//! liste) est servi tout de suite ; rien n'est envoyé à un fournisseur.

use ent_web_api::ia_types::{ComprisDto, DemandeTacheIaBody};
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

use super::modele::{self, adresse_destination, libelle_liste};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn Demander() -> impl IntoView {
    let demande = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<String>);
    let lien = RwSignal::new(None::<(&'static str, &'static str)>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let aller = use_navigate();

    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = demande.get_untracked().trim().to_string();
        if d.is_empty() {
            ecriture.manque("Écrivez votre demande.");
            return;
        }
        reponse.set(None);
        lien.set(None);
        let aller = aller.clone();
        ecriture.lancer(async move {
            let ComprisDto { genre, code, classe } = session::client()
                .ia_comprendre(&d)
                .await
                .map_err(modele::erreur_assistant)?;
            let code = code.unwrap_or_default();
            match genre.as_str() {
                "navigation" => {
                    if let Some((adresse, _)) = adresse_destination(&code) {
                        aller(adresse, Default::default());
                    }
                }
                "question" => {
                    let r = session::client()
                        .ia_lancer_tache(&code, &DemandeTacheIaBody::default())
                        .await
                        .map_err(modele::erreur_assistant)?;
                    reponse.set(Some(r.texte));
                }
                "liste" => {
                    let classe = classe.map(|c| format!(" en {c}")).unwrap_or_default();
                    reponse.set(Some(format!("Vous cherchez : {}{classe}. La liste s'ouvre sur l'écran ci-dessous.", libelle_liste(&code))));
                    lien.set(match code.as_str() {
                        "impayes_famille" => adresse_destination("facturation"),
                        "sans_compte" => adresse_destination("eleves"),
                        _ => adresse_destination("absences"),
                    });
                }
                "commande" | "commande_ecran" => {
                    reponse.set(Some("Ce geste se fait à l'écran : l'assistant ne l'exécute pas à votre place.".to_string()));
                    lien.set(adresse_destination("assistant_reglages"));
                }
                _ => reponse.set(Some(
                    "Je n'ai pas reconnu cette demande. Posez une question chiffrée ci-dessous, ou faites reformuler un texte.".to_string(),
                )),
            }
            Ok(String::new())
        });
    };

    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-demander">
            <h2 id="ia-demander">"Demandez à l'assistant"</h2>
            <form on:submit=envoyer>
                <ChampTexte id="ia-demande" libelle="Par exemple : « ouvre les absences », « que dois-je faire ? »" valeur=demande/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Demander"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
            <div aria-live="polite">
                {move || reponse.get().map(|t| view! { <p class="ia-reponse">{t}</p> })}
                {move || lien.get().map(|(adresse, libelle)| view! { <p><a href=adresse>{libelle}</a></p> })}
            </div>
        </section>
    }
}
