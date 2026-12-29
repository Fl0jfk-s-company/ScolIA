//! Envoi du compte de résultat à la direction des finances publiques (art. R442-18) : échéance et trace, par exercice.

use ent_types::obligations::{EnvoiDdfipDto, NoterEnvoiDdfipBody};
use ent_web_ui::{Badge, Bouton, ChampTexte, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub(super) fn EnvoiDdfip(exercice: RwSignal<String>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        version.get();
        let id = exercice.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => session::client()
                    .envoi_ddfip(id)
                    .await
                    .map(|e| Some((id, e))),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="cg-ddfip">
            <h2 id="cg-ddfip" class="vs-section-titre">"Envoi à la direction des finances publiques"</h2>
            <p class="texte-attenue">"Établissement sous contrat d'association : le compte de résultat part dans les trois mois de la clôture, avec le secteur sous contrat distingué."</p>
            {move || match lu.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p>"Choisissez un exercice."</p> }.into_any(),
                Some(Ok(Some((id, e)))) => view! { <Suivi id=id e=e version=version/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Suivi(id: Uuid, e: EnvoiDdfipDto, version: RwSignal<u32>) -> impl IntoView {
    if !e.concerne {
        return view! { <p>"Votre établissement n'est pas déclaré « privé sous contrat » en comptabilité : rien à envoyer."</p> }
            .into_any();
    }
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let noter = move || {
        let Ok(envoye_le) = date.get_untracked().trim().parse() else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date d'envoi.".into()));
        };
        let r = reference.get_untracked().trim().to_string();
        let b = NoterEnvoiDdfipBody {
            envoye_le,
            reference: (!r.is_empty()).then_some(r),
        };
        ecriture.lancer(async move {
            session::client().noter_envoi_ddfip(id, &b).await?;
            Ok("Envoi noté.".to_string())
        });
    };
    let etat = match e.envoye_le {
        Some(d) => {
            view! { <Badge libelle=format!("Envoyé le {}", d.format("%d/%m/%Y")) ton=TonEtat::Ok/> }
                .into_any()
        }
        None => {
            let jour = aujourdhui();
            let (debut, ton) = if jour > e.echeance {
                ("En retard : à envoyer au plus tard le", TonEtat::Mal)
            } else if jour > e.cloture {
                ("À envoyer au plus tard le", TonEtat::Avertissement)
            } else {
                (
                    "Après la clôture, à envoyer au plus tard le",
                    TonEtat::Neutre,
                )
            };
            view! { <Badge libelle=format!("{debut} {}", e.echeance.format("%d/%m/%Y")) ton=ton/> }
                .into_any()
        }
    };
    view! {
        <p>{etat}{e.reference.map(|r| format!(", référence {r}"))}</p>
        {move || moteur.get().a("comptabilite.valider").then(|| view! {
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); noter(); } novalidate=true>
                <ChampTexte id="cg-ddfip-date" libelle="Date d'envoi" valeur=date genre="date"/>
                <ChampTexte id="cg-ddfip-ref" libelle="Référence (facultative)" valeur=reference/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter l'envoi"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        })}
    }
    .into_any()
}
