//! Réglages des stages de l'établissement (STG-100 à STG-109) : dispositifs activés et paramètres (assurance,
//! délibération du conseil d'administration, quotas, relances, signature, accord des
//! titulaires, stage chez un proche). Lecture avec `stages.lire` ; écriture avec `stages.parametrer` (direction).
//! L'assurance est obligatoire avant la première convention : l'écran le dit, le serveur l'impose.

use ent_types::stages::{
    DispositifStageDto, ParametresStageDto, ACCORDS_TITULAIRES, STAGES_FAMILLE,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;

use super::modele::{corps_parametres, options, SaisieParametres};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SectionReglages() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let dispositifs = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_dispositifs().await }
    });
    let parametres = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_parametres().await }
    });
    view! {
        <h2 class="stg-titre-section">"Dispositifs"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match dispositifs.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des dispositifs…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dispositifs.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|d| view! { <LigneDispositif d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <ApercuPurge/>
        <h2 class="stg-titre-section">"Paramètres de l'établissement"</h2>
        {move || match parametres.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des paramètres…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parametres.refetch())/>
            }.into_any(),
            Some(Ok(p)) => view! { <FormulaireParametres p=p ecriture=ecriture/> }.into_any(),
        }}
        <super::reglementaire::SectionDerogations/>
        <super::reglementaire::SectionGratification/>
        <super::abri::ReglagesAbri/>
    }
}

/// STG-305 : ce que la purge de nuit retirera. Rien n'est affiché à qui n'a pas le droit de régler les stages.
#[component]
fn ApercuPurge() -> impl IntoView {
    let apercu = LocalResource::new(|| async { session::client().stages_apercu_purge().await });
    view! {
        {move || apercu.get().and_then(|r| r.ok()).map(|p| view! {
            <h2 class="stg-titre-section">"Conservation des données"</h2>
            <p>{format!(
                "La purge de nuit retirera : {} lien(s) de tuteur périmé(s), les coordonnées de {} contact(s) sans stage \
                 depuis la durée réglée ci-dessous, et {} offre(s) échue(s) depuis plus d'un an.",
                p.liens_tuteur, p.contacts, p.offres
            )}</p>
        })}
    }
}

#[component]
fn LigneDispositif(d: DispositifStageDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let code = d.code.clone();
    let actif = d.actif;
    let basculer = move |_| {
        let code = code.clone();
        ecriture.lancer(async move {
            session::client()
                .stages_activer_dispositif(&code, !actif)
                .await
                .map(|()| {
                    if actif {
                        "Dispositif désactivé.".to_string()
                    } else {
                        "Dispositif activé.".to_string()
                    }
                })
        });
    };
    let libelle_bouton = format!(
        "{} : {}",
        if actif { "Désactiver" } else { "Activer" },
        d.libelle
    );
    let (etat, ton) = if actif {
        ("Actif", TonEtat::Ok)
    } else {
        ("Inactif", TonEtat::Neutre)
    };
    view! {
        <li class="stg-carte">
            <p><strong>{d.libelle.clone()}</strong>" "<Badge libelle=etat ton=ton/></p>
            <p class="texte-attenue">
                {if d.observation_seule { "Observation seule. " } else { "" }}
                {if d.regime_at { "Régime accidents du travail. " } else { "" }}
                {if d.allocation { "Ouvre une allocation." } else { "" }}
            </p>
            {move || moteur.get().a("stages.parametrer").then(|| view! {
                <div class="stg-actions">
                    <Bouton variante=Variante::Secondaire libelle_accessible=libelle_bouton.clone() on_click=Callback::new(basculer.clone())>
                        {if actif { "Désactiver" } else { "Activer" }}
                    </Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn FormulaireParametres(p: ParametresStageDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = p.version;
    let s = SaisieParametres::depuis(&p);
    let assureur = RwSignal::new(s.assureur);
    let contrat = RwSignal::new(s.contrat);
    let del_ref = RwSignal::new(s.deliberation_ref);
    let del_le = RwSignal::new(s.deliberation_le);
    let max_ref = RwSignal::new(s.max_referent);
    let max_org = RwSignal::new(s.max_organisme);
    let relance_auto = RwSignal::new(s.relance_auto);
    let relance_ouv = RwSignal::new(s.relance_ouverture);
    let relance_sans = RwSignal::new(s.relance_sans_lieu);
    let conservation = RwSignal::new(s.conservation);
    let signe = RwSignal::new(s.etablissement_signe_en_dernier);
    let accord = RwSignal::new(s.accord_titulaires);
    let famille = RwSignal::new(s.stage_famille);
    let enregistrer = move |_| {
        let saisie = SaisieParametres {
            assureur: assureur.get(),
            contrat: contrat.get(),
            deliberation_ref: del_ref.get(),
            deliberation_le: del_le.get(),
            max_referent: max_ref.get(),
            max_organisme: max_org.get(),
            relance_auto: relance_auto.get(),
            relance_ouverture: relance_ouv.get(),
            relance_sans_lieu: relance_sans.get(),
            conservation: conservation.get(),
            etablissement_signe_en_dernier: signe.get(),
            accord_titulaires: accord.get(),
            stage_famille: famille.get(),
        };
        match corps_parametres(version, &saisie) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .stages_modifier_parametres(&corps)
                    .await
                    .map(|_| "Paramètres enregistrés.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    let ecrire = move || moteur.get().a("stages.parametrer");
    let assurance_manquante = !p.assurance_renseignee;
    view! {
        {assurance_manquante.then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="L'assurance n'est pas renseignée : aucune convention ne pourra être signée.".to_string()/>
        })}
        {move || (!ecrire()).then(|| view! {
            <p class="texte-attenue">"Les réglages sont modifiés par la direction ; vous les consultez."</p>
        })}
        <fieldset class="stg-groupe" disabled=move || !ecrire()>
            <legend>"Assurance et délibération"</legend>
            <ChampTexte id="stg-r-assureur" libelle="Assureur".to_string() valeur=assureur/>
            <ChampTexte id="stg-r-contrat" libelle="Numéro de contrat".to_string() valeur=contrat/>
            <ChampTexte id="stg-r-del-ref" libelle="Délibération du conseil d'administration (référence)".to_string() valeur=del_ref/>
            <ChampTexte id="stg-r-del-le" libelle="Date de la délibération".to_string() valeur=del_le genre="date"/>
        </fieldset>
        <fieldset class="stg-groupe" disabled=move || !ecrire()>
            <legend>"Quotas et relances"</legend>
            <ChampTexte id="stg-r-max-ref" libelle="Stagiaires par référent (vide : sans limite)".to_string() valeur=max_ref inputmode="numeric".to_string()/>
            <ChampTexte id="stg-r-max-org" libelle="Stagiaires par organisme (vide : sans limite)".to_string() valeur=max_org inputmode="numeric".to_string()/>
            <Case id="stg-r-relance-auto" libelle="Prévenir les familles par courriel : ouverture d'une période, élève sans lieu" coche=relance_auto/>
            <ChampTexte id="stg-r-relance-ouv" libelle="Relance d'ouverture, en jours (15 à 90)".to_string() valeur=relance_ouv inputmode="numeric".to_string()/>
            <ChampTexte id="stg-r-relance-sans" libelle="Relance « sans lieu », en jours (7 à 90)".to_string() valeur=relance_sans inputmode="numeric".to_string()/>
        </fieldset>
        <fieldset class="stg-groupe" disabled=move || !ecrire()>
            <legend>"Règles de signature"</legend>
            <Case id="stg-r-signe" libelle="L'établissement signe en dernier" coche=signe/>
            <Selection id="stg-r-accord" libelle="Accord des titulaires".to_string() valeur=accord options=options(&ACCORDS_TITULAIRES)/>
            <Selection id="stg-r-famille" libelle="Stage chez un proche".to_string() valeur=famille options=options(&STAGES_FAMILLE)/>
        </fieldset>
        {move || ecrire().then(|| view! {
            <div class="stg-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les paramètres"</Bouton>
            </div>
        })}
    }
}
