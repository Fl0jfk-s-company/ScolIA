//! Cycle de vie de l'année (socle 5, S8) : ouverture programmée (STR-16/17), annulation d'ouverture
//! (STR-95), réouverture temporaire (STR-20) et informations de rentrée (STR-96). Le serveur décide de
//! tout ; l'écran propose et affiche les refus.

use ent_types::referentiel_admin::{AnneeStatutDto, OuvertureProgrammeeDto};
use ent_web_ui::{
    Bouton, ChampTexte, Confirmation, Dialogue, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::lire_date;
use super::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris, lire_heure, paris_vers_utc};

/// Lit un `datetime-local` saisi en heure de Paris.
fn lire_instant(texte: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::NaiveDateTime::parse_from_str(texte, "%Y-%m-%dT%H:%M")
        .ok()
        .map(paris_vers_utc)
}

/// Gestes du cycle d'une année, sous sa carte.
#[component]
pub(super) fn CycleAnnee(
    annee: AnneeStatutDto,
    programmation: Option<OuvertureProgrammeeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = annee.id;
    let libelle = annee.libelle.clone();
    match annee.statut.as_str() {
        "preparation" => view! {
            <ProgrammationOuverture id=id libelle=libelle.clone() programmation=programmation ecriture=ecriture/>
            <InformationsRentree id=id libelle=libelle ecriture=ecriture/>
        }
        .into_any(),
        "courante" => view! { <AnnulationOuverture id=id libelle=libelle ecriture=ecriture/> }.into_any(),
        "cloturee" => view! {
            <Reouverture id=id libelle=libelle jusqu_au=annee.reouverte_jusqu_au ecriture=ecriture/>
        }
        .into_any(),
        _ => ().into_any(),
    }
}

#[component]
fn ProgrammationOuverture(
    id: Uuid,
    libelle: String,
    programmation: Option<OuvertureProgrammeeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let quand = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(instant) = lire_instant(&quand.get_untracked()) else {
            erreur.set(Some("Indiquez la date et l'heure.".into()));
            return;
        };
        erreur.set(None);
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client().programmer_ouverture(id, instant).await?;
            Ok(format!(
                "Ouverture programmée le {}.",
                date_heure_paris(instant)
            ))
        });
    };
    let etat = programmation.map(|p| {
        if p.etat == "echec" {
            let motif = p.motif_echec.unwrap_or_default();
            view! { <p class="ra-note" role="alert">{format!("L'ouverture programmée a échoué : {motif}")}</p> }.into_any()
        } else {
            let le = p.prevue_le.map(date_heure_paris).unwrap_or_default();
            view! {
                <p class="ra-note">{format!("Ouverture programmée le {le}.")}</p>
                <Bouton
                    variante=Variante::Discret
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().deprogrammer_ouverture(id).await?;
                        Ok("Ouverture programmée annulée.".to_string())
                    }))
                >
                    "Annuler la programmation"
                </Bouton>
            }
            .into_any()
        }
    });
    view! {
        {etat}
        <Bouton
            variante=Variante::Secondaire
            libelle_accessible=format!("Programmer l'ouverture de {libelle}")
            on_click=Callback::new(move |_| ouvert.set(true))
        >
            "Programmer l'ouverture…"
        </Bouton>
        <Dialogue ouvert=ouvert titre=format!("Programmer l'ouverture de {libelle}") id=format!("prog-{id}")>
            <p>
                "L'année s'ouvrira automatiquement, après les mêmes contrôles qu'une ouverture manuelle. \
                 En cas de refus, rien ne change et le motif s'affiche ici."
            </p>
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                <ChampTexte
                    id=format!("prog-quand-{id}")
                    libelle="Date et heure (heure de Paris)"
                    valeur=quand
                    genre="datetime-local"
                    requis=true
                    erreur=Signal::derive(move || erreur.get())
                />
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Programmer"</Bouton>
            </form>
        </Dialogue>
    }
}

#[component]
fn AnnulationOuverture(id: Uuid, libelle: String, ecriture: Ecriture) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let refus = RwSignal::new(None::<String>);
    let demander = move |_| {
        leptos::task::spawn_local(async move {
            match session::client().apercu_annulation_ouverture(id).await {
                Ok(a) if a.possible => {
                    refus.set(None);
                    message.set(format!(
                        "L'année précédente redevient l'année en cours et cette année repasse en préparation. \
                         {} fiche(s) élève retrouvent leur classe et leur régime d'avant. Les messages déjà \
                         envoyés ne sont pas rappelés.",
                        a.eleves_retablis
                    ));
                    confirmer.set(true);
                }
                Ok(a) => refus.set(Some(
                    a.motif_refus
                        .unwrap_or_else(|| "annulation impossible".into()),
                )),
                Err(e) => refus.set(Some(super::message_echec(e))),
            }
        });
    };
    let annuler = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().annuler_ouverture_annee(id).await?;
            Ok("Ouverture annulée.".to_string())
        });
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(demander)>"Annuler l'ouverture…"</Bouton>
        {move || refus.get().map(|m| view! {
            <p class="ra-note" role="alert">{format!("Annulation impossible : {m}.")}</p>
        })}
        {move || {
            let texte = message.get();
            let titre = format!("Annuler l'ouverture de {libelle} ?");
            (!texte.is_empty()).then(|| view! {
                <Confirmation
                    ouvert=confirmer
                    id=format!("annul-{id}")
                    titre=titre
                    message=texte
                    libelle_confirmer="Annuler l'ouverture"
                    danger=true
                    on_confirmer=annuler
                />
            })
        }}
    }
}

#[component]
fn Reouverture(
    id: Uuid,
    libelle: String,
    jusqu_au: Option<chrono::DateTime<chrono::Utc>>,
    ecriture: Ecriture,
) -> impl IntoView {
    if let Some(j) = jusqu_au {
        return view! {
            <p class="ra-note">{format!("Rouverte jusqu'au {}. Elle se refermera seule.", date_heure_paris(j))}</p>
            <Bouton
                variante=Variante::Secondaire
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().refermer_annee(id).await?;
                    Ok("Année refermée.".to_string())
                }))
            >
                "Refermer maintenant"
            </Bouton>
        }
        .into_any();
    }
    let ouvert = RwSignal::new(false);
    let jours = RwSignal::new("7".to_string());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = jours
            .get_untracked()
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|n| (1..=30).contains(n));
        let m = motif.get_untracked().trim().to_string();
        let (Some(n), true) = (n, m.chars().count() >= 3) else {
            erreur.set(Some(
                "Indiquez un motif et une durée de 1 à 30 jours.".into(),
            ));
            return;
        };
        erreur.set(None);
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client().rouvrir_annee(id, n, &m).await?;
            Ok(format!("Année rouverte pour {n} jour(s)."))
        });
    };
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>
            "Rouvrir temporairement…"
        </Bouton>
        <Dialogue ouvert=ouvert titre=format!("Rouvrir l'année {libelle}") id=format!("rouv-{id}")>
            <p>
                "Les corrections redeviennent possibles pendant la durée choisie, puis l'année se referme seule. \
                 Réservé à la direction ; le motif est conservé."
            </p>
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id=format!("rouv-jours-{id}") libelle="Durée (jours, 30 au plus)" valeur=jours genre="number" requis=true/>
                <ChampTexte
                    id=format!("rouv-motif-{id}")
                    libelle="Motif"
                    valeur=motif
                    requis=true
                    erreur=Signal::derive(move || erreur.get())
                />
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Rouvrir"</Bouton>
            </form>
        </Dialogue>
    }
    .into_any()
}

#[component]
fn InformationsRentree(id: Uuid, libelle: String, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <Bouton
            variante=Variante::Secondaire
            libelle_accessible=format!("Informations de rentrée de {libelle}")
            on_click=Callback::new(move |_| ouvert.set(true))
        >
            "Informations de rentrée…"
        </Bouton>
        <Dialogue ouvert=ouvert titre=format!("Informations de rentrée {libelle}") id=format!("rentree-{id}")>
            {move || ouvert.get().then(|| view! { <SaisieRentree id=id ecriture=ecriture/> })}
        </Dialogue>
    }
}

#[component]
fn SaisieRentree(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || async move {
        version.get();
        let c = session::client();
        let infos = c.rentree_informations(id).await?;
        let niveaux = c.niveaux().await?;
        Ok::<_, ent_web_api::ApiError>((infos, niveaux))
    });
    let niveau = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(date) = lire_date(&jour.get_untracked()) else {
            erreur.set(Some("Indiquez la date de rentrée.".into()));
            return;
        };
        erreur.set(None);
        let niveau_id = Uuid::parse_str(&niveau.get_untracked()).ok();
        let (h, m) = (lire_heure(&heure.get_untracked()), message.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .publier_rentree(id, niveau_id, date, h, &m)
                .await?;
            version.update(|v| *v += 1);
            Ok("Information de rentrée publiée.".to_string())
        });
    };
    view! {
        <p>
            "Visible des familles et des élèves dès la publication. Aucune classe de la nouvelle année n'est montrée."
        </p>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <p role="alert">{super::message_echec(e)}</p> }.into_any(),
            Some(Ok((infos, niveaux))) => {
                let options = std::iter::once((String::new(), "Tous les niveaux".to_string()))
                    .chain(niveaux.into_iter().map(|n| (n.id.to_string(), n.libelle)))
                    .collect::<Vec<_>>();
                view! {
                    <ul class="ra-liste">
                        {infos.into_iter().map(|i| {
                            let cible = i.niveau_libelle.unwrap_or_else(|| "Tous les niveaux".into());
                            let quand = match i.heure {
                                Some(h) => format!("{} à {}", date_complete(i.date_rentree), h.format("%H:%M")),
                                None => date_complete(i.date_rentree),
                            };
                            let rid = i.id;
                            view! {
                                <li>
                                    <strong>{cible}</strong>{format!(" : {quand}")}
                                    <Bouton
                                        variante=Variante::Discret
                                        en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().retirer_rentree(rid).await?;
                                            version.update(|v| *v += 1);
                                            Ok("Information retirée.".to_string())
                                        }))
                                    >
                                        "Retirer"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <Selection id=format!("rentree-niveau-{id}") libelle="Niveau" valeur=niveau options=options/>
                }
                .into_any()
            }
        }}
        <form class="ra-formulaire" on:submit=envoyer novalidate>
            <ChampTexte
                id=format!("rentree-jour-{id}")
                libelle="Date de rentrée"
                valeur=jour
                genre="date"
                requis=true
                erreur=Signal::derive(move || erreur.get())
            />
            <ChampTexte id=format!("rentree-heure-{id}") libelle="Heure (facultative)" valeur=heure genre="time"/>
            <ZoneTexte id=format!("rentree-message-{id}") libelle="Message (facultatif)" valeur=message/>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Publier"</Bouton>
        </form>
    }
}
