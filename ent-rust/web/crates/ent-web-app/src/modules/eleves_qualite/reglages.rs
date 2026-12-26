//! Réglages des champs de la fiche élève (`/web/fiches/reglages`, ELV-26) : profil de départ, puis,
//! champ par champ, visibilité, obligations, saisie par la famille, source qui fait foi, modification
//! locale, verrou et application automatique. Droit `eleves.parametrer`, jugé par le serveur.

use ent_types::propositions::{ChampParametreDto, ParametrageEleveDto};
use ent_web_ui::{
    Alerte, Bouton, Case, Confirmation, EnTetePage, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele_reglages::{
    changements, libelle_profil, regles_a_changer, SaisieReglage, MODIFICATIONS, MOMENTS,
    SAISIES_FAMILLE, SOURCES_AUTO, SOURCES_FOI,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

fn liste(o: &[(&str, &str)]) -> Vec<(String, String)> {
    o.iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
pub fn PageReglagesFiches() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().parametrage_eleve().await });
    view! {
        <Title text="Réglages des fiches élèves"/>
        <EnTetePage
            surtitre="Qualité des fiches".to_string()
            titre="Réglages des fiches".to_string()
            sous_titre="Ce que chaque champ demande, et qui peut le modifier.".to_string()
        />
        <nav class="qualite-liens" aria-label="Qualité des fiches">
            <a href=navigation::FICHES_PROPOSITIONS>"Propositions de modification"</a>
            <a href=navigation::ELEVES>"Liste des élèves"</a>
        </nav>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(p)) => view! {
                <Contenu p=p recharger=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
        }}
    }
}

#[component]
fn Contenu(p: ParametrageEleveDto, recharger: Callback<()>) -> impl IntoView {
    let proposes: Vec<(String, String)> = p
        .profils_proposes
        .iter()
        .map(|x| (x.code.clone(), x.libelle.clone()))
        .collect();
    let etat = libelle_profil(p.profil.as_deref(), &proposes);
    let choix = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(proposes);
    let appliquer = Callback::new(move |_| {
        let code = choix.get_untracked();
        ecriture.lancer(async move {
            session::client().appliquer_profil_eleve(&code).await?;
            Ok("Profil appliqué.".to_string())
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="rf-profil">
            <h2 id="rf-profil">"Profil de départ"</h2>
            <p>{etat}</p>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="rf-profil-choix" libelle="Appliquer un profil" valeur=choix options=options/>
            <Bouton variante=Variante::Secondaire
                desactive=Signal::derive(move || choix.with(String::is_empty))
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ouvert.set(true))>
                "Appliquer le profil"
            </Bouton>
            <Confirmation
                ouvert=ouvert
                id="rf-profil-confirmer"
                titre="Appliquer ce profil ?"
                message="Le profil remplace les réglages actuels de tous les champs, y compris ceux que vous avez changés à la main."
                libelle_confirmer="Appliquer"
                danger=true
                on_confirmer=appliquer
            />
        </section>
        <section class="classe-section" aria-labelledby="rf-champs">
            <h2 id="rf-champs">"Champs"</h2>
            {p.champs.into_iter().map(|c| view! { <Champ champ=c/> }).collect_view()}
        </section>
    }
}

#[component]
fn Champ(champ: ChampParametreDto) -> impl IntoView {
    let code = champ.code.clone();
    let libelle = champ.libelle.clone();
    let visible = RwSignal::new(champ.visible);
    let verrouille = RwSignal::new(champ.verrouille);
    let saisie_famille = RwSignal::new(champ.saisie_famille.clone());
    let source = RwSignal::new(champ.source_qui_fait_foi.clone());
    let modification = RwSignal::new(champ.modification_locale.clone());
    let moments: Vec<(&'static str, &'static str, RwSignal<bool>)> = MOMENTS
        .iter()
        .map(|(c, l)| {
            (
                *c,
                *l,
                RwSignal::new(champ.obligatoire_a.iter().any(|x| x == c)),
            )
        })
        .collect();
    let autos: Vec<(&'static str, &'static str, RwSignal<bool>)> = SOURCES_AUTO
        .iter()
        .map(|(c, l)| {
            (
                *c,
                *l,
                RwSignal::new(champ.regles_auto.iter().any(|x| x == c)),
            )
        })
        .collect();
    let moments = StoredValue::new(moments);
    let autos = StoredValue::new(autos);
    let avant = StoredValue::new(champ);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let code_envoi = StoredValue::new(code.clone());
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let cochees = |l: &[(&'static str, &'static str, RwSignal<bool>)]| -> Vec<String> {
            l.iter()
                .filter(|(_, _, s)| s.get_untracked())
                .map(|(c, _, _)| (*c).to_string())
                .collect()
        };
        let saisie = SaisieReglage {
            visible: visible.get_untracked(),
            obligatoire_a: moments.with_value(|l| cochees(l)),
            saisie_famille: saisie_famille.get_untracked(),
            source: source.get_untracked(),
            modification: modification.get_untracked(),
            verrouille: verrouille.get_untracked(),
        };
        let corps = avant.with_value(|a| changements(a, &saisie));
        let voulues = autos.with_value(|l| cochees(l));
        let regles = avant.with_value(|a| regles_a_changer(&a.regles_auto, &voulues));
        if corps.is_none() && regles.is_empty() {
            return erreur.set(Some("Rien n'a changé.".into()));
        }
        ecriture.lancer(async move {
            let client = session::client();
            let code = code_envoi.get_value();
            // Le réglage d'abord : une règle automatique dépend de la source qui fait foi.
            if let Some(b) = corps {
                let nouveau = client.parametrer_champ_eleve(&code, &b).await?;
                avant.set_value(nouveau);
            }
            for (source, actif) in regles {
                client
                    .definir_regle_auto_eleve(&code, &source, actif)
                    .await?;
                avant.update_value(|a| {
                    a.regles_auto.retain(|x| *x != source);
                    if actif {
                        a.regles_auto.push(source.clone());
                    }
                });
            }
            Ok("Réglage enregistré.".to_string())
        });
    };
    let id = move |suffixe: &str| format!("rf-{code}-{suffixe}");
    view! {
        <details class="qualite-reglage">
            <summary>{libelle}</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=enregistrer novalidate>
                <Case id=id("visible") libelle="Champ affiché" coche=visible/>
                <Case id=id("verrou") libelle="Verrouillé (aucune modification)" coche=verrouille/>
                <Selection id=id("famille") libelle="Saisie par la famille" valeur=saisie_famille options=liste(&SAISIES_FAMILLE)/>
                <Selection id=id("source") libelle="Source qui fait foi" valeur=source options=liste(&SOURCES_FOI)/>
                <Selection id=id("local") libelle="Modification par l'établissement" valeur=modification options=liste(&MODIFICATIONS)/>
                <fieldset>
                    <legend>"Obligatoire"</legend>
                    {moments.get_value().into_iter().map(|(c, l, s)| view! {
                        <Case id=id(c) libelle=l coche=s/>
                    }).collect_view()}
                </fieldset>
                <fieldset>
                    <legend>"Appliquer automatiquement ce qui vient de"</legend>
                    {autos.get_value().into_iter().map(|(c, l, s)| view! {
                        <Case id=id(&format!("auto-{c}")) libelle=l coche=s/>
                    }).collect_view()}
                </fieldset>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer"</Bouton>
            </form>
        </details>
    }
}
