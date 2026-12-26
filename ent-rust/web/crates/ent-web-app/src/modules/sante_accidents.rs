//! Registre des accidents d'élèves (socle 34) : `/web/sante/accidents`. Déclarer, corriger (les versions restent),
//! annuler, suivre la déclaration à l'assurance, exporter. Droits, module santé et traces : décidés par le serveur.

use chrono::{NaiveDate, NaiveDateTime};
use ent_web_api::{AccidentEleve, SaisieAccidentEleve};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{a_paris, date_heure_paris, date_longue, paris_vers_utc};

const SOINS: [(&str, &str); 8] = [
    ("surveillance", "Surveillance"),
    ("desinfection_pansement", "Désinfection, pansement"),
    ("froid", "Application de froid"),
    ("immobilisation", "Immobilisation"),
    ("position_attente", "Mise en position d'attente"),
    ("appel_15", "Appel du 15"),
    ("secours_sur_place", "Secours venus sur place"),
    ("aucun", "Aucun soin"),
];
const SUITES: [(&str, &str); 5] = [
    ("a_preciser", "À préciser"),
    ("en_classe", "Retour en classe"),
    ("retour_domicile", "Retour au domicile"),
    ("medecin", "Consultation médicale"),
    ("hopital", "Hôpital"),
];
const DECLARATIONS: [(&str, &str); 3] = [
    ("a_faire", "Déclaration à faire"),
    ("faite", "Déclaration faite"),
    ("sans_objet", "Sans déclaration"),
];

fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

#[component]
pub fn PageAccidents() -> impl IntoView {
    let ctx = session::use_session();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Accidents d'élèves"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Registre des accidents d'élèves".to_string()
            sous_titre="Disponible quand le module santé est ouvert. Chaque consultation est journalisée. N'écrivez aucun diagnostic.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !(moteur.get().a("sante.registre.lire") || moteur.get().a("sante.mouvements.lire")) => view! {
                <AccesRefuse message="Cette page est réservée à l'infirmerie, à la vie scolaire et à la direction."/>
            }.into_any(),
            Some(Ok(_)) => view! { <Registre/> }.into_any(),
        }}
    }
}

#[component]
fn Registre() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let edition = RwSignal::new(None::<AccidentEleve>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        edition.set(None);
        version.update(|v| *v += 1);
    }));
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let periode = RwSignal::new((None::<NaiveDate>, None::<NaiveDate>));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let (d, a) = periode.get();
        async move { session::client().accidents_eleves(d, a).await }
    });
    let afficher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        periode.set((
            du.get_untracked().parse().ok(),
            au.get_untracked().parse().ok(),
        ));
    };
    let exporter = move |_: ()| {
        let (d, a) = periode.get_untracked();
        ecriture.lancer(async move {
            let octets = session::client().accidents_export(d, a).await?;
            enregistrer_telechargement("registre-accidents.csv", "text/csv", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Registre exporté.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || {
            let existante = edition.get();
            view! { <Fiche existante=existante edition=edition ecriture=ecriture/> }
        }}
        <section class="classe-section" aria-labelledby="acc-liste">
            <h2 id="acc-liste">"Accidents enregistrés"</h2>
            <form on:submit=afficher novalidate=true>
                <ChampTexte id="acc-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="acc-au" libelle="Au" valeur=au genre="date"/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Afficher"</Bouton>
            </form>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(exporter)>"Exporter (CSV)"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accident sur la période"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|a| view! { <Ligne a=a edition=edition/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(a: AccidentEleve, edition: RwSignal<Option<AccidentEleve>>) -> impl IntoView {
    let soins = a
        .soins
        .iter()
        .map(|s| libelle(&SOINS, s))
        .collect::<Vec<_>>()
        .join(", ");
    let detail = format!(
        "{} · {} · {}",
        date_heure_paris(a.survenu_le),
        a.lieu,
        libelle(&SUITES, &a.suite),
    );
    let assurance = match a.declaration_le {
        Some(d) => format!("Assurance : déclaré le {}", date_longue(d)),
        None => libelle(&DECLARATIONS, &a.declaration),
    };
    let titre = match &a.classe {
        Some(c) => format!("{} ({c})", a.eleve_nom),
        None => a.eleve_nom.clone(),
    };
    let circonstances = a.circonstances.clone();
    let temoins = (!a.temoins.is_empty()).then(|| format!("Témoins : {}", a.temoins));
    let complement = (!a.complement.is_empty()).then(|| a.complement.clone());
    let annule = a.annule;
    let a_faire = a.declaration == "a_faire" && !annule;
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{titre}</span>
                <span class="ui-liste__detail">{detail}</span>
                <span>{circonstances}</span>
                <span class="ui-liste__detail">{soins}</span>
                {temoins.map(|t| view! { <span class="ui-liste__detail">{t}</span> })}
                {complement.map(|t| view! { <span class="ui-liste__detail">{t}</span> })}
                <Badge libelle=assurance ton=if a_faire { TonEtat::Avertissement } else { TonEtat::Neutre }/>
                {annule.then(|| view! { <Badge libelle="Annulé" ton=TonEtat::Neutre/> })}
            </div>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| edition.set(Some(a.clone())))>"Corriger"</Bouton>
        </li>
    }
}

#[component]
fn Fiche(
    existante: Option<AccidentEleve>,
    edition: RwSignal<Option<AccidentEleve>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let e = existante.as_ref();
    let eleve = RwSignal::new(e.map(|a| (a.eleve_id, a.eleve_nom.clone())));
    let quand = RwSignal::new(
        e.map(|a| a_paris(a.survenu_le).format("%Y-%m-%dT%H:%M").to_string())
            .unwrap_or_default(),
    );
    let lieu = RwSignal::new(e.map(|a| a.lieu.clone()).unwrap_or_default());
    let circonstances = RwSignal::new(e.map(|a| a.circonstances.clone()).unwrap_or_default());
    let temoins = RwSignal::new(e.map(|a| a.temoins.clone()).unwrap_or_default());
    let complement = RwSignal::new(e.map(|a| a.complement.clone()).unwrap_or_default());
    let suite = RwSignal::new(
        e.map(|a| a.suite.clone())
            .unwrap_or_else(|| "a_preciser".into()),
    );
    let declaration = RwSignal::new(
        e.map(|a| a.declaration.clone())
            .unwrap_or_else(|| "a_faire".into()),
    );
    let declaree_le = RwSignal::new(
        e.and_then(|a| a.declaration_le)
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let reference = RwSignal::new(
        e.and_then(|a| a.declaration_reference.clone())
            .unwrap_or_default(),
    );
    let soins: Vec<(&'static str, &'static str, RwSignal<bool>)> = SOINS
        .iter()
        .map(|(c, l)| {
            let coche = e.is_some_and(|a| a.soins.iter().any(|s| s == c));
            (*c, *l, RwSignal::new(coche))
        })
        .collect();
    let coches: Vec<(&'static str, RwSignal<bool>)> =
        soins.iter().map(|(c, _, s)| (*c, *s)).collect();
    let coches = StoredValue::new(coches);
    let cle = e.map(|a| (a.accident_id, a.version));
    let enregistrer = move |annule: bool| {
        let Some((eleve_id, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        let Ok(local) = NaiveDateTime::parse_from_str(&quand.get_untracked(), "%Y-%m-%dT%H:%M")
        else {
            ecriture.erreur.set(Some(
                "Indiquez la date et l'heure de l'accident.".to_string(),
            ));
            return;
        };
        let decl = declaration.get_untracked();
        let fiche = SaisieAccidentEleve {
            eleve_id,
            survenu_le: paris_vers_utc(local),
            lieu: lieu.get_untracked(),
            circonstances: circonstances.get_untracked(),
            soins: coches.with_value(|c| {
                c.iter()
                    .filter(|(_, s)| s.get_untracked())
                    .map(|(code, _)| (*code).to_string())
                    .collect()
            }),
            temoins: temoins.get_untracked(),
            suite: suite.get_untracked(),
            complement: complement.get_untracked(),
            declaration_le: (decl == "faite")
                .then(|| declaree_le.get_untracked().parse().ok())
                .flatten(),
            declaration: decl,
            declaration_reference: Some(reference.get_untracked()).filter(|r| !r.trim().is_empty()),
        };
        ecriture.lancer(async move {
            match cle {
                Some((id, v)) => {
                    session::client()
                        .accident_corriger(id, v, annule, &fiche)
                        .await?
                }
                None => session::client().accident_declarer(&fiche).await?,
            }
            Ok(if annule {
                "Fiche annulée."
            } else {
                "Accident enregistré."
            }
            .to_string())
        });
    };
    let en_correction = cle.is_some();
    view! {
        <section class="classe-section" aria-labelledby="acc-fiche">
            <h2 id="acc-fiche">{if en_correction { "Corriger une fiche" } else { "Déclarer un accident" }}</h2>
            {(!en_correction).then(|| view! {
                <RechercheEleve id="acc-eleve" libelle="Élève" on_choisir=Callback::new(move |c: (Uuid, String)| eleve.set(Some(c)))/>
            })}
            {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève : {nom}")}</p> })}
            <ChampTexte id="acc-quand" libelle="Date et heure" valeur=quand genre="datetime-local" requis=true/>
            <ChampTexte id="acc-lieu" libelle="Lieu" valeur=lieu requis=true/>
            <ZoneTexte id="acc-circonstances" libelle="Circonstances (les faits, sans diagnostic)" valeur=circonstances requis=true/>
            <fieldset>
                <legend>"Premiers soins"</legend>
                {soins.into_iter().map(|(c, l, s)| view! { <Case id=format!("acc-soin-{c}") libelle=l coche=s/> }).collect_view()}
            </fieldset>
            <ZoneTexte id="acc-temoins" libelle="Témoins" valeur=temoins/>
            <Selection id="acc-suite" libelle="Suites" valeur=suite options=options(&SUITES)/>
            <ZoneTexte id="acc-complement" libelle="Complément sur les suites (famille prévenue, etc.)" valeur=complement/>
            <Selection id="acc-declaration" libelle="Déclaration à l'assurance" valeur=declaration options=options(&DECLARATIONS)/>
            <ChampTexte id="acc-declaree-le" libelle="Déclarée le (si faite)" valeur=declaree_le genre="date"/>
            <ChampTexte id="acc-reference" libelle="Référence de l'assureur" valeur=reference/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(false))>"Enregistrer"</Bouton>
            {en_correction.then(|| view! {
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| enregistrer(true))>"Annuler cette fiche"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| edition.set(None))>"Abandonner la correction"</Bouton>
            })}
        </section>
    }
}
