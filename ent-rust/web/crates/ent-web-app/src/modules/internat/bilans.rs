//! **Bilans de la semaine** (socle 41, lot I7a) : page `/web/internat/bilans`. Générer les brouillons, relire,
//! retirer ou corriger une ligne, ajouter un fait de liaison relu, publier. Rien ne part sans publication par une
//! personne ; le serveur décide des droits (`internat.gerer`) et refuse toute donnée d'un autre élève.

use std::collections::HashMap;

use chrono::{Duration, NaiveDate};
use ent_types::internat_bilan::{
    BilanDto, BilanFaitAjoutDto, BilanGenererDto, BilanLigneTexteDto, BilanSemaineGenererDto,
};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_demandes::nom_eleve;
use super::modele_pilotage::{date_fr, date_saisie, lundi_de};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageBilansInternat() -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    view! {
        <Title text="Internat : bilans de la semaine"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Bilans de la semaine".to_string()
            sous_titre="Le brouillon est calculé ; vous le relisez, puis vous le publiez. La famille ne voit que les bilans publiés.".to_string()
        />
        <ChampTexte id="bil-jour" libelle="Semaine contenant le" valeur=jour genre="date"/>
        {move || match date_saisie(&jour.get()) {
            None => view! { <p class="texte-attenue">"Indiquez une date."</p> }.into_any(),
            Some(d) => view! { <Semaine lundi=lundi_de(d)/> }.into_any(),
        }}
    }
}

#[component]
fn Semaine(lundi: NaiveDate) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let bilans = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_bilans_semaine(lundi).await }
    });
    // Les noms viennent de la liste des internes de la nuit ; un élève qui n'y figure pas reste désigné « Interne ».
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
    let ouvert = RwSignal::new(None::<Uuid>);
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let tous = move |(): ()| {
        ecriture.lancer(async move {
            let r = session::client()
                .internat_generer_bilans(&BilanSemaineGenererDto { semaine_du: lundi })
                .await?;
            Ok(format!(
                "{} brouillon(s) calculé(s), {} déjà publié(s).",
                r.generes, r.deja_publies
            ))
        });
    };
    let un = move |(): ()| {
        let Some((eleve_id, _)) = choisi.get_untracked() else {
            return ecriture
                .erreur
                .set(Some("Choisissez un élève.".to_string()));
        };
        ecriture.lancer(async move {
            let b = session::client()
                .internat_generer_bilan(&BilanGenererDto {
                    eleve_id,
                    semaine_du: lundi,
                })
                .await?;
            ouvert.set(Some(b.id));
            Ok("Brouillon calculé.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="bil-semaine">
            <h2 id="bil-semaine">{format!("Semaine du {}", date_fr(lundi))}</h2>
            <RetourEcriture ecriture=ecriture/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(tous)>"Calculer les brouillons de tous les internes"</Bouton>
            </div>
            <details>
                <summary>"Calculer pour un élève"</summary>
                <ChoixEleve id="bil-eleve".to_string() choisi=choisi/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(un)>"Calculer son brouillon"</Bouton>
            </details>
            {move || match (bilans.get(), noms.get()) {
                (None, _) | (_, None) => view! { <Squelette lignes=4 libelle="Chargement des bilans…"/> }.into_any(),
                (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilans.refetch())/> }.into_any(),
                (Some(Ok(l)), _) if l.is_empty() => view! { <EtatVide titre="Aucun bilan" message="Calculez les brouillons de cette semaine."/> }.into_any(),
                (Some(Ok(l)), Some(noms)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|b| {
                            let id = b.id;
                            let nom = noms.get(&b.eleve_id).cloned().unwrap_or_else(|| "Interne".to_string());
                            let publie = b.etat == "publie";
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom}</span>
                                        <span class="ui-liste__detail">
                                            {if publie {
                                                view! { <Badge libelle="Publié" ton=TonEtat::Ok/> }.into_any()
                                            } else {
                                                view! { <Badge libelle="Brouillon" ton=TonEtat::Avertissement/> }.into_any()
                                            }}
                                            {format!(" {} ligne(s)", b.lignes.len())}
                                        </span>
                                        {move || (ouvert.get() == Some(id)).then(|| view! { <Detail bilan=b.clone() ecriture=ecriture/> })}
                                    </div>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))>
                                        {move || if ouvert.get() == Some(id) { "Fermer" } else { "Relire" }}
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Detail(bilan: BilanDto, ecriture: Ecriture) -> impl IntoView {
    let id = bilan.id;
    let brouillon = bilan.etat != "publie";
    let lignes = bilan.lignes.clone();
    let publier = move |(): ()| {
        ecriture.lancer(async move {
            session::client().internat_bilan_publier(id).await?;
            Ok("Bilan publié : la famille et l'élève peuvent le lire.".to_string())
        });
    };
    view! {
        <ul class="ui-liste">
            {lignes.into_iter().map(|l| {
                let ligne = l.id;
                let texte = RwSignal::new(l.texte.clone());
                view! {
                    <li class="ui-liste__element">
                        {if brouillon {
                            view! {
                                <div class="ui-liste__principal">
                                    <ChampTexte id=format!("bil-l-{ligne}") libelle="Ligne" valeur=texte/>
                                </div>
                                <div class="ui-liste__actions">
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        let s = BilanLigneTexteDto { texte: texte.get_untracked() };
                                        ecriture.lancer(async move {
                                            session::client().internat_bilan_modifier_ligne(id, ligne, &s).await?;
                                            Ok("Ligne corrigée.".to_string())
                                        });
                                    })>"Enregistrer"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().internat_bilan_retirer_ligne(id, ligne).await?;
                                            Ok("Ligne retirée.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                                </div>
                            }.into_any()
                        } else {
                            view! { <span class="ui-liste__principal">{l.texte.clone()}</span> }.into_any()
                        }}
                    </li>
                }
            }).collect_view()}
        </ul>
        {brouillon.then(|| view! {
            <AjoutFait bilan=bilan.clone() ecriture=ecriture/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(publier)>"Publier le bilan"</Bouton>
            </div>
        })}
    }
}

/// Faits de liaison de l'élève sur les sept nuits de la semaine : on en choisit un et on relit son texte.
#[component]
fn AjoutFait(bilan: BilanDto, ecriture: Ecriture) -> impl IntoView {
    let (id, eleve, lundi) = (bilan.id, bilan.eleve_id, bilan.semaine_du);
    let faits = LocalResource::new(move || async move {
        let mut v = Vec::new();
        for i in 0..7 {
            let nuit = lundi + Duration::days(i);
            v.extend(
                session::client()
                    .liaison_nuit_internat(nuit)
                    .await?
                    .into_iter()
                    .filter(|f| f.eleve_id == eleve && !f.masque),
            );
        }
        Ok::<_, ent_web_api::ApiError>(v)
    });
    let choix = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let envoyer = move |(): ()| {
        let Ok(liaison_id) = Uuid::parse_str(&choix.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez un fait.".to_string()));
        };
        let t = texte.get_untracked().trim().to_string();
        let s = BilanFaitAjoutDto {
            liaison_id,
            texte: (!t.is_empty()).then_some(t),
        };
        ecriture.lancer(async move {
            session::client()
                .internat_bilan_ajouter_fait(id, &s)
                .await?;
            Ok("Fait ajouté au bilan.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ajouter un fait de la semaine"</summary>
            {move || match faits.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des faits…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| faits.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun fait de liaison pour cet élève cette semaine."</p> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.iter().map(|f| (f.id.to_string(), format!("{} : {}", date_fr(f.nuit), f.libelle))))
                        .collect();
                    view! {
                        <Selection id=format!("bil-fait-{id}") libelle="Fait" valeur=choix options=options/>
                        <ChampTexte id=format!("bil-fait-texte-{id}") libelle="Texte relu pour la famille (à défaut, le libellé du fait)" valeur=texte/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Ajouter au bilan"</Bouton>
                    }.into_any()
                }
            }}
        </details>
    }
}
