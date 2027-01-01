//! Deux gestes d'EPS sur la feuille d'appel (socle 12) : la **dispense ponctuelle** d'une séance, sur mot des
//! parents (AS-221), et les **restrictions** d'une inaptitude partielle, sans diagnostic (AS-222). Le serveur
//! reste juge : la dispense suit l'accès à l'appel, la lecture de santé est réservée au professeur d'EPS de l'élève
//! (et au cercle de soins), tracée à chaque fois, et n'est faite qu'à la demande.

use ent_web_ui::{Bouton, Dialogue, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::modules::sante_inaptitudes::modele::{incapacites_texte, periode};
use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

/// Libellé court que le serveur pose sur une ligne « présent, dispensé de pratique ».
pub const DISPENSE_DE_PRATIQUE: &str = "dispensé de pratique";

/// Bouton et boîte « Dispense ponctuelle ». `modifications` : saisies non enregistrées, que le rechargement de la
/// feuille perdrait.
#[component]
pub fn DispensePonctuelle(
    appel_id: Uuid,
    jour: chrono::NaiveDate,
    eleves: Vec<(Uuid, String)>,
    modifications: Signal<usize>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let eleve = RwSignal::new(String::new());
    let presence = RwSignal::new("presente".to_string());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(eleves.into_iter().map(|(id, nom)| (id.to_string(), nom)));
    let envoyer = move || {
        let Ok(id) = Uuid::parse_str(&eleve.get_untracked()) else {
            erreur.set(Some("Choisissez un élève.".into()));
            return;
        };
        let requise = presence.get_untracked() == "presente";
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let r = session::client()
                .dispense_seance_poser(appel_id, id, jour, requise)
                .await;
            en_cours.set(false);
            match r {
                Ok(_) => {
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <div class="appel-rapide">
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                eleve.set(String::new());
                erreur.set(None);
                ouvert.set(true);
            })>
                "Dispense ponctuelle (mot des parents)…"
            </Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Dispense pour cette séance" id="appel-dispense">
            {move || (modifications.get() > 0).then(|| view! {
                <p role="alert">"Enregistrez d'abord vos saisies : la feuille se recharge après la dispense."</p>
            })}
            <Selection id="appel-dispense-eleve" libelle="Élève" valeur=eleve options=options.clone() requis=true/>
            <Selection id="appel-dispense-presence" libelle="Présence" valeur=presence options=vec![
                ("presente".to_string(), "Présent, dispensé de pratique".to_string()),
                ("absent".to_string(), "Dispensé de venir".to_string()),
            ]/>
            <p class="texte-attenue">"Aucune information de santé ne se saisit ici."</p>
            {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton en_cours=en_cours
                    desactive=Signal::derive(move || modifications.get() > 0 || eleve.get().is_empty())
                    on_click=Callback::new(move |_| envoyer())>
                    "Poser la dispense"
                </Bouton>
            </div>
        </Dialogue>
    }
}

/// Restrictions d'EPS en cours d'un élève dispensé de pratique, lues seulement quand on le demande.
#[component]
pub fn RestrictionsEps(eleve_id: Uuid, nom: String) -> impl IntoView {
    let demande = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let lire = demande.get();
        async move {
            if lire {
                Some(session::client().sante_inaptitudes_eleve(eleve_id).await)
            } else {
                None
            }
        }
    });
    view! {
        <div class="appel-eleve__amenagements" aria-live="polite">
            <Bouton variante=Variante::Discret taille=Taille::Compacte
                libelle_accessible=format!("Voir les restrictions d'EPS de {nom}")
                on_click=Callback::new(move |_| demande.set(true))>
                "Restrictions d'EPS"
            </Bouton>
            {move || liste.get().flatten().map(|r| match r {
                Err(_) => view! { <p>"Réservé au professeur d'EPS de l'élève."</p> }.into_any(),
                Ok(l) => {
                    let lignes: Vec<String> = l
                        .iter()
                        .filter(|i| i.etat == "en_cours")
                        .map(|i| match incapacites_texte(i) {
                            Some(t) => format!("{t} ({})", periode(i)),
                            None => format!("Inaptitude totale ({})", periode(i)),
                        })
                        .collect();
                    if lignes.is_empty() {
                        view! { <p>"Aucune inaptitude médicale en cours."</p> }.into_any()
                    } else {
                        view! { <ul>{lignes.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul> }.into_any()
                    }
                }
            })}
            <Show when=move || demande.get() && liste.get().flatten().is_none()>
                <Squelette lignes=1 libelle="Chargement…"/>
            </Show>
        </div>
    }
}
