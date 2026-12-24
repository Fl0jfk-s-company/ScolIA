//! Espace famille : `/web/mon-porte-monnaie`. Le solde (et, pour un payeur, les derniers mouvements) des enfants dont la personne
//! est payeuse ; un élève ne voit que son solde (R-P24, CF-72). Une alerte, jamais un blocage : le repas est toujours servi.

use ent_web_ui::{Badge, EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{libelle_mouvement, texte_etat, ton_etat};
use crate::modules::finances::modele::euros;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_MON_PORTE_MONNAIE: &str = "/web/mon-porte-monnaie";

#[component]
pub fn PageMonPorteMonnaie() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mon_porte_monnaie().await });
    view! {
        <Title text="Porte-monnaie de cantine"/>
        <EnTetePage titre="Porte-monnaie de cantine".to_string()
            sous_titre="Le solde de la cantine. Un solde bas ou négatif ne prive jamais l'élève de repas : pensez à recharger.".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun porte-monnaie" message="La cantine n'est pas gérée par porte-monnaie pour ce compte."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <section class="pile">
                    {l.into_iter().map(|p| view! {
                        <article class="pile carte" aria-label=format!("Porte-monnaie de {}", p.eleve_libelle)>
                            <h2 class="vs-section-titre">{p.eleve_libelle.clone()}</h2>
                            <p class="vs-chiffre">{euros(p.solde_centimes)}</p>
                            <p><Badge libelle=texte_etat(p.etat).to_string() ton=ton_etat(p.etat)/></p>
                            {(!p.mouvements.is_empty()).then(|| view! {
                                <ul aria-label="Derniers mouvements">
                                    {p.mouvements.iter().map(|m| view! {
                                        <li>{format!("{} — {} — {} : solde {}", m.jour.format("%d/%m/%Y"), libelle_mouvement(m), euros(m.montant_centimes), euros(m.solde_apres_centimes))}</li>
                                    }).collect_view()}
                                </ul>
                            })}
                        </article>
                    }).collect_view()}
                </section>
            }.into_any(),
        }}
    }
}
