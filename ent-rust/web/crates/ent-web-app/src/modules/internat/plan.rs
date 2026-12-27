//! **Plan des lits et séjours** (socle 41, lot I1) : page `/web/internat/plan`. Plan par zone sans nom d'élève
//! (R-IT32) ; pour un élève choisi : séjours et rythmes, affectation ou changement de chambre, dérogation,
//! interdiction de contact. Le serveur juge droits, public des chambres, contacts interdits et capacité.

use ent_types::internat::{
    AffectationSaisieDto, ChambreEtendueDto, ChangementChambreDto, DerogationSaisieDto,
    InterdictionContactSaisieDto, PlanChambreDto, RythmeSaisieDto, SejourDto,
};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Statistique,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_pilotage::{
    date_fr, date_saisie, resume_chambre, resume_rythme, rythme, JOURS, MOTIFS_AFFECTATION,
};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, x)| (c.to_string(), x.to_string()))
        .collect()
}

#[component]
pub fn PagePlanInternat() -> impl IntoView {
    let moteur = use_droits_moteur();
    let jour = RwSignal::new(aujourdhui().to_string());
    let version = RwSignal::new(0u32);
    let plan = LocalResource::new(move || {
        let _ = version.get();
        let j = date_saisie(&jour.get());
        async move { session::client().internat_plan(j).await }
    });
    view! {
        <Title text="Internat : plan et séjours"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Plan des lits et séjours".to_string()
            sous_titre="Lits libres et occupés par zone, sans nom d'élève. Choisissez un élève pour gérer son séjour et sa chambre.".to_string()
        />
        <ChampTexte id="plan-jour" libelle="Plan au" valeur=jour genre="date"/>
        {move || match plan.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du plan…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
            Some(Ok(p)) => {
                let (libres, occupes, neutralises) = (p.lits_libres, p.lits_occupes, p.lits_neutralises);
                let vide = p.zones.is_empty() && p.chambres_sans_zone.is_empty();
                view! {
                    <div class="ui-grille-stats">
                        <Statistique libelle="Lits libres" valeur=Signal::derive(move || libres.to_string())/>
                        <Statistique libelle="Lits occupés" valeur=Signal::derive(move || occupes.to_string())/>
                        <Statistique libelle="Lits neutralisés" valeur=Signal::derive(move || neutralises.to_string())/>
                    </div>
                    {vide.then(|| view! { <EtatVide titre="Aucune chambre" message="Déclarez les zones et les chambres dans « Zones, chambres et réglages »."/> })}
                    {p.zones.into_iter().map(|z| view! {
                        <section class="classe-section" aria-label=z.zone.libelle.clone()>
                            <h2>{z.zone.libelle.clone()}</h2>
                            <ListeChambres chambres=z.chambres/>
                        </section>
                    }).collect_view()}
                    {(!p.chambres_sans_zone.is_empty()).then(|| view! {
                        <section class="classe-section" aria-label="Sans zone">
                            <h2>"Chambres sans zone"</h2>
                            <ListeChambres chambres=p.chambres_sans_zone/>
                        </section>
                    })}
                }.into_any()
            }
        }}
        {move || moteur.get().a("internat.gerer").then(|| view! { <GestionEleve version=version/> })}
    }
}

#[component]
fn ListeChambres(chambres: Vec<PlanChambreDto>) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {chambres.into_iter().map(|c| {
                let resume = resume_chambre(&c);
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{format!("Chambre {} · {}, étage {}", c.code, c.batiment, c.etage)}</span>
                            <span class="ui-liste__detail">{resume}</span>
                            <span class="ui-liste__detail">
                                {c.accessible_pmr.then(|| view! { <Badge libelle="Accessible"/> })}
                                {(c.etat != "active").then(|| view! { <Badge libelle="Fermée" ton=TonEtat::Avertissement/> })}
                            </span>
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn GestionEleve(version: RwSignal<u32>) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let chambres = LocalResource::new(|| async { session::client().chambres_internat().await });
    view! {
        <section class="classe-section" aria-labelledby="plan-eleve">
            <h2 id="plan-eleve">"Séjour et chambre d'un élève"</h2>
            <ChoixEleve id="plan-choix".to_string() choisi=eleve/>
            {move || match (eleve.get(), chambres.get()) {
                (None, _) => view! { <p class="texte-attenue">"Cherchez un élève interne."</p> }.into_any(),
                (Some(_), None) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                (Some(_), Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| chambres.refetch())/> }.into_any(),
                (Some((id, nom)), Some(Ok(c))) => view! { <FicheEleve eleve=id nom=nom chambres=c version=version/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FicheEleve(
    eleve: Uuid,
    nom: String,
    chambres: Vec<ChambreEtendueDto>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let relire = RwSignal::new(0u32);
    let sejours = LocalResource::new(move || {
        let _ = relire.get();
        async move { session::client().internat_sejours(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        relire.update(|v| *v += 1);
        version.update(|v| *v += 1);
    }));
    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            chambres
                .iter()
                .filter(|c| c.actif)
                .map(|c| (c.id.to_string(), format!("{} {}", c.batiment, c.code))),
        )
        .collect();
    let choix = StoredValue::new(choix);
    let synchroniser = move |(): ()| {
        ecriture.lancer(async move {
            let l = session::client()
                .internat_synchroniser_sejours(eleve)
                .await?;
            Ok(format!(
                "Séjours synchronisés avec le régime ({}).",
                l.len()
            ))
        });
    };
    view! {
        <h3>{nom}</h3>
        <RetourEcriture ecriture=ecriture/>
        {move || match sejours.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des séjours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sejours.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun séjour d'internat : il naît du régime de l'élève."</p> }.into_any(),
            Some(Ok(l)) => view! { <Sejours sejours=l ecriture=ecriture/> }.into_any(),
        }}
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(synchroniser)>
                "Relire le régime de l'élève"
            </Bouton>
        </div>
        <Affectation eleve=eleve choix=choix ecriture=ecriture/>
        <Derogation eleve=eleve choix=choix ecriture=ecriture/>
        <Interdiction eleve=eleve ecriture=ecriture/>
    }
}

#[component]
fn Sejours(sejours: Vec<SejourDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {sejours.into_iter().map(|s| {
                let fin = s.au.map_or_else(|| "en cours".to_string(), |d| format!("jusqu'au {}", date_fr(d)));
                let dernier = s.rythmes.last().map(|r| format!("Rythme depuis le {} : {}", date_fr(r.du), resume_rythme(&r.jours)));
                let ouvert = s.au.is_none();
                let id = s.id;
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{format!("Séjour du {}, {fin}", date_fr(s.du))}</span>
                            {dernier.map(|d| view! { <span class="ui-liste__detail">{d}</span> })}
                            {ouvert.then(|| view! { <FormRythme sejour=id ecriture=ecriture/> })}
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn FormRythme(sejour: Uuid, ecriture: Ecriture) -> impl IntoView {
    let du = RwSignal::new(aujourdhui().to_string());
    let cases: Vec<RwSignal<bool>> = (0..7).map(|i| RwSignal::new(i < 4 || i == 6)).collect();
    let lues = cases.clone();
    let enregistrer = move |(): ()| {
        let Some(jour) = date_saisie(&du.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date de début.".to_string()));
        };
        let mut v = [false; 7];
        for (i, c) in lues.iter().enumerate() {
            v[i] = c.get_untracked();
        }
        let saisie = RythmeSaisieDto {
            du: jour,
            jours: rythme(v),
        };
        ecriture.lancer(async move {
            session::client()
                .internat_definir_rythme(sejour, &saisie)
                .await?;
            Ok("Rythme enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Changer les soirs attendus"</summary>
            <ChampTexte id=format!("ry-du-{sejour}") libelle="À partir du" valeur=du genre="date"/>
            {cases.into_iter().enumerate().map(|(i, c)| view! {
                <Case id=format!("ry-{sejour}-{i}") libelle=JOURS[i] coche=c/>
            }).collect_view()}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer le rythme"</Bouton>
        </details>
    }
}

#[component]
fn Affectation(
    eleve: Uuid,
    choix: StoredValue<Vec<(String, String)>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let chambre = RwSignal::new(String::new());
    let debut = RwSignal::new(aujourdhui().to_string());
    let motif = RwSignal::new("rentree".to_string());
    let geste = RwSignal::new("affecter".to_string());
    let accessible = RwSignal::new(false);
    let envoyer = move |(): ()| {
        let (Ok(chambre_id), Some(jour)) = (
            Uuid::parse_str(&chambre.get_untracked()),
            date_saisie(&debut.get_untracked()),
        ) else {
            return ecriture
                .erreur
                .set(Some("Choisissez la chambre et la date.".to_string()));
        };
        let code = motif.get_untracked();
        let besoin = accessible.get_untracked();
        if geste.get_untracked() == "affecter" {
            let s = AffectationSaisieDto {
                eleve_id: eleve,
                chambre_id,
                lit_id: None,
                debut: jour,
                motif_code: Some(code),
                besoin_accessibilite: besoin,
            };
            ecriture.lancer(async move {
                let a = session::client().internat_affecter(&s).await?;
                Ok(match a.lit_numero {
                    Some(n) => format!("Élève affecté (lit {n})."),
                    None => "Élève affecté.".to_string(),
                })
            });
        } else {
            let s = ChangementChambreDto {
                chambre_id,
                lit_id: None,
                date_effet: jour,
                motif_code: code,
                besoin_accessibilite: besoin,
            };
            ecriture.lancer(async move {
                session::client()
                    .internat_changer_chambre(eleve, &s)
                    .await?;
                Ok("Changement de chambre enregistré.".to_string())
            });
        }
    };
    view! {
        <details>
            <summary>"Affecter ou changer de chambre"</summary>
            <Selection id="af-geste" libelle="Geste" valeur=geste options=options(&[("affecter", "Première affectation"), ("changer", "Changer de chambre")])/>
            <Selection id="af-chambre" libelle="Chambre" valeur=chambre options=choix.get_value()/>
            <ChampTexte id="af-debut" libelle="À partir du" valeur=debut genre="date"/>
            <Selection id="af-motif" libelle="Motif" valeur=motif options=options(&MOTIFS_AFFECTATION)/>
            <Case id="af-pmr" libelle="Besoin d'une chambre accessible" coche=accessible/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Derogation(
    eleve: Uuid,
    choix: StoredValue<Vec<(String, String)>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let nature = RwSignal::new("public_chambre".to_string());
    let chambre = RwSignal::new(String::new());
    let autre = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(String::new());
    let envoyer = move |(): ()| {
        let Some(debut) = date_saisie(&du.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date de début.".to_string()));
        };
        let n = nature.get_untracked();
        let (chambre_id, avec_eleve_id) = if n == "public_chambre" {
            (Uuid::parse_str(&chambre.get_untracked()).ok(), None)
        } else {
            (None, autre.get_untracked().map(|(i, _)| i))
        };
        if chambre_id.is_none() && avec_eleve_id.is_none() {
            return ecriture
                .erreur
                .set(Some("Choisissez la chambre ou l'autre élève.".to_string()));
        }
        let s = DerogationSaisieDto {
            eleve_id: eleve,
            nature: n,
            chambre_id,
            avec_eleve_id,
            du: debut,
            au: date_saisie(&au.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().internat_derogation(&s).await?;
            Ok("Dérogation enregistrée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Dérogation (direction)"</summary>
            <p class="texte-attenue">"Le motif n'est jamais affiché. Réservé à la direction."</p>
            <Selection id="de-nature" libelle="Nature" valeur=nature options=options(&[("public_chambre", "Chambre d'un autre public"), ("interdiction_contact", "Passer outre une interdiction de contact")])/>
            {move || if nature.get() == "public_chambre" {
                view! { <Selection id="de-chambre" libelle="Chambre" valeur=chambre options=choix.get_value()/> }.into_any()
            } else {
                view! { <p>"Autre élève"</p> <ChoixEleve id="de-autre".to_string() choisi=autre/> }.into_any()
            }}
            <ChampTexte id="de-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="de-au" libelle="Au (facultatif)" valeur=au genre="date"/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Accorder"</Bouton>
        </details>
    }
}

#[component]
fn Interdiction(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let autre = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(String::new());
    let envoyer = move |(): ()| {
        let (Some((autre_id, _)), Some(debut)) =
            (autre.get_untracked(), date_saisie(&du.get_untracked()))
        else {
            return ecriture
                .erreur
                .set(Some("Choisissez l'autre élève et la date.".to_string()));
        };
        let s = InterdictionContactSaisieDto {
            eleve_a_id: eleve,
            eleve_b_id: autre_id,
            du: debut,
            au: date_saisie(&au.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().internat_interdiction_contact(&s).await?;
            Ok("Interdiction de contact posée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Interdiction de contact"</summary>
            <p class="texte-attenue">"Les deux élèves ne partageront ni chambre ni répartition. Aucun motif n'est saisi ici."</p>
            <ChoixEleve id="ic-autre".to_string() choisi=autre/>
            <ChampTexte id="ic-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="ic-au" libelle="Au (facultatif)" valeur=au genre="date"/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Poser l'interdiction"</Bouton>
        </details>
    }
}
