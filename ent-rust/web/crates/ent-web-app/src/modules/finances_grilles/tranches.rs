//! Tranches de quotient familial d'un brouillon de grille.

use ent_types::finances_grilles::TrancheQfDto;
use ent_web_api::finances_grilles::NouvelleTranche;
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{lire_tranches, LigneTranche};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

const LIGNES: usize = 8;

#[component]
pub fn SaisieTranches(id: Uuid, tranches: Vec<TrancheQfDto>, ecriture: Ecriture) -> impl IntoView {
    let saisie = |c: i64| format!("{},{:02}", c / 100, c % 100);
    let lignes: Vec<[RwSignal<String>; 4]> = (0..LIGNES.max(tranches.len() + 1).min(12))
        .map(|i| {
            let t = tranches.get(i);
            [
                RwSignal::new(t.map(|t| t.code.clone()).unwrap_or_default()),
                RwSignal::new(t.map(|t| t.libelle.clone()).unwrap_or_default()),
                RwSignal::new(t.map(|t| saisie(t.qf_min_centimes)).unwrap_or_default()),
                RwSignal::new(
                    t.and_then(|t| t.qf_max_centimes)
                        .map(saisie)
                        .unwrap_or_default(),
                ),
            ]
        })
        .collect();
    let lignes = StoredValue::new(lignes);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let l: Vec<LigneTranche> = lignes
            .get_value()
            .iter()
            .map(|[c, l, min, max]| LigneTranche {
                code: c.get_untracked(),
                libelle: l.get_untracked(),
                min: min.get_untracked(),
                max: max.get_untracked(),
            })
            .collect();
        let t: Vec<NouvelleTranche> = match lire_tranches(&l) {
            Ok(t) => t,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client().definir_tranches(id, &t).await?;
            Ok("Tranches enregistrées.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="tranches-titre">
            <h2 id="tranches-titre">"Tranches de quotient familial"</h2>
            <p>"Une ligne vide est ignorée. La dernière tranche peut rester sans maximum."</p>
            <form class="ui-formulaire" on:submit=enregistrer novalidate=true>
                {lignes.get_value().into_iter().enumerate().map(|(i, [c, l, min, max])| view! {
                    <fieldset>
                        <legend>{format!("Tranche {}", i + 1)}</legend>
                        <ChampTexte id=format!("tr-code-{i}") libelle="Code" valeur=c/>
                        <ChampTexte id=format!("tr-lib-{i}") libelle="Libellé" valeur=l/>
                        <ChampTexte id=format!("tr-min-{i}") libelle="Quotient à partir de (€)" valeur=min inputmode="decimal"/>
                        <ChampTexte id=format!("tr-max-{i}") libelle="Jusqu'à (€, exclu)" valeur=max inputmode="decimal"/>
                    </fieldset>
                }).collect_view()}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer les tranches"</Bouton>
            </form>
        </section>
    }
}
