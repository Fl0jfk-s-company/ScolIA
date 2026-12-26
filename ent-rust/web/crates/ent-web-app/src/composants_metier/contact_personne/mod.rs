//! Préférences de contact, consentements et vérification d'une coordonnée par code, partagés entre
//! « Mes coordonnées » (`personne = None` : soi) et la fiche d'une personne (personnel).
//! Le serveur décide de tout ; l'écran n'affiche jamais le code envoyé.

pub mod modele;

use ent_types::dossier::{ConsentementBody, ConsentementsDto, PreferencesDto};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    code_saisi, en_vigueur, etat_consentement, libelle_consentement, preferences_a_envoyer,
    saisie_depuis, SaisiePreferences,
};

#[component]
pub fn PreferencesContact(personne: Option<Uuid>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pers_preferences(personne).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="pref-titre">
            <h2 id="pref-titre">"Préférences de contact"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des préférences…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(p)) => view! {
                    <FormulairePreferences personne=personne avant=p ecriture=ecriture/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulairePreferences(
    personne: Option<Uuid>,
    avant: PreferencesDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let s = saisie_depuis(&avant);
    let langue = RwSignal::new(s.langue);
    let sans_email = RwSignal::new(s.sans_email);
    let sans_sms = RwSignal::new(s.sans_sms);
    let courrier = RwSignal::new(s.courrier_papier);
    let gros = RwSignal::new(s.gros_caracteres);
    let vocal = RwSignal::new(s.pas_d_appel_vocal);
    let interprete = RwSignal::new(s.interprete);
    let avant = StoredValue::new(avant);
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let saisie = SaisiePreferences {
            langue: langue.get_untracked(),
            sans_email: sans_email.get_untracked(),
            sans_sms: sans_sms.get_untracked(),
            courrier_papier: courrier.get_untracked(),
            gros_caracteres: gros.get_untracked(),
            pas_d_appel_vocal: vocal.get_untracked(),
            interprete: interprete.get_untracked(),
        };
        let corps = match avant.with_value(|a| preferences_a_envoyer(&saisie, a)) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client()
                .pers_definir_preferences(personne, &corps)
                .await?;
            Ok("Préférences enregistrées.".to_string())
        });
    };
    view! {
        <form class="pile" on:submit=envoyer novalidate>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="pref-langue" libelle="Langue préférée" valeur=langue
                aide="Code de langue : fr, en, ar, fa-AF…" autocomplete="off"/>
            <fieldset class="pile">
                <legend>"Canaux"</legend>
                <Case id="pref-sans-email" libelle="Ne pas envoyer d'e-mail" coche=sans_email/>
                <Case id="pref-sans-sms" libelle="Ne pas envoyer de SMS" coche=sans_sms/>
                <Case id="pref-courrier" libelle="Courrier papier souhaité" coche=courrier/>
            </fieldset>
            <fieldset class="pile">
                <legend>"Besoins particuliers"</legend>
                <Case id="pref-gros" libelle="Documents en gros caractères" coche=gros/>
                <Case id="pref-vocal" libelle="Pas d'appel vocal" coche=vocal/>
                <Case id="pref-interprete" libelle="Interprète nécessaire" coche=interprete/>
            </fieldset>
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                "Enregistrer les préférences"
            </Bouton>
        </form>
    }
}

#[component]
pub fn ConsentementsPersonne(personne: Option<Uuid>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pers_consentements(personne).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Personnel seulement : comment la réponse a été recueillie.
    let canal = RwSignal::new("guichet".to_string());
    let reference = RwSignal::new(String::new());
    view! {
        <section class="classe-section" aria-labelledby="cons-titre">
            <h2 id="cons-titre">"Consentements"</h2>
            <RetourEcriture ecriture=ecriture/>
            {personne.map(|_| view! {
                <p class="texte-attenue">"Indiquez comment la personne a répondu avant d'enregistrer sa réponse."</p>
                <Selection id="cons-canal" libelle="Réponse recueillie" valeur=canal options=vec![
                    ("guichet".to_string(), "Au guichet".to_string()),
                    ("papier".to_string(), "Sur un document papier".to_string()),
                ]/>
                <ChampTexte id="cons-reference" libelle="Référence du document (obligatoire sur papier)"
                    valeur=reference autocomplete="off"/>
            })}
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des consentements…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! {
                    <ListeConsentements personne=personne d=d canal=canal reference=reference ecriture=ecriture/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeConsentements(
    personne: Option<Uuid>,
    d: ConsentementsDto,
    canal: RwSignal<String>,
    reference: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = d.consentements;
    view! {
        <ul class="ui-liste">
            {d.catalogue.into_iter().map(|c| {
                let actuel = en_vigueur(&liste, &c.objet).cloned();
                let libelle = libelle_consentement(&c.objet).to_string();
                let etat = etat_consentement(actuel.as_ref());
                let retirable = actuel.is_some();
                let repondre = {
                    let (objet, version) = (c.objet.clone(), c.texte_version.clone());
                    move |accorde: bool| {
                        let body = ConsentementBody {
                            objet: objet.clone(),
                            accorde,
                            texte_version: version.clone(),
                            canal: personne.map(|_| canal.get_untracked()),
                            piece_reference: personne
                                .map(|_| reference.get_untracked().trim().to_string())
                                .filter(|r| !r.is_empty()),
                        };
                        ecriture.lancer(async move {
                            session::client()
                                .pers_enregistrer_consentement(personne, &body)
                                .await?;
                            Ok("Réponse enregistrée.".to_string())
                        });
                    }
                };
                let (oui, non) = (repondre.clone(), repondre);
                let objet = c.objet.clone();
                let retirer = Callback::new(move |_| {
                    let objet = objet.clone();
                    ecriture.lancer(async move {
                        session::client()
                            .pers_retirer_consentement(personne, &objet)
                            .await?;
                        Ok("Réponse retirée.".to_string())
                    });
                });
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{libelle.clone()}</span>
                            <span class="ui-liste__detail">{etat}</span>
                        </div>
                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Accorder : {libelle}")
                            on_click=Callback::new(move |_| oui(true))>"Accorder"</Bouton>
                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Refuser : {libelle}")
                            on_click=Callback::new(move |_| non(false))>"Refuser"</Bouton>
                        {retirable.then(|| view! {
                            <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer la réponse : {libelle}")
                                on_click=retirer>"Retirer"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Envoie un code à un e-mail ou un portable puis le confirme.
#[component]
pub fn VerifierCoordonnee(
    personne: Option<Uuid>,
    coordonnee: Uuid,
    /// « E-mail », « Portable »… : sert au nom accessible du bouton.
    #[prop(into)]
    libelle: String,
    apres: Callback<()>,
) -> impl IntoView {
    let envoye = RwSignal::new(None::<String>);
    let code = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let demander = Callback::new(move |_| {
        erreur.set(None);
        ecriture.lancer(async move {
            let v = session::client()
                .pers_demander_code(personne, coordonnee)
                .await?;
            let canal = if v.canal == "sms" { "SMS" } else { "e-mail" };
            let phrase = format!("Code envoyé par {canal}. Il est valable quelques minutes.");
            envoye.set(Some(phrase.clone()));
            Ok(phrase)
        });
    });
    let confirmer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let c = match code_saisi(&code.get_untracked()) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client()
                .pers_confirmer_code(personne, coordonnee, c)
                .await?;
            envoye.set(None);
            code.set(String::new());
            apres.run(());
            Ok("Coordonnée vérifiée.".to_string())
        });
    };
    view! {
        <div class="pile">
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Vérifier par un code : {libelle}")
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=demander>
                {move || if envoye.get().is_some() { "Renvoyer un code" } else { "Vérifier par un code" }}
            </Bouton>
            <Show when=move || envoye.get().is_some()>
                <form class="pile" on:submit=confirmer novalidate>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <ChampTexte id=format!("code-{coordonnee}") libelle="Code reçu" valeur=code
                        inputmode="numeric" autocomplete="one-time-code"/>
                    <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Confirmer le code"</Bouton>
                </form>
            </Show>
        </div>
    }
}
