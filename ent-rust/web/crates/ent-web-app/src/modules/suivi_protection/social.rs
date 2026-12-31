//! Socle 36, service social : `/web/suivi/social` (assistante sociale) : entretiens sans note, accompagnements et
//! démarches codées, aide en nature. La remise des repas ou titres est tenue par le gestionnaire sur l'écran du fonds
//! social, sans aucun motif. Le serveur décide de tout (niveau 1, cercle social, droits).

use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::preoccupations::libelles;
use super::GardePersonnel;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

const DEMARCHES: [(&str, &str); 8] = [
    ("bourse", "Bourse"),
    ("cantine", "Cantine"),
    ("transport", "Transport"),
    ("sante", "Santé"),
    ("logement", "Logement"),
    ("aide_financiere", "Aide financière"),
    ("handicap", "Handicap"),
    ("autre", "Autre"),
];

fn libelle_demarches(codes: &str) -> String {
    codes
        .split(',')
        .filter_map(|c| DEMARCHES.iter().find(|d| d.0 == c).map(|d| d.1))
        .collect::<Vec<_>>()
        .join(", ")
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
pub fn PageSocial() -> impl IntoView {
    view! {
        <Title text="Service social"/>
        <GardePersonnel titre="Service social" sous_titre="Entretiens, accompagnements et aides en nature : aucune note ni motif ici.">
            <ContenuSocial/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuSocial() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        version.get();
        async {
            let s = session::client().suivi_social().await?;
            let ids = s
                .entretiens
                .iter()
                .map(|e| e.eleve_id)
                .chain(s.accompagnements.iter().map(|a| a.eleve_id))
                .collect();
            Ok::<_, ent_web_api::ApiError>((s, libelles(ids).await))
        }
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let nature = RwSignal::new("eleve".to_string());
    let duree = RwSignal::new("30".to_string());
    let aide = RwSignal::new("repas".to_string());
    let quantite = RwSignal::new("10".to_string());
    let au = RwSignal::new(String::new());
    let demarche = RwSignal::new("bourse".to_string());
    let choisi = move || {
        let c = eleve.get_untracked().map(|e| e.0);
        if c.is_none() {
            ecriture
                .erreur
                .set(Some("Choisissez d'abord l'élève.".into()));
        }
        c
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="social-geste-titre">
            <h2 id="social-geste-titre">"Pour un élève"</h2>
            {move || match eleve.get() {
                Some((_, n)) => view! {
                    <p>{format!("Élève : {n} ")}<Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer"</Bouton></p>
                }.into_any(),
                None => view! { <RechercheEleve id="social-eleve" libelle="Élève" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/> }.into_any(),
            }}
            <Selection id="social-nature" libelle="Entretien avec" valeur=nature options=options(&[("eleve", "L'élève"), ("famille", "La famille"), ("partenaire", "Un partenaire")])/>
            <ChampTexte id="social-duree" libelle="Durée en minutes" valeur=duree genre="number"/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Some(id) = choisi() else { return };
                let (n, d) = (nature.get_untracked(), duree.get_untracked().trim().parse::<i32>().unwrap_or(0));
                ecriture.lancer(async move { session::client().suivi_social_entretien(id, aujourdhui(), d, &n).await.map(|()| "Entretien d'aujourd'hui enregistré.".to_string()) });
            })>"Enregistrer un entretien d'aujourd'hui"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Some(id) = choisi() else { return };
                ecriture.lancer(async move { session::client().suivi_social_ouvrir(id).await.map(|()| "Accompagnement ouvert.".to_string()) });
            })>"Ouvrir un accompagnement"</Bouton>
            <h3>"Aide en nature, sans facture"</h3>
            <Selection id="social-aide" libelle="Nature" valeur=aide options=options(&[("repas", "Repas"), ("transport", "Transport"), ("fournitures", "Fournitures"), ("autre", "Autre")])/>
            <ChampTexte id="social-quantite" libelle="Quantité" valeur=quantite genre="number"/>
            <ChampTexte id="social-au" libelle="Valable jusqu'au" valeur=au genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Some(id) = choisi() else { return };
                let Ok(fin) = chrono::NaiveDate::parse_from_str(au.get_untracked().trim(), "%Y-%m-%d") else {
                    ecriture.erreur.set(Some("Indiquez la date de fin.".into()));
                    return;
                };
                let (n, q) = (aide.get_untracked(), quantite.get_untracked().trim().parse::<i32>().unwrap_or(0));
                ecriture.lancer(async move { session::client().suivi_aide_nature_accorder(id, &n, q, aujourdhui(), fin).await.map(|()| "Aide accordée.".to_string()) });
            })>"Accorder l'aide"</Bouton>
        </section>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((s, noms))) => {
                let noms2 = noms.clone();
                view! {
                    <section aria-labelledby="social-acc-titre">
                        <h2 id="social-acc-titre">"Accompagnements"</h2>
                        {s.accompagnements.is_empty().then(|| view! { <EtatVide titre="Aucun accompagnement" message="Rien n'est ouvert."/> })}
                        <Selection id="social-demarche" libelle="Démarche à noter" valeur=demarche options=options(&DEMARCHES)/>
                        <ul class="jvs-liste">
                            {s.accompagnements.into_iter().map(|a| {
                                let id = a.id;
                                let n = noms.get(&a.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                                view! {
                                    <li class="jvs-ligne">
                                        <h3>{n}</h3>
                                        <p>{format!("Ouvert le {}. Démarches : {}", date_longue(a.ouvert_le), libelle_demarches(&a.demarches))}</p>
                                        {match a.clos_le {
                                            Some(d) => view! { <Badge libelle=format!("Clos le {}", date_longue(d)) ton=TonEtat::Neutre/> }.into_any(),
                                            None => view! {
                                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                                    let c = demarche.get_untracked();
                                                    ecriture.lancer(async move { session::client().suivi_social_demarche(id, &c).await.map(|()| "Démarche notée.".to_string()) });
                                                })>"Noter la démarche"</Bouton>
                                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move { session::client().suivi_social_clore(id, "abouti").await.map(|()| "Accompagnement clos.".to_string()) });
                                                })>"Clore (abouti)"</Bouton>
                                            }.into_any(),
                                        }}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                    <section aria-labelledby="social-ent-titre">
                        <h2 id="social-ent-titre">"Entretiens de l'année"</h2>
                        <ul>
                            {s.entretiens.into_iter().map(|e| view! {
                                <li>{format!("{} : {} ({} min, {})", date_longue(e.le), noms2.get(&e.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string()), e.duree_minutes,
                                    match e.nature_code.as_str() { "famille" => "famille", "partenaire" => "partenaire", _ => "élève" })}</li>
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
        }}
    }
}

/// Sur l'écran du fonds social : les repas et titres à remettre aujourd'hui (gestionnaire), sans motif.
#[component]
pub(super) fn AidesAServir() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let aides = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_aides_nature().await }
    });
    view! {
        {move || aides.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="aides-servir-titre">
                <h2 id="aides-servir-titre">"Aides en nature à remettre"</h2>
                <RetourEcriture ecriture=ecriture/>
                <ul class="jvs-liste">
                    {l.into_iter().map(|a| {
                        let id = a.id;
                        let nature = match a.nature_code.as_str() { "repas" => "repas", "transport" => "titres de transport", "fournitures" => "fournitures", _ => "aide" };
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("{} : {} {} restant(s) sur {}, jusqu'au {}", a.eleve, a.restant, nature, a.quantite, date_longue(a.au))}</p>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().suivi_aide_nature_remettre(id, 1).await.map(|()| "Remise notée.".to_string())
                                }))>"Noter une remise"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}
