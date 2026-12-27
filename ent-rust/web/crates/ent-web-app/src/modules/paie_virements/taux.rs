//! Taux et paramètres nationaux : saisie, puis validation par une seconde personne (`rh.parametrer`).

use ent_types::paie_rh::{ParametreDto, SaisirParametreBody};
use ent_types::paie_virements::TauxNationauxDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{aide_unite, phrase_valeur, valeur_saisie};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageTauxPaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Taux de paie"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Taux et paramètres nationaux".to_string()
            sous_titre="Une personne saisit la valeur et sa source, une autre la valide.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_parametrer_paie() {
            view! { <Taux/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui paramètre la paie."/> }.into_any()
        }}
    }
}

#[component]
fn Taux() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_taux_nationaux().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match vue.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du référentiel…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(v)) => vue_taux(v, ecriture).into_any(),
        }}
    }
}

fn vue_taux(v: TauxNationauxDto, ecriture: Ecriture) -> impl IntoView {
    let TauxNationauxDto {
        peut_modifier,
        catalogue,
        valeurs,
        mes_saisies,
    } = v;
    let (a_valider, en_vigueur): (Vec<_>, Vec<_>) =
        valeurs.into_iter().partition(|p| p.etat == "saisi");
    let code = RwSignal::new(String::new());
    let cle = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let url = RwSignal::new(String::new());
    let codes: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            catalogue
                .iter()
                .map(|c| (c.code.clone(), c.code.replace('_', " "))),
        )
        .collect();
    let catalogue = StoredValue::new(catalogue);
    let choisi = move |c: String| catalogue.with_value(|l| l.iter().find(|x| x.code == c).cloned());
    let saisir = Callback::new(move |_| {
        let entree = choisi(code.get_untracked());
        let (cle_, v_, du_, source_, url_) = (
            cle.get_untracked().trim().to_string(),
            valeur.get_untracked(),
            du.get_untracked(),
            source.get_untracked(),
            url.get_untracked().trim().to_string(),
        );
        ecriture.lancer(async move {
            let invalide = |m: &str| ApiError::Invalide(m.to_string());
            let e = entree.ok_or_else(|| invalide("Choisissez le paramètre."))?;
            let corps = SaisirParametreBody {
                valeur: valeur_saisie(&v_, &e.unite).ok_or_else(|| invalide("Valeur invalide."))?,
                code: e.code,
                cle: if e.cle_requise { cle_ } else { String::new() },
                idcc: e.conventionnel.then(|| "3218".to_string()),
                du: du_
                    .parse()
                    .map_err(|_| invalide("Date d'effet invalide."))?,
                au: None,
                source_texte: source_,
                source_url: (!url_.is_empty()).then_some(url_),
            };
            session::client().paie_taux_saisir(&corps).await?;
            valeur.set(String::new());
            Ok("Valeur saisie : une autre personne doit la valider.".to_string())
        });
    });
    view! {
        {(!peut_modifier).then(|| view! {
            <p role="note">"Ce référentiel est commun à tous les établissements de cette plateforme : seul l'opérateur de la plateforme le modifie."</p>
        })}
        <section class="rhe-section" aria-labelledby="tx-attente">
            <h2 id="tx-attente" class="vs-section-titre">"À valider"</h2>
            {if a_valider.is_empty() {
                view! { <EtatVide titre="Rien à valider" message="Aucune valeur saisie n'attend."/> }.into_any()
            } else {
                view! {
                    <ul class="rhe-liste">
                        {a_valider.into_iter().map(|p| {
                            let id = p.id;
                            let mienne = mes_saisies.contains(&id);
                            view! {
                                <li class="rhe-ligne">
                                    {resume(p)}
                                    {mienne.then(|| view! { <span class="texte-attenue">"saisie par vous : une autre personne la valide"</span> })}
                                    {(peut_modifier && !mienne).then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_taux_valider(id).await?;
                                                Ok("Valeur validée.".to_string())
                                            });
                                        })>"Valider"</Bouton>
                                    })}
                                    {peut_modifier.then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_taux_retirer(id).await?;
                                                Ok("Valeur retirée.".to_string())
                                            });
                                        })>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        {peut_modifier.then(|| view! {
            <section class="rhe-preuve" aria-label="Saisir une valeur">
                <strong>"Saisir une valeur"</strong>
                <Selection id="tx-code" libelle="Paramètre" valeur=code options=codes requis=true/>
                {move || choisi(code.get()).map(|e| view! {
                    <p class="texte-attenue">{aide_unite(&e.unite)}</p>
                    {e.cle_requise.then(|| view! { <ChampTexte id="tx-cle" libelle="Dimension (catégorie ou tranche)" valeur=cle requis=true/> })}
                })}
                <ChampTexte id="tx-valeur" libelle="Valeur" valeur=valeur requis=true/>
                <ChampTexte id="tx-du" libelle="Applicable à partir du" valeur=du genre="date" requis=true/>
                <ChampTexte id="tx-source" libelle="Source (texte officiel)" valeur=source requis=true/>
                <ChampTexte id="tx-url" libelle="Adresse de la source (https, facultatif)" valeur=url/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=saisir>"Saisir la valeur"</Bouton>
                </div>
            </section>
        })}
        <section class="rhe-section" aria-labelledby="tx-vigueur">
            <h2 id="tx-vigueur" class="vs-section-titre">"Valeurs validées en vigueur ou à venir"</h2>
            <ul class="rhe-liste">
                {en_vigueur.into_iter().map(|p| view! { <li class="rhe-ligne">{resume(p)}</li> }).collect_view()}
            </ul>
        </section>
    }
}

fn resume(p: ParametreDto) -> impl IntoView {
    let nom = if p.cle.is_empty() {
        p.code.replace('_', " ")
    } else {
        format!("{}, {}", p.code.replace('_', " "), p.cle)
    };
    let periode = match p.au {
        Some(au) => format!(
            "du {} au {}",
            p.du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        ),
        None => format!("à partir du {}", p.du.format("%d/%m/%Y")),
    };
    view! {
        <strong>{nom}</strong>
        <span>{phrase_valeur(&p.unite, p.valeur)}</span>
        <span>{periode}</span>
        <span class="texte-attenue">{format!("saisie : {} ; source : {}", p.saisi_par, p.source_texte)}</span>
    }
}
