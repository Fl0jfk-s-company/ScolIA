//! **Purges du périscolaire** (socle 43, PSC-239) : ce qui est échu selon les durées validées, détruit à la demande d'une
//! personne désignée, jamais tout seul. Affiché sur la page des activités ; le serveur décide des droits.

use ent_types::internat_pilotage::PurgeInternatDto;
use ent_web_ui::Squelette;
use leptos::prelude::*;

use crate::modules::internat::confirme::BoutonConfirme;
use crate::modules::internat::modele_pilotage::date_fr;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Purges() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let apercu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().periscolaire_purges().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="per-purges">
            <h2 id="per-purges">"Données d'activités et de cars arrivées à échéance"</h2>
            <p class="texte-attenue">"Les durées sont celles validées dans la conservation des données. Les élèves dont les données sont gelées sont épargnés. Une destruction est définitive."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=3 libelle="Calcul des échéances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| view! { <Ligne p=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(p: PurgeInternatDto, ecriture: Ecriture) -> impl IntoView {
    let libelle = match p.categorie.as_str() {
        "presences" => "Présences et départs des activités",
        "transports" => "Abonnements de car terminés",
        "cantine_passages" => "Passages au self",
        "cantine_consignes" => "Consultations des consignes alimentaires",
        _ => "Covoiturage",
    };
    let detail = match (p.duree_mois, p.jusqu_au) {
        (Some(mois), Some(limite)) => format!(
            "Gardé {mois} mois. {} ligne(s) échue(s), jusqu'au {}.",
            p.lignes,
            date_fr(limite)
        ),
        _ => "Aucune durée validée : rien ne peut être détruit.".to_string(),
    };
    let categorie = StoredValue::new(p.categorie.clone());
    let detruire = Callback::new(move |()| {
        ecriture.lancer(async move {
            let r = session::client()
                .periscolaire_purger(&categorie.get_value())
                .await?;
            Ok(format!("{} ligne(s) détruite(s).", r.lignes))
        });
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{libelle}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            <div class="ui-liste__actions">
                {(p.lignes > 0).then(|| view! {
                    <BoutonConfirme id=format!("per-purge-{}", p.categorie) libelle="Détruire" titre=format!("Détruire : {libelle}") danger=true
                        message=format!("{} ligne(s) seront détruites définitivement. Continuer ?", p.lignes)
                        desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_confirmer=detruire/>
                })}
            </div>
        </li>
    }
}
