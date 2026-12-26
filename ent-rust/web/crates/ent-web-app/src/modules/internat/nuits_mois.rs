//! **Nuits du mois** (socle 41, lot I9a) : page `/web/internat/nuits-mois`. Quantités dues, servies et non servies
//! par cause, transmises à la facturation : des nombres, jamais un montant ni un motif (R-IT35). Le serveur décide
//! des droits (`internat.gerer` pour calculer, `facturation.lire` pour lire).

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_demandes::nom_eleve;
use super::modele_pilotage::{date_fr, date_saisie, premier_du_mois};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn libelle_cause(c: &str) -> &'static str {
    match c {
        "fermeture" => "fermeture",
        "stage" => "stage",
        "sejour_scolaire" => "séjour scolaire",
        "absence_famille" => "absence annoncée",
        "decision_etablissement" => "décision de l'établissement",
        _ => "autre",
    }
}

#[component]
pub fn PageNuitsMoisInternat() -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    view! {
        <Title text="Internat : nuits du mois"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Nuits du mois".to_string()
            sous_titre="Les quantités transmises à la facturation. Un recalcul ajoute une version, sans effacer la précédente.".to_string()
        />
        <ChampTexte id="nm-jour" libelle="Mois contenant le" valeur=jour genre="date"/>
        {move || match date_saisie(&jour.get()) {
            None => view! { <p class="texte-attenue">"Indiquez une date."</p> }.into_any(),
            Some(d) => view! { <Mois mois=premier_du_mois(d)/> }.into_any(),
        }}
    }
}

#[component]
fn Mois(mois: NaiveDate) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lignes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_nuits_mois(mois).await }
    });
    let noms = LocalResource::new(|| async {
        session::client()
            .internat_presents()
            .await
            .map(|p| {
                p.zones
                    .iter()
                    .flat_map(|z| z.lignes.iter())
                    .map(|l| (l.eleve_id, nom_eleve(&l.prenom, &l.nom, l.protege)))
                    .collect::<HashMap<Uuid, String>>()
            })
            .unwrap_or_default()
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    let calculer = move |(): ()| {
        ecriture.lancer(async move {
            let r = session::client().internat_calculer_nuits_mois(mois).await?;
            Ok(format!(
                "{} élève(s) calculé(s) jusqu'au {} : {} version(s) nouvelle(s).",
                r.eleves,
                date_fr(r.jusqu_a),
                r.nouvelles_versions
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().a("internat.gerer").then(|| view! {
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(calculer)>"Calculer ce mois"</Bouton>
        })}
        {move || match (lignes.get(), noms.get()) {
            (None, _) | (_, None) => view! { <Squelette lignes=5 libelle="Chargement…"/> }.into_any(),
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
            (Some(Ok(l)), _) if l.is_empty() => view! { <EtatVide titre="Rien de calculé" message="Aucune quantité pour ce mois."/> }.into_any(),
            (Some(Ok(l)), Some(noms)) => view! {
                <table class="ui-table">
                    <caption>"Nuits du mois par interne"</caption>
                    <thead>
                        <tr><th scope="col">"Interne"</th><th scope="col">"Dues"</th><th scope="col">"Servies"</th><th scope="col">"En plus"</th><th scope="col">"Non servies"</th><th scope="col">"Version"</th></tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|n| {
                            let nom = noms.get(&n.eleve_id).cloned().unwrap_or_else(|| "Interne".to_string());
                            let causes = n.non_servies.iter().map(|c| format!("{} ({})", c.nombre, libelle_cause(&c.cause))).collect::<Vec<_>>().join(", ");
                            view! {
                                <tr>
                                    <td>{nom}</td><td>{n.dues}</td><td>{n.servies}</td><td>{n.exceptionnelles}</td>
                                    <td>{causes}</td><td>{n.version}</td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}
