//! « Mon anniversaire » : jour et mois seulement, et le choix de ne pas l'afficher.

use ent_types::anniversaires::{JourMoisBody, MonAnniversaireDto};
use ent_web_ui::{Bouton, Case, ChampTexte, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::anniversaires::modele::{jour_mois, lire_saisie};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn MonAnniversaire(agent: Uuid) -> impl IntoView {
    let moi = LocalResource::new(move || async move { session::client().mon_anniversaire().await });
    view! {
        <section class="classe-section" aria-labelledby="mon-anniversaire">
            <h2 id="mon-anniversaire">"Mon anniversaire"</h2>
            {move || match moi.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| moi.refetch())/> }.into_any(),
                Some(Ok(m)) => view! { <Saisie agent=agent initial=m/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Saisie(agent: Uuid, initial: MonAnniversaireDto) -> impl IntoView {
    let texte = match (initial.jour, initial.mois) {
        (Some(j), Some(m)) => jour_mois(j, m),
        _ => String::new(),
    };
    let date = RwSignal::new(texte);
    let masque = RwSignal::new(initial.masque);
    let enregistre = StoredValue::new(initial.masque);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let enregistrer = move |_| {
        let saisie = date.get_untracked();
        let voulue = if saisie.trim().is_empty() {
            None
        } else {
            match lire_saisie(&saisie) {
                Some((jour, mois)) => Some(JourMoisBody { jour, mois }),
                None => {
                    ecriture
                        .erreur
                        .set(Some("Écrivez le jour et le mois : JJ/MM.".to_string()));
                    return;
                }
            }
        };
        ecriture.lancer(async move {
            let efface = voulue.is_none();
            session::client().regler_mon_anniversaire(voulue).await?;
            Ok(if efface {
                "Anniversaire effacé.".to_string()
            } else {
                "Anniversaire enregistré.".to_string()
            })
        });
    };
    Effect::new(move |_| {
        let voulu = masque.get();
        if voulu == enregistre.get_value() {
            return;
        }
        enregistre.set_value(voulu);
        ecriture.lancer(async move {
            match session::client()
                .retrait_anniversaire("agents", agent, Some(voulu))
                .await
            {
                Ok(_) => Ok("Choix enregistré.".to_string()),
                Err(e) => {
                    enregistre.set_value(!voulu);
                    masque.set(!voulu);
                    Err(e)
                }
            }
        });
    });
    view! {
        <ChampTexte id="mon-anniversaire-date" libelle="Jour et mois (JJ/MM)" valeur=date
            aide="Aucune année n'est demandée. Laissez vide pour effacer."/>
        <div class="ui-barre-action">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer la date"</Bouton>
        </div>
        <Case id="mon-anniversaire-masque" libelle="Ne pas l'afficher" coche=masque desactive=ecriture.en_cours/>
        <RetourEcriture ecriture=ecriture/>
    }
}
