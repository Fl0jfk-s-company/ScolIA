//! Accès temporaires (socle 7, lot D16) : la direction choisit des documents du registre, des personnes et une date de
//! fin ; chaque bénéficiaire les consulte à son nom, filigranés. Le serveur décide de tout.

use chrono::{NaiveDate, TimeZone, Utc};
use ent_types::documents_acces::{AccesTemporaireDto, DemandeAccesDto, DossierControleDto};
use ent_types::documents_coffre::{FiltreRegistreDto, LigneRegistreDto};
use ent_web_api::lien_document_acces;
use ent_web_ui::{Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

/// Nombre de documents montrés à la fois : au-delà, on précise la recherche.
const AFFICHES_MAX: usize = 40;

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

/// Les documents du registre qui correspondent à la recherche (titre ou numéro, sans tenir compte de la casse). Un titre
/// neutre est celui d'un document que la direction n'ouvre pas : il ne se communique pas non plus.
pub fn trouver(registre: &[LigneRegistreDto], recherche: &str) -> Vec<LigneRegistreDto> {
    let mots: Vec<String> = recherche
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    registre
        .iter()
        .filter(|d| !d.titre_neutre_servi)
        .filter(|d| {
            let texte = format!(
                "{} {}",
                d.titre,
                d.numero_affiche.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            mots.iter().all(|m| texte.contains(m))
        })
        .cloned()
        .collect()
}

/// La direction ouvre et ferme les accès. Toute autre personne (famille, professeur, invité) ne voit cette partie que si un
/// dossier lui est ouvert.
#[component]
pub fn AccesTemporaires() -> impl IntoView {
    let ctx = session::use_session();
    let gere = Memo::new(move |_| {
        ctx.moi
            .get()
            .and_then(Result::ok)
            .is_some_and(|m| m.role == "direction")
    });
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().acces_temporaires().await }
    });
    let titre = || view! { <h2 id="acc-titre" class="vs-section-titre">"Accès temporaires"</h2> };
    view! {
        {move || {
            let gere = gere.get();
            match liste.get() {
                None if !gere => ().into_any(),
                Some(Ok(l)) if !gere && l.is_empty() => ().into_any(),
                Some(Ok(l)) if !gere => view! {
                    <section aria-labelledby="acc-titre">
                        {titre()}
                        <p class="texte-attenue">"Ces documents vous sont ouverts jusqu'à la date indiquée. Chaque page porte votre nom, et chaque lecture est enregistrée."</p>
                        <ul class="ui-liste">{l.into_iter().map(|x| view! { <LigneAcces a=x gere=false ecriture=ecriture/> }).collect_view()}</ul>
                    </section>
                }.into_any(),
                Some(Err(e)) if !gere => view! {
                    <section aria-labelledby="acc-titre">
                        {titre()}
                        <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                    </section>
                }.into_any(),
                _ => ().into_any(),
            }
        }}
        {move || gere.get().then(|| view! {
            <section aria-labelledby="acc-titre">
                {titre()}
                <RetourEcriture ecriture=ecriture/>
                <Ouvrir ecriture=ecriture version=version/>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accès" message="Aucun accès n'a été ouvert."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="ui-liste">{l.into_iter().map(|x| view! { <LigneAcces a=x gere=true ecriture=ecriture/> }).collect_view()}</ul>
                    }.into_any(),
                }}
            </section>
        })}
    }
}

#[component]
fn LigneAcces(a: AccesTemporaireDto, gere: bool, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let etat = if a.clos {
        "Fermé".to_string()
    } else {
        format!("Jusqu'au {}", a.jusqu_au.format("%d/%m/%Y"))
    };
    let gestion = gere && !a.clos;
    let suivi = if gere {
        format!(
            "{etat} · {} personne(s), {} consultation(s)",
            a.nb_beneficiaires, a.nb_consultations
        )
    } else {
        etat
    };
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
                <span class="texte-attenue">{suivi}</span>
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
fn Ouvrir(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let motif = RwSignal::new("instance".to_string());
    let libelle = RwSignal::new(String::new());
    let emails = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let choisis = RwSignal::new(Vec::<Uuid>::new());
    let registre = LocalResource::new(move || async move {
        session::client()
            .coffre_registre(&FiltreRegistreDto {
                etat: Some("emis".into()),
                limite: Some(500),
                ..Default::default()
            })
            .await
    });
    // Un accès ouvert vide la sélection : un second clic n'ouvre pas deux fois le même dossier.
    Effect::new(move |avant: Option<u32>| {
        let v = version.get();
        if avant.is_some_and(|a| a != v) {
            choisis.set(Vec::new());
            libelle.set(String::new());
            emails.set(String::new());
            recherche.set(String::new());
        }
        v
    });
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        ecriture.lancer(async move {
            let jusqu_au = fin(&date.get_untracked()).ok_or_else(|| {
                ent_web_api::ApiError::Invalide("Indiquez le dernier jour.".into())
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
    let exporter = move |_| {
        ecriture.lancer(async move {
            let octets = session::client()
                .dossier_controle(&DossierControleDto {
                    libelle: libelle.get_untracked(),
                    documents: choisis.get_untracked(),
                })
                .await?;
            enregistrer_telechargement("dossier-controle.zip", "application/zip", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Dossier téléchargé.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Communiquer une sélection de documents"</summary>
            <form class="ra-formulaire" on:submit=ouvrir novalidate>
                <ChampTexte id="acc-libelle" libelle="Intitulé" valeur=libelle requis=true/>
                <ChampTexte id="acc-recherche" libelle="Chercher un document" valeur=recherche genre="search" aide="Nom de l'élève, type ou numéro du document."/>
                {move || match registre.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let complet = l.len() >= 500;
                        let l = StoredValue::new(l);
                        view! {
                            <fieldset>
                                <legend>{move || format!("Documents : {} choisi(s)", choisis.with(Vec::len))}</legend>
                                {move || {
                                    let _ = version.get();
                                    let trouves = l.with_value(|l| trouver(l, &recherche.get()));
                                    let reste = trouves.len().saturating_sub(AFFICHES_MAX);
                                    view! {
                                        {trouves.into_iter().take(AFFICHES_MAX).map(|d| view! { <Choix d=d choisis=choisis/> }).collect_view()}
                                        {(reste > 0).then(|| view! { <p class="texte-attenue">{format!("{reste} autre(s) : précisez la recherche.")}</p> })}
                                    }
                                }}
                                {complet.then(|| view! { <p class="texte-attenue">"Seuls les 500 derniers documents émis sont proposés ici."</p> })}
                            </fieldset>
                        }.into_any()
                    }
                }}
                <Selection id="acc-motif" libelle="Pour" valeur=motif options=vec![
                    ("instance".to_string(), "Un conseil ou une commission".to_string()),
                    ("controle".to_string(), "Un contrôle".to_string()),
                    ("famille_consultation".to_string(), "La consultation par une famille".to_string()),
                    ("contentieux".to_string(), "Un contentieux".to_string()),
                ]/>
                <ChampTexte id="acc-emails" libelle="Adresses des personnes" valeur=emails aide="Des comptes de l'établissement, séparés par des virgules."/>
                <ChampTexte id="acc-date" libelle="Dernier jour" valeur=date genre="date" aide="60 jours au plus."/>
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Ouvrir l'accès"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(exporter)>"Télécharger la sélection et son index"</Bouton>
                </div>
            </form>
        </details>
    }
}

/// Un document à cocher ; le choix survit à une nouvelle recherche.
#[component]
fn Choix(d: LigneRegistreDto, choisis: RwSignal<Vec<Uuid>>) -> impl IntoView {
    let id = d.document_id;
    let coche = RwSignal::new(choisis.with_untracked(|v| v.contains(&id)));
    Effect::new(move |avant: Option<bool>| {
        let oui = coche.get();
        if avant.is_some_and(|a| a != oui) {
            choisis.update(|v| {
                v.retain(|x| *x != id);
                if oui {
                    v.push(id);
                }
            });
        }
        oui
    });
    let libelle = format!("{}, {}", d.titre, d.cree_le.format("%d/%m/%Y"));
    view! { <Case id=format!("acc-{id}") libelle=libelle coche=coche/> }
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

    #[test]
    fn la_recherche_ecarte_les_titres_neutres() {
        let ligne = |titre: &str, neutre: bool| LigneRegistreDto {
            document_id: Uuid::from_u128(1),
            nature_code: "eleve.certificat_scolarite".into(),
            numero_affiche: Some("2026-0007".into()),
            etat: "emis".into(),
            titre: titre.into(),
            titre_neutre_servi: neutre,
            sensibilite: "C2".into(),
            eleve_id: None,
            version_courante: 1,
            cree_le: Utc::now(),
        };
        let l = vec![
            ligne("Certificat — Lou Martin", false),
            ligne("Certificat — Noa Petit", false),
            ligne("Document", true),
        ];
        assert_eq!(trouver(&l, "").len(), 2);
        assert_eq!(trouver(&l, "martin certificat").len(), 1);
        assert_eq!(trouver(&l, "0007").len(), 2);
    }
}
