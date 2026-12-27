//! « Calendrier de l'année » : `/web/calendrier-annee` (personnel ; écriture avec `referentiel.gerer`). Il rappelle,
//! il n'exécute rien. Aucune date nationale n'est préremplie.

mod gestion;
pub mod modele;

use ent_types::annee_jalons::*;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{a_dater, frise, jour, resume};

#[component]
pub fn PageCalendrierAnnee() -> impl IntoView {
    let ctx = session::use_session();
    let droits = use_droits();
    view! {
        <Title text="Calendrier de l'année"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Calendrier de l'année".to_string()
            sous_titre="Ce qui revient chaque année, et ce qui reste à faire.".to_string()
        />
        <Alerte niveau=Niveau::Info titre="N'écrivez pas de nom de personne dans le libellé d'une échéance."/>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Calendrier/> }.into_any(),
        }}
    }
}

#[component]
fn Calendrier() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let annee = RwSignal::new(String::new());
    let miennes = RwSignal::new(false);
    let donnees = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        version.get();
        async move { session::client().jalons(a).await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Case id="cal-miennes" libelle="Mes échéances seulement" coche=miennes/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du calendrier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(c)) => view! { <Contenu c=c annee=annee miennes=miennes recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(
    c: CalendrierAnneeDto,
    annee: RwSignal<String>,
    miennes: RwSignal<bool>,
    recharger: Callback<()>,
) -> impl IntoView {
    let choix = RwSignal::new(c.annee_id.map(|i| i.to_string()).unwrap_or_default());
    let affichee = choix.get_untracked();
    Effect::new(move |_| {
        let v = choix.get();
        if v != affichee {
            annee.set(v);
        }
    });
    let options: Vec<(String, String)> = c
        .annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect();
    let donnees = StoredValue::new(c.clone());
    let ecriture = Ecriture::nouveau(recharger);
    if c.annee_id.is_none() {
        return view! { <EtatVide titre="Aucune année scolaire" message="Créez d'abord une année dans le référentiel."/> }.into_any();
    }
    view! {
        <Selection id="cal-annee" libelle="Année" valeur=choix options=options/>
        {c.jalons.is_empty().then(|| view! { <EtatVide titre="Aucune échéance" message="La direction peut choisir les échéances proposées."/> })}
        {move || {
            let seulement = miennes.get();
            let d = donnees.get_value();
            // Un jalon désactivé et sans date reste visible de qui peut le réactiver.
            let sans_date = a_dater(&d.jalons, seulement, d.peut_gerer);
            view! {
                {(!sans_date.is_empty()).then(|| view! {
                    <section class="classe-section" aria-label="À dater">
                        <h2>"À dater"</h2>
                        <ul class="ui-liste">
                            {sans_date.into_iter().map(|j| view! { <Dater j=j donnees=donnees ecriture=ecriture recharger=recharger/> }).collect_view()}
                        </ul>
                    </section>
                })}
                {frise(&d.jalons, seulement).into_iter().map(|(mois, l)| view! {
                    <section class="classe-section">
                        <h2>{mois}</h2>
                        <ul class="ui-liste">
                            {l.into_iter().map(|j| view! { <Carte j=j donnees=donnees ecriture=ecriture recharger=recharger/> }).collect_view()}
                        </ul>
                    </section>
                }).collect_view()}
            }
        }}
        <RetourEcriture ecriture=ecriture/>
        {c.peut_gerer.then(|| view! { <gestion::Gestion donnees=donnees recharger=recharger/> })}
    }.into_any()
}

/// Le corps d'une modification reprend le jalon lu (version comprise).
pub(crate) fn corps_de(j: &JalonDto) -> JalonBody {
    JalonBody {
        annee_id: None,
        libelle: j.libelle.clone(),
        consigne: j.consigne.clone(),
        lien: j.lien.clone(),
        date_echeance: j.date_echeance,
        avance_jours: j.avance_jours,
        fonction: j.fonction.clone(),
        responsable_user_id: j.responsable_user_id,
        actif: j.actif,
        etapes: Vec::new(),
        version: Some(j.version),
        reprendre_calculee: false,
    }
}

#[component]
fn Dater(
    j: JalonDto,
    donnees: StoredValue<CalendrierAnneeDto>,
    ecriture: Ecriture,
    recharger: Callback<()>,
) -> impl IntoView {
    let gerer = donnees.with_value(|d| d.peut_gerer);
    let date = RwSignal::new(String::new());
    let id = j.id;
    let libelle = if j.actif {
        j.libelle.clone()
    } else {
        format!("{} (désactivé)", j.libelle)
    };
    let rappel = j.ancienne_date.map(|a| format!("L'an passé : {}", jour(a)));
    let j = StoredValue::new(j);
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__principal">{libelle}</span>
            {rappel.map(|r| view! { <span>{r}</span> })}
            {gerer.then(|| view! {
                <ChampTexte id=format!("cal-date-{id}") libelle="Date" genre="date" valeur=date/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let mut b = j.with_value(corps_de);
                    b.date_echeance = chrono::NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d").ok();
                    if b.date_echeance.is_none() {
                        ecriture.erreur.set(Some("Indiquez une date.".into()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().jalon_enregistrer(Some(id), &b).await?;
                        Ok("Date enregistrée.".to_string())
                    });
                })>"Dater"</Bouton>
                <details>
                    <summary>"Modifier"</summary>
                    <gestion::Formulaire jalon=Some(j.get_value()) donnees=donnees recharger=recharger/>
                </details>
            })}
        </li>
    }
}

#[component]
fn Carte(
    j: JalonDto,
    donnees: StoredValue<CalendrierAnneeDto>,
    ecriture: Ecriture,
    recharger: Callback<()>,
) -> impl IntoView {
    let id = j.id;
    let gerer = donnees.with_value(|d| d.peut_gerer);
    let fait = j.fait_le.is_some();
    let cocher = j.peut_cocher;
    let calculee = j.date_calculee;
    let texte = resume(&j, libelle_fonction(&j.fonction));
    let jalon = StoredValue::new(j.clone());
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__principal">{j.libelle.clone()}</span>
            <span>{texte}</span>
            {j.consigne.clone().map(|c| view! { <p>{c}</p> })}
            <ul>
                {j.etapes.into_iter().map(|e| {
                    let (rang, deja) = (e.rang, e.fait);
                    view! {
                        <li>{if deja { "Fait : " } else { "À faire : " }} {e.libelle}
                            {cocher.then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().jalon_etape_fait(id, rang, !deja).await?;
                                    Ok("Étape mise à jour.".to_string())
                                }))>{if deja { "Rouvrir" } else { "Fait" }}</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {j.lien.clone().map(|l| view! { <a href=l>"Y aller"</a> })}
            {cocher.then(|| view! {
                <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().jalon_fait(id, !fait).await?;
                    Ok(if fait { "Échéance rouverte." } else { "Échéance faite." }.to_string())
                }))>{if fait { "Rouvrir" } else { "Fait" }}</Bouton>
            })}
            {calculee.filter(|_| gerer).map(|d| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let mut b = jalon.with_value(corps_de);
                    b.reprendre_calculee = true;
                    ecriture.lancer(async move {
                        session::client().jalon_enregistrer(Some(id), &b).await?;
                        Ok("Date calculée reprise.".to_string())
                    });
                })>{format!("Reprendre la date calculée ({})", jour(d))}</Bouton>
            })}
            {gerer.then(|| view! {
                <details>
                    <summary>"Modifier"</summary>
                    <gestion::Formulaire jalon=Some(jalon.get_value()) donnees=donnees recharger=recharger/>
                </details>
            })}
        </li>
    }
}
