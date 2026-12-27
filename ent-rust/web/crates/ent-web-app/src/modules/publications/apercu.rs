//! Aperçu des destinataires : l'auteur publie, soumet ou programme ce qu'il a vu ; le second regard valide ou
//! renvoie ce qu'il a lu. Aucune action sans aperçu : l'empreinte vue est celle que le serveur recalcule.

use ent_types::publications::{ApercuPublicationDto, PublicationDto};
use ent_web_ui::{Bouton, ChampTexte, Confirmation, Variante};
use leptos::prelude::*;

use super::modele::{
    a_publier, commentaire_renvoi, corps_publication, libelle_nature, libelle_public,
    lignes_apercu, message_confirmation, obstacle, peut_confirmer, programmation,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;
use chrono::Utc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModeApercu {
    Auteur,
    Valideur,
}

#[derive(Clone)]
pub struct ApercuOuvert {
    pub publication: PublicationDto,
    pub mode: ModeApercu,
    pub apercu: ApercuPublicationDto,
}

pub type SignalApercu = RwSignal<Option<ApercuOuvert>>;

#[component]
pub fn PanneauApercu(
    ouvert: ApercuOuvert,
    signal: SignalApercu,
    ecriture: Ecriture,
) -> impl IntoView {
    let ApercuOuvert {
        publication: p,
        mode,
        apercu,
    } = ouvert;
    let valideur = mode == ModeApercu::Valideur;
    let id = p.id;
    let confirmation = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let a = StoredValue::new(apercu.clone());
    let fermer = Callback::new(move |_| signal.set(None));

    let publier = Callback::new(move |_| {
        let body = a.with_value(corps_publication);
        ecriture.lancer(async move {
            session::client().publier_publication(id, &body).await?;
            signal.set(None);
            Ok("Publication envoyée.".to_string())
        });
    });
    let valider = Callback::new(move |_| {
        let body = a.with_value(corps_publication);
        ecriture.lancer(async move {
            session::client().valider_publication(id, &body).await?;
            signal.set(None);
            Ok(
                "Publication validée : son auteur peut maintenant la publier ou la programmer."
                    .to_string(),
            )
        });
    });
    let renvoyer = Callback::new(
        move |_| match commentaire_renvoi(&commentaire.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(c) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().renvoyer_publication(id, &c).await?;
                    signal.set(None);
                    Ok("Renvoyée à son auteur avec votre commentaire.".to_string())
                });
            }
        },
    );
    let soumettre = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().soumettre_publication(id).await?;
            signal.set(None);
            Ok("Soumise : une autre personne doit la valider avant publication.".to_string())
        });
    });
    let programmer = Callback::new(move |_| {
        let r = a.with_value(|ap| {
            programmation(
                &jour.get_untracked(),
                &heure.get_untracked(),
                ap,
                Utc::now(),
            )
        });
        match r {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                let quand = date_heure_paris(b.quand);
                ecriture.lancer(async move {
                    session::client().programmer_publication(id, &b).await?;
                    signal.set(None);
                    Ok(format!(
                        "Envoi programmé : {quand}. Annulable jusqu'à l'heure dite."
                    ))
                });
            }
        }
    });

    let message = message_confirmation(&apercu);
    let message_valider = format!(
        "Vous validez ce texte pour {} personne(s). Vous ne pouvez pas valider votre propre publication.",
        apercu.nb_destinataires
    );
    let titre_conf = if valideur {
        "Valider cette publication ?"
    } else {
        "Publier maintenant ?"
    };
    let message_conf = if valideur { message_valider } else { message };
    let libelle_conf = if valideur { "Valider" } else { "Publier" };
    let on_conf = if valideur { valider } else { publier };
    let statut = p.statut.clone();
    let publiable = a_publier(&statut);
    let brouillon = statut == "brouillon";
    let id_titre = format!("pub-apercu-{id}");
    let id_titre_h = id_titre.clone();
    view! {
        <section class="ra-section" aria-labelledby=id_titre_h>
            <h2 id=id_titre class="vs-section-titre">
                {if valideur { "Second regard : à lire avant de valider" } else { "Aperçu des destinataires" }}
            </h2>
            <article>
                <h3>{p.titre.clone()}</h3>
                <p class="texte-attenue">
                    {format!("{} · {}", libelle_nature(&p.nature), libelle_public(&p.public_vise))}
                </p>
                {p.chapeau.clone().map(|c| view! { <p><strong>{c}</strong></p> })}
                <p class="texte-multiligne">{p.corps.clone()}</p>
            </article>
            <ul>
                {lignes_apercu(&apercu).into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}
            </ul>
            <super::an6::Budget id=id/>
            {valideur.then(|| view! { <super::an6::ModifierEtRenvoyer p=p.clone() signal=signal ecriture=ecriture/> })}
            {obstacle(&apercu).map(|m| view! { <p class="texte-attenue" role="status">{m}</p> })}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            {(!valideur && !publiable && p.statut == "programmee").then(|| view! {
                <p class="texte-attenue">"Confirmez ce nouvel aperçu en reprogrammant l'envoi."</p>
            })}
            {valideur.then(|| view! {
                <ChampTexte
                    id="pub-renvoi"
                    libelle="Commentaire pour l'auteur (obligatoire pour renvoyer)"
                    valeur=commentaire
                />
            })}
            {(!valideur).then(|| view! {
                <fieldset>
                    <legend>"Programmer l'envoi (heure de Paris)"</legend>
                    <ChampTexte id="pub-prog-jour" libelle="Jour" valeur=jour genre="date"/>
                    <ChampTexte id="pub-prog-heure" libelle="Heure" valeur=heure genre="time"/>
                    <Bouton
                        variante=Variante::Secondaire
                        desactive=Signal::derive(move || !a.with_value(peut_confirmer))
                        en_cours=ecriture.en_cours
                        on_click=programmer
                    >
                        "Programmer l'envoi"
                    </Bouton>
                </fieldset>
            })}
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire on_click=fermer>"Fermer l'aperçu"</Bouton>
                {valideur.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=renvoyer>
                        "Renvoyer à l'auteur"
                    </Bouton>
                })}
                {(!valideur && brouillon).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=soumettre>
                        "Soumettre à validation"
                    </Bouton>
                })}
                {(valideur || publiable).then(|| view! {
                    <Bouton
                        variante=Variante::Primaire
                        desactive=Signal::derive(move || !a.with_value(peut_confirmer))
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| confirmation.set(true))
                    >
                        {if valideur { "Valider…" } else { "Publier…" }}
                    </Bouton>
                })}
            </div>
            <Confirmation
                ouvert=confirmation
                id="pub-confirmation"
                titre=titre_conf
                message=message_conf
                libelle_confirmer=libelle_conf
                on_confirmer=on_conf
            />
        </section>
    }
}
