//! `/web/direction/activation` (MS6) : qui a activé son compte, adresses à corriger, et le guichet pour les personnes présentes.

use ent_types::activation_lettre::ImprimerLettres;
use ent_types::mise_en_service::*;
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection, Squelette,
    Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::date_heure_phrase;
use crate::noyau::{navigation, session};

#[component]
pub fn PageActivation() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().activation_suivi().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="Comptes à activer"/>
        <EnTetePage
            surtitre="Mise en service".to_string()
            titre="Comptes à activer".to_string()
            sous_titre="Où en sont les personnels, les familles et les élèves, et comment aider ceux qui n'y arrivent pas.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=6 libelle="Comptage en cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(s)) => view! { <Suivi s=s/> }.into_any(),
        }}
        <Guichet recharger=recharger/>
        <super::lettres::Lettres recharger=recharger/>
        <p class="mac-liens">
            <LienBouton href=navigation::ACTIVATION_CLASSE variante=Variante::Secondaire>"Activer les comptes en classe"</LienBouton>
            <a href="/web/activer" target="_blank" rel="noopener">"Voir la page où l'on saisit la lettre (nouvel onglet)"</a>
        </p>
    }
}

#[component]
fn Tableau(#[prop(into)] titre: String, lignes: Vec<LigneActivation>) -> impl IntoView {
    view! {
        <div class="ui-tableau-defile">
            <table class="ui-tableau">
                <caption class="ui-sr">{titre}</caption>
                <thead><tr>
                    <th scope="col">"Groupe"</th><th scope="col">"Comptes"</th><th scope="col">"Activés"</th>
                    <th scope="col">"Invités, pas encore venus"</th><th scope="col">"Avec passkey"</th><th scope="col">"Adresses à corriger"</th>
                </tr></thead>
                <tbody>
                    {lignes.into_iter().map(|l| {
                        let part = modele::part(l.actives, l.comptes);
                        view! {
                            <tr>
                                <th scope="row">{l.libelle}</th><td>{l.comptes}</td><td>{format!("{}\u{a0}({part}\u{a0}%)", l.actives)}</td>
                                <td>{l.invites}</td><td>{l.avec_passkey}</td><td>{l.en_erreur}</td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn Suivi(s: SuiviActivation) -> impl IntoView {
    let relances = if s.relances_auto {
        format!(
            "ScolIA relance seule les personnes invitées, {} puis {} jours après. Jamais plus de deux fois.",
            s.relance_premiere_jours, s.relance_seconde_jours
        )
    } else {
        "Les relances automatiques sont coupées (réglage de la mise en service).".to_string()
    };
    let fermees = modele::phrase_fermees(s.fermes, s.invitations_jours);
    let sans_classe = s.classes.is_empty();
    let erreurs = s.adresses_en_erreur;
    view! {
        <section class="mac-section" aria-labelledby="act-pop">
            <h2 id="act-pop">"Vue d'ensemble"</h2>
            <Tableau titre="Comptes par population" lignes=s.populations/>
            <p class="texte-attenue">{relances}</p>
            <p class="texte-attenue">{fermees}</p>
            <details class="mac-details">
                <summary>"Relire le message envoyé aux familles"</summary>
                {modele::message_en_clair(MESSAGE_FAMILLES).into_iter().map(|l| view! { <p>{l}</p> }).collect_view()}
            </details>
        </section>
        <section class="mac-section" aria-labelledby="act-classes">
            <h2 id="act-classes">"Élèves et familles par classe"</h2>
            {if sans_classe {
                view! { <EtatVide titre="Aucun compte de famille ou d'élève"/> }.into_any()
            } else {
                view! { <Tableau titre="Comptes par classe" lignes=s.classes/> }.into_any()
            }}
        </section>
        {(!erreurs.is_empty()).then(|| view! {
            <section class="mac-section" aria-labelledby="act-erreurs">
                <h2 id="act-erreurs">"Adresses à corriger"</h2>
                <p class="texte-attenue">"Le dernier message n'est pas parti. Corrigez l'adresse dans la fiche de la personne, puis renvoyez l'invitation."</p>
                <ul class="ui-liste">
                    {erreurs.into_iter().map(|e| view! {
                        <li class="ui-ligne"><span>{e.nom}</span><span class="texte-attenue">{format!("{}, le {}", e.courriel, date_heure_phrase(e.le))}</span></li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Guichet(recharger: Callback<()>) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let trouves = RwSignal::new(None::<Vec<CompteGuichet>>);
    let choisi = RwSignal::new(None::<CompteGuichet>);
    let lien = RwSignal::new(None::<LienGuichet>);
    let piece = RwSignal::new("carte_identite".to_string());
    let recherche = Ecriture::nouveau(Callback::new(|_| ()));
    let ecriture = Ecriture::nouveau(recharger);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        choisi.set(None);
        lien.set(None);
        let q = texte.get_untracked();
        recherche.lancer(async move {
            let l = session::client().guichet_chercher(&q).await?;
            let n = l.len();
            trouves.set(Some(l));
            Ok(match n {
                0 => "Aucun compte à activer à ce nom.".to_string(),
                1 => "Un compte trouvé.".to_string(),
                n => format!("{n} comptes trouvés."),
            })
        });
    };
    let pieces: Vec<(String, String)> = PIECES_GUICHET
        .iter()
        .map(|(c, l)| ((*c).into(), (*l).into()))
        .collect();
    let pieces = StoredValue::new(pieces);
    view! {
        <section class="mac-section" aria-labelledby="act-guichet">
            <h2 id="act-guichet">"Au guichet"</h2>
            <p class="texte-attenue">
                "La personne est devant vous : vérifiez son identité, puis elle ouvre le lien sur son propre téléphone. Elle seule choisit son mot de passe ou sa passkey."
            </p>
            <form class="mac-formulaire mac-formulaire--ligne" on:submit=chercher novalidate>
                <ChampTexte id="act-q" libelle="Nom ou adresse" valeur=texte autocomplete="off"/>
                <Bouton soumettre=true en_cours=Signal::derive(move || recherche.en_cours.get())>"Chercher"</Bouton>
            </form>
            <RetourEcriture ecriture=recherche/>
            {move || trouves.get().filter(|_| choisi.with(Option::is_none)).map(|l| view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|c| {
                        let libelle = format!("Choisir {}", c.nom);
                        let profil = match c.profil.as_str() { "parent" => "Famille", "eleve" => "Élève", _ => "Personnel" };
                        let c2 = c.clone();
                        view! {
                            <li class="ui-ligne">
                                <span>{c.nom}</span><span class="texte-attenue">{format!("{profil}, {}", c.courriel)}</span>
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=libelle
                                    on_click=Callback::new(move |_| choisi.set(Some(c2.clone())))>"Choisir"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {move || choisi.get().filter(|_| lien.with(Option::is_none)).map(|c| {
                let id = c.id;
                view! {
                    <div class="mac-formulaire">
                        <p>{format!("Compte de {} ({}).", c.nom, c.courriel)}</p>
                        <Selection id="act-piece" libelle="Comment avez-vous vérifié son identité ?" valeur=piece options=pieces.get_value()
                            aide="Le numéro de la pièce n'est pas demandé."/>
                        <RetourEcriture ecriture=ecriture/>
                        <p class="mac-liens">
                            <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(move |_| {
                                let b = ActiverGuichet { piece: piece.get_untracked() };
                                ecriture.lancer(async move {
                                    let l = session::client().guichet_activer(id, &b).await?;
                                    lien.set(Some(l));
                                    Ok("Lien prêt.".to_string())
                                });
                            })>"Montrer le lien"</Bouton>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                let b = ImprimerLettres { compte_id: Some(id), ..Default::default() };
                                ecriture.lancer(super::lettres::telecharger(b));
                            })>"Imprimer sa lettre"</Bouton>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisi.set(None))>"Annuler"</Bouton>
                        </p>
                    </div>
                }
            })}
            {move || lien.get().map(|l| {
                let (n, trace) = modele::trace_code(&l.code);
                let montrer = !l.code.is_empty();
                let vue = format!("0 0 {n} {n}");
                view! {
                    <Alerte niveau=Niveau::Succes titre="À ouvrir sur le téléphone de la personne">
                        {montrer.then(|| view! {
                            <svg class="mes-code" viewBox=vue role="img" aria-label="Code à photographier avec le téléphone">
                                <rect width=n height=n class="mes-code__fond"/>
                                <path d=trace class="mes-code__traits"/>
                            </svg>
                        })}
                        <p>{format!("Valable jusqu'au {}, une seule fois.", date_heure_phrase(l.expire_le))}</p>
                        <details><summary>"Le téléphone ne lit pas le code"</summary><p class="mes-lien">{l.lien}</p></details>
                        <p><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            lien.set(None);
                            choisi.set(None);
                            trouves.set(None);
                            texte.set(String::new());
                        })>"Terminé, effacer"</Bouton></p>
                    </Alerte>
                }
            })}
        </section>
    }
}
