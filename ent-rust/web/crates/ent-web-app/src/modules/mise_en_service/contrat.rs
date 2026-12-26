//! `/web/direction/contrat` (MS12, MS13) : le contrat de l'établissement avec ScolIA et les factures de l'abonnement. Lecture seule :
//! toute modification passe par la plateforme.

use ent_types::mise_en_service::*;
use ent_web_ui::{Alerte, Badge, EnTetePage, EtatVide, Niveau, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele;
use crate::modules::finances_comptes::modele::euros;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub fn PageMonContrat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().contrat_plateforme().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="Mon contrat"/>
        <EnTetePage surtitre="Mise en service".to_string() titre="Mon contrat".to_string()
            sous_titre="Ce que l'établissement a signé avec ScolIA, et ses factures.".to_string()/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du contrat…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Aucun contrat enregistré" message="L'équipe ScolIA le saisira avec vous."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(c)) => view! { <Contrat c=c/> }.into_any(),
        }}
    }
}

#[component]
fn Contrat(c: ContratVue) -> impl IntoView {
    let jour =
        |d: Option<chrono::NaiveDate>| d.map_or_else(|| "Non fixée".to_string(), date_longue);
    let prix = c.prix_centimes.map_or_else(
        || "Non fixé".to_string(),
        |p| {
            format!(
                "{} hors taxes {}",
                euros(p),
                modele::periode_libelle(c.periodicite.as_deref())
            )
        },
    );
    let sortie = c.preavis_le.is_some() || c.etat == "termine";
    let vide = c.factures.is_empty();
    view! {
        {c.suspendu_motif.map(|m| view! {
            <Alerte niveau=Niveau::Avertissement titre="Contrat suspendu : l'ENT est en lecture seule."><p>{m}</p></Alerte>
        })}
        {sortie.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Pensez à récupérer vos données.">
                <p>"L'export complet de l'établissement se demande dans la protection des données. Rien n'est effacé sans votre accord."</p>
            </Alerte>
        })}
        <dl class="mes-contrat">
            <dt>"État"</dt><dd>{modele::etat_contrat(&c.etat)}</dd>
            <dt>"Offre"</dt><dd>{c.offre.unwrap_or_else(|| "Non fixée".into())}</dd>
            <dt>"Prix"</dt><dd>{prix}</dd>
            <dt>"Début"</dt><dd>{jour(c.debut_le)}</dd>
            <dt>"Fin"</dt><dd>{jour(c.fin_le)}</dd>
            <dt>"Préavis"</dt><dd>{format!("{} jours", c.preavis_jours)}</dd>
            <dt>"Contrat de sous-traitance (protection des données)"</dt><dd>{modele::sous_traitance_libelle(&c.sous_traitance)}</dd>
        </dl>
        <section class="mac-section" aria-labelledby="con-factures">
            <h2 id="con-factures">"Factures"</h2>
            {if vide {
                view! { <EtatVide titre="Aucune facture"/> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {c.factures.into_iter().map(|f| {
                            let (etat, ton) = match (f.avoir, f.annulee, f.payee_le) {
                                (true, _, _) => ("Avoir".to_string(), TonEtat::Info),
                                (_, true, _) => ("Annulée".to_string(), TonEtat::Neutre),
                                (_, _, Some(d)) => (format!("Payée le {}", date_longue(d)), TonEtat::Ok),
                                _ => (format!("À payer avant le {}", date_longue(f.echeance_le)), TonEtat::Avertissement),
                            };
                            let lien = format!("/web/api/mise-en-service/contrat/factures/{}/pdf", f.id);
                            view! {
                                <li class="ui-ligne mes-facture">
                                    <span><strong>{f.numero.clone()}</strong>" "{f.libelle}</span>
                                    <span>{euros(f.ttc_centimes)}</span>
                                    <Badge libelle=etat ton=ton/>
                                    <a href=lien target="_blank" rel="noopener">{format!("Ouvrir {} (nouvel onglet)", f.numero)}</a>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}
