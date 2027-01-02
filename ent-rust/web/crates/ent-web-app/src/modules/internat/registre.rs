//! **Registre et indicateurs** (socle 41, lot I12) : page `/web/internat/registre`. Tableau de bord agrégé (sans
//! nom), registre des élèves internes daté et figé (R. 442-1, direction) et journal des lectures sensibles. Le serveur
//! décide des droits.

use chrono::{Duration, NaiveDate};
use ent_types::internat_pilotage::IndicateursInternatDto;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, Squelette, Statistique, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_commun::use_est_direction;
use super::modele_pilotage::{date_fr, date_saisie, taux_occupation};
use super::purges::Purges;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

#[component]
pub fn PageRegistreInternat() -> impl IntoView {
    let direction = use_est_direction();
    let moteur = crate::noyau::coquille::use_droits_moteur();
    let du = RwSignal::new((aujourdhui() - Duration::days(30)).to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    view! {
        <Title text="Internat : registre et indicateurs"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Registre et indicateurs".to_string()
            sous_titre="Des comptes sans nom pour piloter ; le registre des internes, daté et figé, pour les autorités.".to_string()
        />
        <section class="classe-section" aria-labelledby="reg-ind">
            <h2 id="reg-ind">"Indicateurs"</h2>
            <ChampTexte id="ind-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="ind-au" libelle="Au" valeur=au genre="date"/>
            {move || match (date_saisie(&du.get()), date_saisie(&au.get())) {
                (Some(d), Some(a)) => view! {
                    <Indicateurs du=d au=a/>
                    {move || direction.get().then(|| view! {
                        <p><a href=format!("/web/api/internat/indicateurs/csv?du={d}&au={a}") download="internat-statistiques.csv">
                            "Télécharger les statistiques (CSV)"
                        </a></p>
                    })}
                }.into_any(),
                _ => view! { <p class="texte-attenue">"Indiquez la période."</p> }.into_any(),
            }}
        </section>
        {move || direction.get().then(|| view! { <Registre/> <Journal/> })}
        {move || moteur.get().a("conservation.lots.valider").then(|| view! { <Purges/> })}
    }
}

#[component]
fn Indicateurs(du: NaiveDate, au: NaiveDate) -> impl IntoView {
    let r =
        LocalResource::new(
            move || async move { session::client().internat_indicateurs(du, au).await },
        );
    view! {
        {move || match r.get() {
            None => view! { <Squelette lignes=3 libelle="Calcul des indicateurs…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            Some(Ok(i)) => view! { <Tuiles i=i/> }.into_any(),
        }}
    }
}

#[component]
fn Tuiles(i: IndicateursInternatDto) -> impl IntoView {
    let tuile = |libelle: &'static str, valeur: String| {
        view! { <Statistique libelle=libelle valeur=Signal::derive(move || valeur.clone())/> }
    };
    let occupation = taux_occupation(i.lits_occupes, i.lits)
        .map_or_else(|| "Sans lit".to_string(), |t| format!("{t} %"));
    let delai = i
        .delai_moyen_cloture_min
        .map_or_else(|| "Sans cas clos".to_string(), |m| format!("{m} min"));
    view! {
        <div class="ui-grille-stats">
            {tuile("Internes", i.internes.to_string())}
            {tuile("Occupation", format!("{occupation} ({} / {})", i.lits_occupes, i.lits))}
            {tuile("Appels validés", format!("{} / {}", i.appels_valides, i.appels_ouverts))}
            {tuile("Absences constatées", i.absences_constatees.to_string())}
            {tuile("Cas ouverts", i.cas_ouverts.to_string())}
            {tuile("Cas clos", i.cas_clos.to_string())}
            {tuile("Délai moyen de clôture", delai)}
            {tuile("Événements (critiques)", format!("{} ({})", i.evenements, i.evenements_critiques))}
            {tuile("Exercices (de nuit)", format!("{} ({})", i.exercices, i.exercices_de_nuit))}
        </div>
    }
}

#[component]
fn Registre() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_registres().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let date = RwSignal::new(aujourdhui().to_string());
    let ouvert = RwSignal::new(None::<Uuid>);
    let produire = move |(): ()| {
        let d = date_saisie(&date.get_untracked());
        ecriture.lancer(async move {
            let r = session::client().internat_produire_registre(d).await?;
            ouvert.set(Some(r.registre.id));
            Ok(format!(
                "Registre produit : {} ligne(s).",
                r.registre.nb_lignes
            ))
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="reg-reg">
            <h2 id="reg-reg">"Registre des élèves internes"</h2>
            <p class="texte-attenue">"Chaque production est figée. Toute lecture est journalisée."</p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="reg-date" libelle="Arrêté au" valeur=date genre="date"/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(produire)>"Produire le registre"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des registres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun registre produit."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("Registre au {}", date_fr(r.au_date))}</span>
                                        <span class="ui-liste__detail">{format!("{} ligne(s)", r.nb_lignes)}</span>
                                        {move || (ouvert.get() == Some(id)).then(|| view! { <Lignes id=id/> })}
                                    </div>
                                    <div class="ui-liste__actions">
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))>"Consulter"</Bouton>
                                        <a href=format!("/web/api/internat/registre/{id}/csv") download="registre-internes.csv">"Télécharger (CSV)"</a>
                                    </div>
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
fn Lignes(id: Uuid) -> impl IntoView {
    let r =
        LocalResource::new(move || async move { session::client().internat_registre(id).await });
    view! {
        {move || match r.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            Some(Ok(d)) => view! {
                <ul class="ui-liste">
                    {d.lignes.into_iter().map(|l| {
                        let sortie = l.sortie.map_or_else(|| "présent".to_string(), |s| format!("sorti le {}", date_fr(s)));
                        view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} {}", l.nom, l.prenom)}</span>
                                    <span class="ui-liste__detail">{format!("Entré le {}, {sortie}", date_fr(l.entree))}</span>
                                    <span class="ui-liste__detail">{l.adresse}</span>
                                    <span class="ui-liste__detail">{l.responsables}</span>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Journal() -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <section class="classe-section" aria-labelledby="reg-journal">
            <h2 id="reg-journal">"Journal des lectures sensibles"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Afficher ou masquer"</Bouton>
            {move || ouvert.get().then(|| view! { <Lectures/> })}
        </section>
    }
}

#[component]
fn Lectures() -> impl IntoView {
    let r = LocalResource::new(|| async { session::client().internat_lectures_sensibles().await });
    let a_revoir = RwSignal::new(false);
    view! {
        <Case id="reg-a-revoir" libelle="Lectures à revoir seulement" coche=a_revoir/>
        <p class="texte-attenue">"À revoir : beaucoup de lectures en une heure, ou la nuit sans être de service. Les deux se règlent dans les réglages de l'établissement."</p>
        {move || match r.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let seulement = a_revoir.get();
                let l: Vec<_> = l.into_iter().filter(|e| !seulement || e.inhabituelle.is_some()).collect();
                if l.is_empty() {
                    view! { <p class="texte-attenue">"Aucune lecture à afficher."</p> }.into_any()
                } else {
                    view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|e| {
                                let nom = if e.nom.is_empty() { "compte supprimé".to_string() } else { e.nom };
                                view! {
                                    <li class="ui-liste__element">
                                        <span class="ui-liste__principal">
                                            {format!("{} · {} · {nom}", date_heure_paris(e.a), e.objet)}
                                        </span>
                                        {e.inhabituelle.map(|m| {
                                            let t = if m == "massive" { "Lecture massive" } else { "Hors service" };
                                            view! { <Badge ton=TonEtat::Avertissement libelle=t.to_string()/> }
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
        }}
    }
}
