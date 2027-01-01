//! Formations obligatoires et recyclages (RHP-208) : ce que l'établissement exige, et qui n'est pas à jour.

use chrono::NaiveDate;
use ent_types::paie_rh::{AttesterObligationBody, DefinirObligationBody, SituationObligationDto};
use ent_web_api::ApiError;
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) const TYPES: [(&str, &str); 8] = [
    ("sst", "Sauveteur secouriste du travail"),
    ("incendie", "Sécurité incendie"),
    ("electrique", "Habilitation électrique"),
    ("hygiene_alimentaire", "Hygiène alimentaire"),
    ("produits_chimiques", "Produits chimiques"),
    ("travail_en_hauteur", "Travail en hauteur"),
    ("caces", "Conduite d'engins (CACES)"),
    ("autre", "Autre formation obligatoire"),
];

pub(crate) fn libelle_formation(code: &str) -> String {
    TYPES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
        .to_string()
}

pub(crate) fn phrase_situation(s: &SituationObligationDto) -> (String, &'static str, TonEtat) {
    let le = s.echeance.map(|e| e.format("%d/%m/%Y").to_string());
    match s.statut.as_str() {
        "manquante" => ("Aucune attestation".to_string(), "Manquante", TonEtat::Mal),
        "expiree" => (
            format!("Périmée depuis le {}", le.unwrap_or_default()),
            "Périmée",
            TonEtat::Mal,
        ),
        "a_renouveler" => (
            format!("À recycler avant le {}", le.unwrap_or_default()),
            "À renouveler",
            TonEtat::Avertissement,
        ),
        _ => (
            le.map_or("Sans échéance".to_string(), |d| {
                format!("Valable jusqu'au {d}")
            }),
            "À jour",
            TonEtat::Ok,
        ),
    }
}

#[component]
pub(super) fn Obligations() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let exigees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_obligations().await }
    });
    let suivi = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_suivi_obligations().await }
    });
    let fonctions = LocalResource::new(|| async { session::client().fonctions_catalogue().await });
    let type_ = RwSignal::new("sst".to_string());
    let fonction = RwSignal::new(String::new());
    let mois = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let (t, f, m) = (
            type_.get_untracked(),
            fonction.get_untracked(),
            mois.get_untracked(),
        );
        ecriture.lancer(async move {
            let recyclage_mois = match m.trim() {
                "" => None,
                v => Some(v.parse::<i32>().map_err(|_| {
                    ApiError::Invalide("Périodicité : un nombre de mois.".to_string())
                })?),
            };
            let corps = DefinirObligationBody {
                type_habilitation: t,
                fonction_id: Uuid::parse_str(&f).ok(),
                recyclage_mois,
            };
            session::client().rh_definir_obligation(&corps).await?;
            mois.set(String::new());
            Ok("Obligation ajoutée.".to_string())
        });
    });
    let types: Vec<(String, String)> = TYPES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <section class="rhe-section" aria-labelledby="obl-titre">
            <h2 id="obl-titre" class="vs-section-titre">"Formations obligatoires"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match exigees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des obligations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| exigees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune formation exigée" message="Dites ci-dessous ce que l'établissement exige."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|o| {
                            let id = o.id;
                            let qui = o.fonction.unwrap_or_else(|| "tous les salariés".to_string());
                            let rythme = o.recyclage_mois.map_or(String::new(), |m| format!(", recyclage tous les {m} mois"));
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_formation(&o.type_habilitation)}</strong>
                                    <span>{format!("Pour : {qui}{rythme}")}</span>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().rh_retirer_obligation(id).await?;
                                            Ok("Obligation retirée ; les attestations restent.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="rhe-formulaire">
                <Selection id="obl-type" libelle="Formation exigée" valeur=type_ options=types/>
                {move || {
                    let mut options = vec![(String::new(), "Tous les salariés".to_string())];
                    if let Some(Ok(l)) = fonctions.get() {
                        options.extend(l.into_iter().map(|f| (f.id.to_string(), f.libelle)));
                    }
                    view! { <Selection id="obl-fonction" libelle="Pour" valeur=fonction options=options/> }
                }}
                <ChampTexte id="obl-mois" libelle="Recyclage tous les (mois, vide si l'attestation porte sa date)" valeur=mois inputmode="numeric"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter l'obligation"</Bouton>
            </div>
            {move || match suivi.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => ().into_any(),
                Some(Ok(l)) => view! { <Situations liste=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Situations(liste: Vec<SituationObligationDto>, ecriture: Ecriture) -> impl IntoView {
    let choisie = RwSignal::new(None::<(Uuid, String, String)>);
    let obtenue = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let attester = Callback::new(move |_| {
        let Some((agent_id, type_habilitation, _)) = choisie.get_untracked() else {
            ecriture.manque("Choisissez l'agent et l'habilitation.");
            return;
        };
        let (o, f) = (obtenue.get_untracked(), fin.get_untracked());
        ecriture.lancer(async move {
            let date = |v: &str| {
                NaiveDate::parse_from_str(v, "%Y-%m-%d")
                    .map_err(|_| ApiError::Invalide("Date attendue.".to_string()))
            };
            let corps = AttesterObligationBody {
                agent_id,
                type_habilitation,
                obtenue_le: date(&o)?,
                valide_jusqu_au: if f.is_empty() { None } else { Some(date(&f)?) },
            };
            session::client().rh_attester_obligation(&corps).await?;
            choisie.set(None);
            Ok("Attestation enregistrée.".to_string())
        });
    });
    view! {
        {move || choisie.get().map(|(_, t, nom)| view! {
            <section class="rhe-preuve" aria-label="Saisir une attestation">
                <strong>{format!("{} : {nom}", libelle_formation(&t))}</strong>
                <ChampTexte id="obl-obtenue" libelle="Obtenue le" valeur=obtenue genre="date"/>
                <ChampTexte id="obl-fin" libelle="Valable jusqu'au (facultatif)" valeur=fin genre="date"/>
                <div class="rhe-actions">
                    <Bouton en_cours=ecriture.en_cours on_click=attester>"Enregistrer l'attestation"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisie.set(None))>"Retour"</Bouton>
                </div>
            </section>
        })}
        <ul class="rhe-liste">
            {liste.into_iter().map(|s| {
                let (phrase, badge, ton) = phrase_situation(&s);
                let cle = (s.agent_id, s.type_habilitation.clone(), s.nom.clone());
                view! {
                    <li class="rhe-ligne">
                        <strong>{s.nom}</strong>
                        <span>{libelle_formation(&s.type_habilitation)}</span>
                        <span class="texte-attenue">{phrase}</span>
                        <Badge libelle=badge ton=ton/>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            obtenue.set(String::new());
                            fin.set(String::new());
                            choisie.set(Some(cle.clone()));
                        })>"Saisir une attestation"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
