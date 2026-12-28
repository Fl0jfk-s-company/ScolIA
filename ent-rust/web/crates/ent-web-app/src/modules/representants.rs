//! Socle 46, lots DEM7 et DEM11 : `/web/representants` (familles et représentants), `/web/instances/representants`
//! (désignation par la direction) et les blocs de vote de séance. Le serveur juge les droits et toutes les règles.

use chrono::Utc;
use ent_web_api::{DestinationRep, FilRep, ScrutinSeance};
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::modules::instances_l28::FormVote;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

pub const ADRESSE_REPRESENTANTS: &str = "/web/representants";
pub const ADRESSE_DESIGNATIONS: &str = "/web/instances/representants";

fn poster(ecr: Ecriture, chemin: String, corps: Value, message: &'static str) {
    ecr.lancer(async move {
        session::client().post_json(&chemin, corps).await?;
        Ok(message.to_string())
    });
}

/// Valeur de sélection d'une destination : vide pour l'établissement.
fn valeur_destination(d: &DestinationRep) -> String {
    d.classe_id
        .map(|c| c.to_string())
        .unwrap_or_else(|| "etablissement".into())
}

fn options_destinations(l: &[DestinationRep]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "Choisir…".to_string())];
    o.extend(l.iter().map(|d| {
        let noms = if d.representants.is_empty() {
            String::new()
        } else {
            format!(" ({})", d.representants.join(", "))
        };
        (valeur_destination(d), format!("{}{noms}", d.libelle))
    }));
    o
}

/// `None` si rien n'est choisi ; `Some(None)` pour l'établissement.
fn classe_choisie(valeur: &str) -> Option<Option<Uuid>> {
    match valeur {
        "" => None,
        "etablissement" => Some(None),
        v => v.parse().ok().map(Some),
    }
}

#[component]
pub fn PageRepresentants() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().representants_espace().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <Title text="Représentants des parents"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Représentants des parents".to_string()
            sous_titre="Écrivez aux représentants de la classe ou de l'établissement. Seuls vous et eux lisent ces messages.".to_string()
        />
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => view! {
                <section class="fgc-section" aria-label="Publications">
                    <h2 class="vs-section-titre">"Publications des représentants"</h2>
                    {if d.publications.is_empty() {
                        view! { <EtatVide titre="Aucune publication" message="Les comptes rendus des représentants paraissent ici."/> }.into_any()
                    } else {
                        view! { <ul class="jvs-liste">{d.publications.into_iter().map(|p| {
                            let id = p.id;
                            view! {
                                <li class="pile carte">
                                    <p><strong>{p.titre}</strong></p>
                                    <p>{format!("{}, {}, le {}", p.auteur, p.destinataire, a_paris(p.publie_le).format("%d/%m/%Y"))}</p>
                                    <p class="inst-texte">{p.texte}</p>
                                    {p.retirable.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                                        on:click=move |_| poster(ecr, format!("/representants/publications/{id}/retrait"), json!({}), "Publication retirée.")>"Retirer"</Bouton> })}
                                </li>
                            }
                        }).collect_view()}</ul> }.into_any()
                    }}
                    {(!d.mes_representations.is_empty()).then(|| view! { <FormPublication ecr=ecr destinations=d.mes_representations.clone()/> })}
                </section>
                <section class="fgc-section" aria-label="Messages">
                    <h2 class="vs-section-titre">"Messages"</h2>
                    {if d.fils.is_empty() {
                        view! { <EtatVide titre="Aucun message" message="Aucun échange avec les représentants."/> }.into_any()
                    } else {
                        view! { <ul class="jvs-liste">{d.fils.into_iter().map(|f| view! { <Fil f=f ecr=ecr/> }).collect_view()}</ul> }.into_any()
                    }}
                    {(!d.destinations.is_empty()).then(|| view! { <FormFil ecr=ecr destinations=d.destinations.clone()/> })}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Fil(f: FilRep, ecr: Ecriture) -> impl IntoView {
    let id = f.id;
    let texte = RwSignal::new(String::new());
    let repondre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/representants/fils/{id}/reponses"),
            json!({ "texte": texte.get_untracked() }),
            "Réponse envoyée.",
        );
    };
    view! {
        <li class="pile carte">
            <p><strong>{f.sujet}</strong>{format!(" · {}", f.destinataire)}{if f.recu { " · reçu comme représentant" } else { "" }}</p>
            <ul>{f.messages.into_iter().map(|m| view! {
                <li>
                    <p>{format!("{}, le {}", if m.de_moi { "Vous".to_string() } else { m.auteur }, a_paris(m.cree_le).format("%d/%m/%Y à %H:%M"))}</p>
                    <p class="inst-texte">{m.texte}</p>
                </li>
            }).collect_view()}</ul>
            <details>
                <summary>"Répondre"</summary>
                <form class="fgc-formulaire" on:submit=repondre novalidate=true>
                    <ZoneTexte id=format!("rep-r-{id}") libelle="Votre réponse" valeur=texte requis=true/>
                    <Bouton soumettre=true en_cours=ecr.en_cours>"Envoyer"</Bouton>
                </form>
            </details>
        </li>
    }
}

#[component]
fn FormFil(ecr: Ecriture, destinations: Vec<DestinationRep>) -> impl IntoView {
    let dest = RwSignal::new(String::new());
    let sujet = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(classe) = classe_choisie(&dest.get_untracked()) else {
            return erreur.set(Some("Choisissez à qui écrire.".into()));
        };
        erreur.set(None);
        poster(
            ecr,
            "/representants/fils".into(),
            json!({ "classe_id": classe, "sujet": sujet.get_untracked(), "texte": texte.get_untracked() }),
            "Message envoyé.",
        );
    };
    view! {
        <details>
            <summary>"Écrire aux représentants"</summary>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <Selection id="rep-dest" libelle="À qui" valeur=dest options=options_destinations(&destinations)/>
                <ChampTexte id="rep-sujet" libelle="Sujet" valeur=sujet requis=true/>
                <ZoneTexte id="rep-texte" libelle="Message" valeur=texte requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecr.en_cours>"Envoyer"</Bouton>
            </form>
        </details>
    }
}

#[component]
fn FormPublication(ecr: Ecriture, destinations: Vec<DestinationRep>) -> impl IntoView {
    let dest = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let publier = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(classe) = classe_choisie(&dest.get_untracked()) else {
            return erreur.set(Some("Choisissez qui lira la publication.".into()));
        };
        erreur.set(None);
        poster(
            ecr,
            "/representants/publications".into(),
            json!({ "classe_id": classe, "titre": titre.get_untracked(), "texte": texte.get_untracked() }),
            "Publication en ligne.",
        );
    };
    view! {
        <details>
            <summary>"Publier un compte rendu"</summary>
            <form class="fgc-formulaire" on:submit=publier novalidate=true>
                <Selection id="pub-dest" libelle="Pour" valeur=dest options=options_destinations(&destinations)/>
                <ChampTexte id="pub-titre" libelle="Titre" valeur=titre requis=true/>
                <ZoneTexte id="pub-texte" libelle="Texte" valeur=texte requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecr.en_cours>"Publier"</Bouton>
            </form>
        </details>
    }
}

#[component]
pub fn PageDesignations() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().representants_designations().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Représentants des classes"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Représentants des parents par classe".to_string()
            sous_titre="Les parents désignés ici reçoivent les messages des familles de leur classe. Les élus au conseil représentent l'établissement.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun représentant de classe" message="Désignez les premiers ci-dessous."/> }.into_any(),
            Some(Ok(l)) => view! {
                <table>
                    <caption>"Représentants en cours"</caption>
                    <thead><tr><th scope="col">"Classe"</th><th scope="col">"Parent"</th><th scope="col">"Depuis le"</th><th scope="col">"Action"</th></tr></thead>
                    <tbody>{l.into_iter().map(|d| {
                        let id = d.id;
                        view! {
                            <tr>
                                <th scope="row">{d.classe}</th>
                                <td>{d.nom.clone()}</td>
                                <td>{d.du.format("%d/%m/%Y").to_string()}</td>
                                <td><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours libelle_accessible=format!("Retirer {}", d.nom)
                                    on:click=move |_| poster(ecr, format!("/representants/designations/{id}/retrait"), json!({}), "Désignation terminée.")>"Retirer"</Bouton></td>
                            </tr>
                        }
                    }).collect_view()}</tbody>
                </table>
            }.into_any(),
        }}
        <FormDesignation ecr=ecr/>
    }
}

#[component]
fn FormDesignation(ecr: Ecriture) -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().classes(Utc::now().date_naive()).await });
    let classe = RwSignal::new(String::new());
    let saisie = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let personne = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let trouves = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().personnes_rechercher(q.trim()).await
        }
    });
    let designer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match (
            classe.get_untracked().parse::<Uuid>(),
            personne.get_untracked().parse::<Uuid>(),
        ) {
            (Ok(c), Ok(p)) => {
                erreur.set(None);
                poster(
                    ecr,
                    "/representants/designations".into(),
                    json!({ "classe_id": c, "personne_id": p }),
                    "Représentant désigné.",
                );
            }
            _ => erreur.set(Some("Choisissez la classe et le parent.".into())),
        }
    };
    view! {
        <section class="fgc-section" aria-label="Désigner un représentant">
            <h2 class="vs-section-titre">"Désigner un représentant"</h2>
            <form class="fgc-formulaire" on:submit=designer novalidate=true>
                {move || match classes.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut o = vec![(String::new(), "Choisir…".to_string())];
                        o.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                        view! { <Selection id="des-classe" libelle="Classe" valeur=classe options=o/> }.into_any()
                    }
                }}
                <ChampTexte id="des-q" libelle="Nom du parent" valeur=saisie/>
                <Bouton variante=Variante::Secondaire on:click=move |_| { personne.set(String::new()); recherche.set(saisie.get_untracked()); }>"Rechercher"</Bouton>
                {move || match trouves.get() {
                    None => view! { <Squelette lignes=1 libelle="Recherche…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => ().into_any(),
                    Some(Ok(l)) => {
                        let mut o = vec![(String::new(), "Choisir…".to_string())];
                        o.extend(l.into_iter().map(|t| (t.personne.id.to_string(), format!("{} {}", t.personne.nom, t.personne.prenom.unwrap_or_default()))));
                        view! { <Selection id="des-personne" libelle="Parent" valeur=personne options=o/> }.into_any()
                    }
                }}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecr.en_cours>"Désigner"</Bouton>
            </form>
        </section>
    }
}

// ───────────────────────────── Vote de séance ─────────────────────────────

/// Limite du vote secret, dite à l'écran : ni les bulletins ni les écrans ne portent de nom, mais la base garde l'ordre des
/// écritures.
const LIMITE_SECRET: &str = "Vote secret : aucun écran ni aucun bulletin ne porte votre nom, mais un administrateur de la base de données pourrait rapprocher qui a voté quoi.";

const CHOIX: [(&str, &str); 4] = [
    ("pour", "Pour"),
    ("contre", "Contre"),
    ("abstention", "Abstention"),
    ("refus", "Ne prend pas part au vote"),
];

#[component]
fn Bulletin(s: ScrutinSeance, ecr: Ecriture) -> impl IntoView {
    let id = s.id;
    let restantes = s.mes_voix;
    view! {
        <li class="pile carte">
            <p><strong>{s.intitule}</strong>{format!(" · {}", s.instance_libelle)}</p>
            <p>{format!("{} : {} voix sur {} exprimées", if s.secret { "Vote secret" } else { "Vote public" }, s.votants, s.attendus)}</p>
            {s.secret.then(|| view! { <p>{LIMITE_SECRET}</p> })}
            {(restantes > 0).then(|| view! {
                <p>{format!("Il vous reste {restantes} voix à exprimer.")}</p>
                <div class="fgc-actions">{CHOIX.iter().map(|(code, libelle)| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                        on:click=move |_| poster(ecr, format!("/vote-seance/scrutins/{id}/voix"), json!({ "choix": code }), "Voix enregistrée.")>
                        {*libelle}
                    </Bouton>
                }).collect_view()}</div>
            })}
        </li>
    }
}

/// Votes ouverts qui me concernent ; absent quand le vote sur tablette est éteint.
#[component]
pub fn MesVotesSeance() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().mes_votes_seance().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match etat.get() {
            Some(Ok(e)) if e.actif && !e.scrutins.is_empty() => view! {
                <section class="fgc-section" aria-label="Votes en séance">
                    <h2 class="vs-section-titre">"Votes en séance"</h2>
                    <ul class="jvs-liste">{e.scrutins.into_iter().map(|s| view! { <Bulletin s=s ecr=ecr/> }).collect_view()}</ul>
                    <Bouton variante=Variante::Secondaire on:click=move |_| etat.refetch()>"Actualiser"</Bouton>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Côté président de séance : ouvrir, suivre, clore ou annuler le vote sur tablette. La saisie à la main du résultat est
/// proposée tant qu'aucun vote sur tablette n'est ouvert pour ce point. Seule elle apparaît quand le vote est éteint.
#[component]
pub fn VoteTablette(seance: Uuid, point: Uuid, ecr: Ecriture) -> impl IntoView {
    let etat =
        LocalResource::new(
            move || async move { session::client().vote_seance_suivi(seance).await },
        );
    let saisie = move || view! { <FormVote point=point ecr=ecr/> };
    view! {
        {move || match etat.get() {
            None => ().into_any(),
            Some(Ok(e)) if e.actif => match e.scrutins.into_iter().find(|s| s.point_id == point) {
                None => view! {
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                            on:click=move |_| poster(ecr, format!("/vote-seance/points/{point}/ouverture"), json!({ "secret": false }), "Vote ouvert sur les tablettes.")>
                            "Faire voter sur tablette"
                        </Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                            on:click=move |_| poster(ecr, format!("/vote-seance/points/{point}/ouverture"), json!({ "secret": true }), "Vote secret ouvert sur les tablettes.")>
                            "Faire voter à bulletin secret"
                        </Bouton>
                    </div>
                    <p>"À bulletin secret, les bulletins ne portent aucun nom, mais un administrateur de la base de données pourrait rapprocher qui a voté quoi. Pour un secret garanti, votez sur papier et saisissez le résultat."</p>
                    {saisie()}
                }.into_any(),
                Some(s) => {
                    let id = s.id;
                    view! {
                        <p role="status">{format!("Vote en cours : {} voix sur {} exprimées.", s.votants, s.attendus)}</p>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire on:click=move |_| etat.refetch()>"Actualiser"</Bouton>
                            <Bouton en_cours=ecr.en_cours on:click=move |_| poster(ecr, format!("/vote-seance/scrutins/{id}/cloture"), json!({}), "Vote clos et enregistré.")>"Clore le vote"</Bouton>
                            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| poster(ecr, format!("/vote-seance/scrutins/{id}/cloture"), json!({ "preponderante_pour": true }), "Vote clos, égalité tranchée par le président.")>"Clore avec la voix du président"</Bouton>
                            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| poster(ecr, format!("/vote-seance/scrutins/{id}/annulation"), json!({}), "Vote annulé.")>"Annuler le vote"</Bouton>
                        </div>
                    }.into_any()
                }
            },
            _ => saisie().into_any(),
        }}
    }
}
