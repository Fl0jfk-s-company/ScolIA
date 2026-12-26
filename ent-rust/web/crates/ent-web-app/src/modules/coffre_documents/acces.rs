//! Accès temporaires (socle 7, lot D16) : la direction choisit des documents du registre, des personnes et une date de
//! fin ; chaque bénéficiaire les consulte à son nom, filigranés. Le serveur décide de tout.

use chrono::{NaiveDate, TimeZone, Utc};
use ent_types::documents_acces::{AccesTemporaireDto, DemandeAccesDto};
use ent_types::documents_coffre::FiltreRegistreDto;
use ent_web_api::lien_document_acces;
use ent_web_ui::{Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Adresses saisies, séparées par des virgules, points-virgules ou retours.
pub fn adresses(saisie: &str) -> Vec<String> {
    saisie
        .split([',', ';', ' ', '\n'])
        .map(str::trim)
        .filter(|x| x.contains('@'))
        .map(str::to_string)
        .collect()
}

/// Le dernier jour saisi est inclus jusqu'au soir.
pub fn fin(date: &str) -> Option<chrono::DateTime<Utc>> {
    NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(20, 0, 0))
        .map(|d| Utc.from_utc_datetime(&d))
}

#[component]
pub fn AccesTemporaires() -> impl IntoView {
    let gere = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().acces_temporaires().await }
    });
    // Qui n'est pas du personnel (famille, élève) ne voit la rubrique que si un accès lui est ouvert.
    let droits = use_droits();
    let visible =
        move || droits.get().personnel || matches!(liste.get(), Some(Ok(ref l)) if !l.is_empty());
    view! {
        <section aria-labelledby="acc-titre" hidden=move || !visible()>
            <h2 id="acc-titre" class="vs-section-titre">"Accès temporaires"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || (droits.get().personnel && gere.get().a("documents.registre.lire")).then(|| view! { <Ouvrir ecriture=ecriture/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accès" message="Aucun dossier ne vous est ouvert."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">{l.into_iter().map(|x| view! { <LigneAcces a=x ecriture=ecriture gestion=droits.get_untracked().personnel/> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneAcces(a: AccesTemporaireDto, ecriture: Ecriture, gestion: bool) -> impl IntoView {
    let id = a.id;
    let etat = if a.clos {
        "Fermé".to_string()
    } else {
        format!("Jusqu'au {}", a.jusqu_au.format("%d/%m/%Y"))
    };
    let gestion = gestion && a.documents.is_empty() && !a.clos;
    let fermer = move |_| {
        ecriture.lancer(async move {
            session::client().acces_clore(id).await?;
            Ok("Accès fermé.".to_string())
        });
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{a.libelle.clone()}</span>
                <span class="texte-attenue">{format!("{etat} · {} personne(s), {} consultation(s)", a.nb_beneficiaires, a.nb_consultations)}</span>
                <ul>
                    {a.documents.iter().map(|d| view! {
                        <li><a href=lien_document_acces(id, d.document_id) target="_blank" rel="noopener">{format!("{} (nouvel onglet)", d.titre)}</a></li>
                    }).collect_view()}
                </ul>
            </div>
            {gestion.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(fermer)>"Fermer l'accès"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Ouvrir(ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("instance".to_string());
    let libelle = RwSignal::new(String::new());
    let emails = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let choisis = RwSignal::new(Vec::<Uuid>::new());
    let registre = LocalResource::new(move || async move {
        session::client()
            .coffre_registre(&FiltreRegistreDto {
                etat: Some("emis".into()),
                ..Default::default()
            })
            .await
    });
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        ecriture.lancer(async move {
            let jusqu_au = fin(&date.get_untracked()).ok_or_else(|| {
                ent_web_api::ApiError::Invalide("Indiquez la date de fin (année-mois-jour).".into())
            })?;
            session::client()
                .acces_ouvrir(&DemandeAccesDto {
                    motif: motif.get_untracked(),
                    libelle: libelle.get_untracked(),
                    emails: adresses(&emails.get_untracked()),
                    documents: choisis.get_untracked(),
                    jusqu_au,
                })
                .await?;
            Ok("Accès ouvert.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ouvrir un accès à une sélection de documents"</summary>
            <form class="ra-formulaire" on:submit=ouvrir novalidate>
                <Selection id="acc-motif" libelle="Pour" valeur=motif options=vec![
                    ("instance".to_string(), "Un conseil ou une commission".to_string()),
                    ("controle".to_string(), "Un contrôle".to_string()),
                    ("famille_consultation".to_string(), "La consultation par une famille".to_string()),
                    ("contentieux".to_string(), "Un contentieux".to_string()),
                ]/>
                <ChampTexte id="acc-libelle" libelle="Intitulé" valeur=libelle/>
                <ChampTexte id="acc-emails" libelle="Adresses des personnes" valeur=emails aide="Des comptes de l'établissement, séparés par des virgules."/>
                <ChampTexte id="acc-date" libelle="Dernier jour" valeur=date aide="Année-mois-jour, 60 jours au plus."/>
                {move || match registre.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <fieldset>
                            <legend>"Documents"</legend>
                            {l.into_iter().map(|d| {
                                let id = d.document_id;
                                let coche = RwSignal::new(false);
                                Effect::new(move |_| {
                                    let oui = coche.get();
                                    choisis.update(|v| {
                                        v.retain(|x| *x != id);
                                        if oui {
                                            v.push(id);
                                        }
                                    });
                                });
                                view! { <Case id=format!("acc-{id}") libelle=d.titre coche=coche/> }
                            }).collect_view()}
                        </fieldset>
                    }.into_any(),
                }}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Ouvrir l'accès"</Bouton>
            </form>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_et_date_de_fin() {
        assert_eq!(
            adresses("a@x.fr, b@x.fr;  mauvais"),
            vec!["a@x.fr", "b@x.fr"]
        );
        assert_eq!(
            fin("2027-01-05").map(|d| d.to_rfc3339()),
            Some("2027-01-05T20:00:00+00:00".to_string())
        );
        assert!(fin("demain").is_none());
    }
}
