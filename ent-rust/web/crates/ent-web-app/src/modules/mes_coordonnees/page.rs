//! Page « Mes coordonnées » : liste, ajout, remplacement, usages, retrait, historique.

use ent_types::dossier::{CoordonneeDto, CoordonneeRetraitBody, PreferencesDto};
use ent_types::traduction::LANGUES_TRADUCTION;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    en_vigueur, libelle_type, libelle_usage, libelle_verification, ligne_historique,
    preparer_ajout, preparer_remplacement, preparer_usages, resume, ton_verification, TYPES,
    USAGES,
};
use crate::composants_metier::contact_personne::modele::verifiable;
use crate::composants_metier::contact_personne::{
    ConsentementsPersonne, PreferencesContact, VerifierCoordonnee,
};
use crate::noyau::adresse::SuggestionAdresse;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageMesCoordonnees() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mes_coordonnees().await });
    let historique =
        LocalResource::new(|| async { session::client().mon_historique_coordonnees().await });
    let recharger = Callback::new(move |_| {
        liste.refetch();
        historique.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    let cible = RwSignal::new(None::<CoordonneeDto>);
    let d_valeur = RwSignal::new(false);
    let d_usages = RwSignal::new(false);
    let d_retrait = RwSignal::new(false);
    // Une écriture réussie ferme les boîtes ouvertes.
    Effect::new(move |_| {
        ecriture.annonce.track();
        d_valeur.set(false);
        d_usages.set(false);
        d_retrait.set(false);
    });
    let ouvrir_valeur = Callback::new(move |c: CoordonneeDto| {
        cible.set(Some(c));
        d_valeur.set(true);
    });
    let ouvrir_usages = Callback::new(move |c: CoordonneeDto| {
        cible.set(Some(c));
        d_usages.set(true);
    });
    let ouvrir_retrait = Callback::new(move |c: CoordonneeDto| {
        cible.set(Some(c));
        d_retrait.set(true);
    });
    view! {
        <Title text="Mes coordonnées"/>
        <EnTetePage
            titre="Mes coordonnées".to_string()
            sous_titre="Les coordonnées par lesquelles l'établissement vous joint. Vous les gardez à jour vous-même.".to_string()
        />
        <LienMesParents/>
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos coordonnées…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }
                    .into_any()
            }
            Some(Ok(d)) => {
                let v = en_vigueur(&d.coordonnees);
                view! {
                    {d.adresses_masquees.then(|| view! { <p class="mi-info">"Les adresses postales ne sont pas affichées pour ce compte."</p> })}
                    <p class="qualite-compteur">{resume(v.len())}</p>
                    {if v.is_empty() {
                        view! { <EtatVide titre="Aucune coordonnée enregistrée"/> }.into_any()
                    } else {
                        view! {
                            <ul class="qualite-liste">
                                {v
                                    .into_iter()
                                    .map(|c| view! { <li><Ligne c=c valeur=ouvrir_valeur usages=ouvrir_usages retrait=ouvrir_retrait recharger=recharger/></li> })
                                    .collect_view()}
                            </ul>
                        }
                            .into_any()
                    }}
                }
                    .into_any()
            }
        }}
        <LangueDesMessages/>
        <section aria-labelledby="mc-ajout">
            <h2 id="mc-ajout">"Ajouter une coordonnée"</h2>
            <FormulaireAjout ecriture=ecriture/>
        </section>
        <section aria-labelledby="mc-histo">
            <h2 id="mc-histo">"Historique"</h2>
            {move || match historique.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(_)) => view! { <p>"L'historique n'est pas disponible pour le moment."</p> }.into_any(),
                Some(Ok(h)) if h.is_empty() => view! { <p>"Aucune modification enregistrée."</p> }.into_any(),
                Some(Ok(h)) => {
                    view! {
                        <ul>
                            {h
                                .iter()
                                .map(|x| view! { <li>{format!("{} — {}", date_heure_paris(x.quand), ligne_historique(x))}</li> })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
        </section>
        <PreferencesContact personne=None/>
        <ConsentementsPersonne personne=None/>
        <Dialogue ouvert=d_valeur titre="Remplacer la valeur" id="mc-d-valeur">
            {move || cible.get().map(|c| view! { <FormulaireValeur c=c ouvert=d_valeur ecriture=ecriture/> })}
        </Dialogue>
        <Dialogue ouvert=d_usages titre="Usages de la coordonnée" id="mc-d-usages">
            {move || cible.get().map(|c| view! { <FormulaireUsages c=c ouvert=d_usages ecriture=ecriture/> })}
        </Dialogue>
        <Dialogue ouvert=d_retrait titre="Retirer la coordonnée" id="mc-d-retrait">
            {move || cible.get().map(|c| view! { <ConfirmationRetrait c=c ouvert=d_retrait ecriture=ecriture/> })}
        </Dialogue>
    }
}

#[component]
fn Ligne(
    c: CoordonneeDto,
    valeur: Callback<CoordonneeDto>,
    usages: Callback<CoordonneeDto>,
    retrait: Callback<CoordonneeDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let nom = format!(
        "{} {}",
        libelle_type(&c.type_),
        c.libelle.clone().unwrap_or_default()
    )
    .trim()
    .to_string();
    let (c1, c2, c3) = (c.clone(), c.clone(), c.clone());
    let a_verifier = (c.verifiee_le.is_none() && verifiable(&c.type_)).then(|| (c.id, nom.clone()));
    view! {
        <article class="qualite-carte">
            <header class="qualite-carte__entete">
                <h3 class="qualite-carte__titre">{nom.clone()}</h3>
                <Badge libelle=libelle_verification(&c).to_string() ton=ton_verification(&c)/>
            </header>
            <p class="mc-valeur">{c.valeur.clone()}</p>
            <p>
                {c.principal.then_some("Coordonnée principale. ")}
                {if c.usages.is_empty() {
                    "Aucun usage choisi.".to_string()
                } else {
                    c.usages.iter().map(|u| libelle_usage(u)).collect::<Vec<_>>().join(", ")
                }}
            </p>
            <div class="qualite-actions">
                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Remplacer la valeur : {nom}") on_click=Callback::new(move |_| valeur.run(c1.clone()))>
                    "Remplacer la valeur"
                </Bouton>
                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Choisir les usages : {nom}") on_click=Callback::new(move |_| usages.run(c2.clone()))>
                    "Usages"
                </Bouton>
                <Bouton variante=Variante::Danger libelle_accessible=format!("Retirer : {nom}") on_click=Callback::new(move |_| retrait.run(c3.clone()))>
                    "Retirer"
                </Bouton>
            </div>
            {a_verifier.map(|(id, libelle)| view! {
                <VerifierCoordonnee personne=None coordonnee=id libelle=libelle apres=recharger/>
            })}
        </article>
    }
}

#[component]
fn FormulaireAjout(ecriture: Ecriture) -> impl IntoView {
    let type_ = RwSignal::new("email".to_string());
    let valeur = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let cases: Vec<(String, String, RwSignal<bool>)> = USAGES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string(), RwSignal::new(false)))
        .collect();
    let cases = StoredValue::new(cases);
    let erreur = RwSignal::new(None::<String>);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let options: Vec<(String, String)> = TYPES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let envoyer = move || {
        let usages: Vec<String> = cases.with_value(|l| {
            l.iter()
                .filter(|(_, _, s)| s.get_untracked())
                .map(|(c, _, _)| c.clone())
                .collect()
        });
        match preparer_ajout(
            &type_.get_untracked(),
            &valeur.get_untracked(),
            &libelle.get_untracked(),
            &usages,
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().ajouter_ma_coordonnee(&b).await?;
                    valeur.set(String::new());
                    libelle.set(String::new());
                    Ok("Coordonnée ajoutée.".to_string())
                });
            }
        }
    };
    view! {
        <form class="qualite-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <Selection id="mc-type" libelle="Type" valeur=type_ options=options desactive=occupe/>
            <ChampTexte id="mc-valeur" libelle="Valeur" valeur=valeur requis=true desactive=occupe/>
            {move || (type_.get() == "adresse").then(|| view! { <SuggestionAdresse voie=valeur/> })}
            <ChampTexte id="mc-libelle" libelle="Libellé (facultatif)" valeur=libelle aide="Par exemple : « Travail », « Mamie »." desactive=occupe/>
            <fieldset class="qualite-choix">
                <legend>"À quoi sert-elle ?"</legend>
                {cases
                    .get_value()
                    .into_iter()
                    .map(|(c, l, s)| view! { <Case id=format!("mc-usage-{c}") libelle=l coche=s desactive=occupe/> })
                    .collect_view()}
            </fieldset>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="qualite-actions">
                <Bouton soumettre=true en_cours=occupe>"Ajouter"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn FormulaireValeur(c: CoordonneeDto, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let valeur = RwSignal::new(String::new());
    let correction = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let id = c.id;
    let envoyer =
        move || match preparer_remplacement(&valeur.get_untracked(), correction.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .remplacer_ma_coordonnee(id, &b)
                        .await
                        .map(|_| "Coordonnée remplacée.".to_string())
                });
            }
        };
    view! {
        <form class="qualite-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <p>{format!("{} actuelle : {}", libelle_type(&c.type_), c.valeur)}</p>
            <ChampTexte id="mc-nouvelle" libelle="Nouvelle valeur" valeur=valeur requis=true desactive=occupe/>
            {(c.type_ == "adresse").then(|| view! { <SuggestionAdresse voie=valeur/> })}
            <Case id="mc-correction" libelle="C'est une faute de frappe (et non un changement)" coche=correction desactive=occupe/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton soumettre=true en_cours=occupe>"Remplacer"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn FormulaireUsages(c: CoordonneeDto, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let cases: Vec<(String, String, RwSignal<bool>)> = USAGES
        .iter()
        .map(|(u, l)| {
            (
                (*u).to_string(),
                (*l).to_string(),
                RwSignal::new(c.usages.iter().any(|x| x == u)),
            )
        })
        .collect();
    let cases = StoredValue::new(cases);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let (id, principal) = (c.id, c.principal);
    let envoyer = move || {
        let usages: Vec<String> = cases.with_value(|l| {
            l.iter()
                .filter(|(_, _, s)| s.get_untracked())
                .map(|(u, _, _)| u.clone())
                .collect()
        });
        let b = preparer_usages(&usages, principal);
        ecriture.lancer(async move {
            session::client()
                .usages_ma_coordonnee(id, &b)
                .await
                .map(|_| "Usages enregistrés.".to_string())
        });
    };
    view! {
        <form class="qualite-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <fieldset class="qualite-choix">
                <legend>"À quoi sert cette coordonnée ?"</legend>
                {cases
                    .get_value()
                    .into_iter()
                    .map(|(u, l, s)| view! { <Case id=format!("mc-u-{u}") libelle=l coche=s desactive=occupe/> })
                    .collect_view()}
            </fieldset>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn ConfirmationRetrait(
    c: CoordonneeDto,
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let id = c.id;
    view! {
        <p>{format!("Retirer cette coordonnée : {} ? L'établissement ne s'en servira plus ; elle reste à l'historique.", c.valeur)}</p>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <div class="ui-dialogue__actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            <Bouton
                variante=Variante::Danger
                en_cours=occupe
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client()
                            .retirer_ma_coordonnee(id, &CoordonneeRetraitBody::default())
                            .await
                            .map(|()| "Coordonnée retirée.".to_string())
                    });
                })
            >
                "Retirer"
            </Bouton>
        </div>
    }
}

/// Langue dans laquelle la personne veut lire les messages de l'établissement (I-015). Les noms sont écrits dans leur
/// langue. Sans fiche personne, la section n'apparaît pas.
#[component]
fn LangueDesMessages() -> impl IntoView {
    let prefs = LocalResource::new(|| async { session::client().mes_preferences_contact().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| prefs.refetch()));
    view! {
        {move || prefs.get().and_then(Result::ok).map(|p| view! { <ChoixLangue p=p ecriture=ecriture/> })}
    }
}

#[component]
fn ChoixLangue(p: PreferencesDto, ecriture: Ecriture) -> impl IntoView {
    let actuelle = p.langue.clone().unwrap_or_else(|| "fr".to_string());
    let mut options: Vec<(String, String)> = LANGUES_TRADUCTION
        .iter()
        .map(|(c, n)| ((*c).to_string(), (*n).to_string()))
        .collect();
    if !options.iter().any(|(c, _)| *c == actuelle) {
        options.push((actuelle.clone(), actuelle.clone()));
    }
    let choix = RwSignal::new(actuelle);
    let base = StoredValue::new(p);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let enregistrer = move |_| {
        let mut nouvelles = base.get_value();
        nouvelles.langue = Some(choix.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .definir_mes_preferences_contact(&nouvelles)
                .await
                .map(|_| "Langue enregistrée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="mc-langue">
            <h2 id="mc-langue">"Langue des messages"</h2>
            <Selection id="mc-langue-choix" libelle="Langue des messages" valeur=choix options=options desactive=occupe
                aide="Les messages de l'établissement peuvent vous être traduits. Le message d'origine reste visible et fait foi."/>
            <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(enregistrer)>"Enregistrer la langue"</Bouton>
        </section>
    }
}

/// Visible du seul élève majeur : le serveur refuse les autres.
#[component]
fn LienMesParents() -> impl IntoView {
    let parents = LocalResource::new(|| async { session::client().mes_parents().await });
    view! {
        {move || matches!(parents.get(), Some(Ok(_))).then(|| view! {
            <p><a href="/web/moi/parents">"Choisir ce que mes parents voient"</a></p>
        })}
    }
}
