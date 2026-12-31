//! Sous la campagne des délégués : où en est l'enchaînement des élections de l'année, et les éco-délégués, délégués
//! d'internat et ambassadeurs, désignés sans scrutin.

use chrono::{Months, NaiveDate};
use ent_web_ui::{Badge, Bouton, Selection, TonEtat, Variante};
use leptos::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn libelle_role(nature: &str) -> &'static str {
    match nature {
        "eco_delegue" => "Éco-délégué",
        "delegue_internat" => "Délégué d'internat",
        _ => "Ambassadeur",
    }
}

#[component]
pub fn Enchainement() -> impl IntoView {
    let etapes = LocalResource::new(|| async { session::client().elections_enchainement().await });
    view! {
        {move || match etapes.get() {
            Some(Ok(l)) if !l.is_empty() => Some(view! {
                <section aria-label="Enchaînement des élections">
                    <h2 class="vs-section-titre">"Enchaînement des élections"</h2>
                    <ol>{l.into_iter().map(|e| view! {
                        <li>
                            <Badge libelle=if e.fait { "Fait" } else { "À faire" } ton=if e.fait { TonEtat::Ok } else { TonEtat::Neutre }/>
                            {format!(" {} : {}", e.libelle, e.detail)}
                        </li>
                    }).collect_view()}</ol>
                </section>
            }),
            _ => None,
        }}
    }
}

#[component]
pub fn Referents() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().referents_eleves().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let nature = RwSignal::new("eco_delegue".to_string());
    let designer = Callback::new(move |(eleve, _nom): (Uuid, String)| {
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .post_json(
                    "/referents-eleves",
                    json!({ "nature": n, "eleve_id": eleve }),
                )
                .await?;
            Ok("Désignation enregistrée.".to_string())
        });
    });
    view! {
        <section aria-label="Éco-délégués et délégués d'internat">
            <h2 class="vs-section-titre">"Éco-délégués, internat, ambassadeurs"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                Some(Ok(d)) => Some(view! {
                    {(!d.classes_sans_eco_delegue.is_empty()).then(|| view! { <p>{format!("Classes sans éco-délégué : {}.", d.classes_sans_eco_delegue.join(", "))}</p> })}
                    <ul class="jvs-liste">{d.liste.into_iter().map(|r| {
                        let id = r.id;
                        view! { <li>
                            {format!("{} : {}{}", libelle_role(&r.nature), r.nom, r.classe.map_or_else(String::new, |c| format!(" ({c})")))}
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().post_json(&format!("/referents-eleves/{id}/retrait"), json!({})).await?;
                                    Ok("Désignation retirée.".to_string())
                                });
                            })>"Retirer"</Bouton>
                        </li> }
                    }).collect_view()}</ul>
                }),
                _ => None,
            }}
            <Selection id="ref-nature" libelle="Rôle" valeur=nature options=vec![
                ("eco_delegue".to_string(), "Éco-délégué".to_string()),
                ("delegue_internat".to_string(), "Délégué d'internat".to_string()),
                ("ambassadeur".to_string(), "Ambassadeur".to_string()),
            ]/>
            <RechercheEleve id="ref-eleve" libelle="Rechercher l'élève" action="Désigner" on_choisir=designer/>
        </section>
    }
}

#[component]
pub fn AlertesInstances() -> impl IntoView {
    let alertes = LocalResource::new(|| async { session::client().instances_alertes().await });
    view! {
        {move || match alertes.get() {
            Some(Ok(l)) if !l.is_empty() => Some(view! {
                <ul class="jvs-liste">{l.into_iter().map(|a| view! { <li><Badge libelle="Alerte" ton=TonEtat::Avertissement/>{format!(" {a}")}</li> }).collect_view()}</ul>
            }),
            _ => None,
        }}
    }
}

#[component]
pub fn EngagementsAProposer() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().engagements_a_proposer().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        {move || match donnees.get() {
            Some(Ok(l)) if !l.is_empty() => Some(view! {
                <section aria-label="Engagements à porter au livret">
                    <h2 class="vs-section-titre">"Engagements à porter au livret"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="jvs-liste">{l.into_iter().map(|x| {
                        let (eleve, libelle) = (x.eleve_id, x.libelle.clone());
                        view! { <li>
                            {format!("{} : {}", x.nom, x.libelle)}
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                let l = libelle.clone();
                                ecriture.lancer(async move {
                                    session::client().lsl_engagement_ajouter(eleve, l).await?;
                                    Ok("Porté au livret.".to_string())
                                });
                            })>"Porter au livret"</Bouton>
                        </li> }
                    }).collect_view()}</ul>
                </section>
            }),
            _ => None,
        }}
    }
}

#[component]
pub fn MesDonneesElectorales() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let telecharger = Callback::new(move |_| {
        ecriture.lancer(async move {
            let octets = session::client().mes_donnees_electorales().await?;
            crate::noyau::telechargement::enregistrer_telechargement(
                "mes-donnees-elections.txt",
                "text/plain",
                &octets,
            )
            .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Fichier téléchargé.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=telecharger>"Télécharger mes données d'élections"</Bouton>
    }
}

/// Échéances du tableau de tri (BO n° 24 du 16 juin 2005), à partir du jour du scrutin. Aucune destruction sans le visa du
/// service d'archives (code du patrimoine, R212-14).
fn echeances_conservation(scrutin: NaiveDate) -> Vec<(&'static str, NaiveDate)> {
    let plus = |mois: u32| {
        scrutin
            .checked_add_months(Months::new(mois))
            .unwrap_or(scrutin)
    };
    vec![
        (
            "Bulletins : trier après 3 mois (un exemplaire gardé)",
            plus(3),
        ),
        (
            "Professions de foi : conservées, à verser après 1 an",
            plus(12),
        ),
        (
            "Listes électorales et circulaires : détruire après 2 mandats",
            plus(24),
        ),
        (
            "Procès-verbaux de dépouillement : trier après 2 mandats",
            plus(24),
        ),
    ]
}

#[component]
pub fn Conservation(scrutin: NaiveDate) -> impl IntoView {
    view! {
        <details>
            <summary>"Conservation des pièces"</summary>
            <ul>{echeances_conservation(scrutin).into_iter().map(|(quoi, le)| view! { <li>{format!("{quoi} : le {}", le.format("%d/%m/%Y"))}</li> }).collect_view()}</ul>
            <p class="champ-aide">"Aucune destruction sans le visa du service d'archives."</p>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_echeances_partent_du_scrutin() {
        let j = NaiveDate::from_ymd_opt(2026, 10, 9).unwrap();
        let e = echeances_conservation(j);
        assert_eq!(e[0].1, NaiveDate::from_ymd_opt(2027, 1, 9).unwrap());
        assert_eq!(e[2].1, NaiveDate::from_ymd_opt(2028, 10, 9).unwrap());
    }
}
