//! File « Rectorat » (ABP-216, 217, 279) : les absences des agents de l'État à transmettre, leur export, le
//! marquage « transmise » en lot et le bordereau d'un jour.

use chrono::NaiveDate;
use ent_types::absences_personnels::TransmissionRectoratDto;
use ent_web_ui::{Bouton, Case, ChampTexte, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::commun::lancer_export;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn ligne(l: &TransmissionRectoratDto) -> String {
    let mut t = format!(
        "{} {} : {} du {} au {} ({} jour(s))",
        l.nom.to_uppercase(),
        l.prenom,
        l.nature_libelle.as_deref().unwrap_or("nature à préciser"),
        l.du.format("%d/%m/%Y"),
        l.au.format("%d/%m/%Y"),
        l.jours_calendaires
    );
    if let Some(r) = l.arret_recu_le {
        t.push_str(&format!(", arrêt reçu le {}", r.format("%d/%m/%Y")));
    }
    t
}

#[component]
pub fn Rectorat() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().absp_a_transmettre().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let erreur = RwSignal::new(None::<String>);
    let jour = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let bordereau = move |_| {
        let Ok(j) = NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d") else {
            erreur.set(Some("Indiquez le jour de transmission.".into()));
            return;
        };
        lancer_export(
            async move { session::client().absp_rectorat_csv(Some(j)).await },
            "bordereau-rectorat.csv",
            erreur,
            ecriture,
        );
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|e| view! { <p class="absp-erreur" role="alert">{e}</p> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des absences à transmettre…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien à transmettre" message="Toutes les absences des agents de l'État prises en compte ont été transmises."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ATransmettre lignes=l ecriture=ecriture erreur=erreur/> }.into_any(),
        }}
        <section class="absp-section" aria-labelledby="absp-bordereau">
            <h2 id="absp-bordereau" class="vs-section-titre">"Bordereau d'un envoi"</h2>
            <ChampTexte id="absp-bordereau-jour" libelle="Transmises le" genre="date" valeur=jour/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(bordereau)>"Télécharger le bordereau (CSV)"</Bouton>
        </section>
    }
}

#[component]
fn ATransmettre(
    lignes: Vec<TransmissionRectoratDto>,
    ecriture: Ecriture,
    erreur: RwSignal<Option<String>>,
) -> impl IntoView {
    let cases: Vec<(Uuid, RwSignal<bool>)> = lignes
        .iter()
        .map(|l| (l.absence_id, RwSignal::new(true)))
        .collect();
    let choix = StoredValue::new(cases.clone());
    let exporter = move |_| {
        lancer_export(
            async move { session::client().absp_rectorat_csv(None).await },
            "absences-rectorat.csv",
            erreur,
            ecriture,
        );
    };
    let transmettre = move |_| {
        let ids: Vec<Uuid> = choix.with_value(|c| {
            c.iter()
                .filter(|x| x.1.get_untracked())
                .map(|x| x.0)
                .collect()
        });
        ecriture.lancer(async move {
            if ids.is_empty() {
                return Ok("Cochez les absences transmises.".to_string());
            }
            let b = session::client().absp_marquer_transmises(ids).await?;
            let mut t = format!("{} absence(s) marquée(s) transmise(s).", b.transmises);
            if b.ecartees > 0 {
                t.push_str(&format!(
                    " {} à traiter à part (la vôtre, ou déjà changée).",
                    b.ecartees
                ));
            }
            Ok(t)
        });
    };
    view! {
        <p class="texte-attenue">{format!("{} absence(s) à transmettre.", lignes.len())}</p>
        <ul class="ui-liste">
            {lignes.iter().zip(cases).map(|(l, (id, coche))| view! {
                <li class="ui-liste__element"><Case id=format!("absp-rect-{id}") libelle=ligne(l) coche=coche/></li>
            }).collect_view()}
        </ul>
        <p class="absp-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(exporter)>"Exporter la liste (CSV)"</Bouton>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(transmettre)>"Marquer les cochées transmises"</Bouton>
        </p>
    }
}
