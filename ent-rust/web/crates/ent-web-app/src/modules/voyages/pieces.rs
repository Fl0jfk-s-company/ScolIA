//! Fichiers joints au dossier : programme, liste, documents, programme du chauffeur. Le serveur contrôle
//! le contenu réel, la taille et les droits.

use ent_web_api::{depot_fichier, ApiError, PieceJointeDto};
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_equipe::{libelle_categorie_piece, taille_lisible, CATEGORIES_PIECE};
use crate::modules::absences_personnels::fichiers::{lire_piece_choisie, Lecture, PieceChoisie};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Pieces(id: Uuid) -> impl IntoView {
    let l = LocalResource::new(
        move || async move { session::client().voyage_pieces_jointes(id).await },
    );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des fichiers…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(p)) => view! {
                <section aria-labelledby="voy-pieces">
                    <h2 id="voy-pieces" class="vs-section-titre">"Fichiers du dossier"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    {p.pieces.is_empty().then(|| view! { <p class="texte-attenue">"Aucun fichier joint."</p> })}
                    <ul class="voy-liste voy-liste--simple">
                        {p.pieces.into_iter().map(|f| view! { <Piece id=id f=f gere=p.peut_gerer ecriture=ecriture/> }).collect_view()}
                    </ul>
                    {p.peut_gerer.then(|| view! { <Depot id=id ecriture=ecriture/> })}
                    <ExportDossier id=id/>
                    <CarteAssistance id=id/>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Piece(id: Uuid, f: PieceJointeDto, gere: bool, ecriture: Ecriture) -> impl IntoView {
    let pid = f.id;
    let nom = StoredValue::new(f.nom.clone());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <li class="voy-ligne">
            <span>{format!("{} · {} · {}", libelle_categorie_piece(&f.categorie), f.nom, taille_lisible(f.taille))}</span>
            <Bouton variante=Variante::Discret libelle_accessible=format!("Télécharger {}", f.nom)
                on_click=Callback::new(move |_| {
                    erreur.set(None);
                    leptos::task::spawn_local(async move {
                        match session::client().voyage_piece_jointe_contenu(id, pid).await {
                            Ok(o) => {
                                if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement(&nom.get_value(), "application/octet-stream", &o) {
                                    erreur.set(Some(m));
                                }
                            }
                            Err(e) => erreur.set(Some(e.message_utilisateur())),
                        }
                    });
                })>"Télécharger"</Bouton>
            {gere.then(|| view! {
                <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer {}", f.nom) en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().voyage_piece_jointe_retirer(id, pid).await?;
                        Ok("Fichier retiré du dossier.".to_string())
                    }))>"Retirer"</Bouton>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </li>
    }
}

#[component]
fn Depot(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let categorie = RwSignal::new("programme".to_string());
    let choisi = RwSignal::new(None::<PieceChoisie>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let options: Vec<(String, String)> = CATEGORIES_PIECE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <Selection id="voy-piece-categorie" libelle="Type de fichier" valeur=categorie options=options/>
        <div class="ui-champ">
            <label class="ui-champ__libelle" for="voy-piece-fichier">"Fichier à joindre"</label>
            <input id="voy-piece-fichier" class="ui-champ__controle" type="file" node_ref=champ
                aria-describedby="voy-piece-aide"
                on:change=move |_| {
                    let Some(input) = champ.get() else { return };
                    leptos::task::spawn_local(async move {
                        match lire_piece_choisie(&input).await {
                            Lecture::Aucun => choisi.set(None),
                            Lecture::Fichier(f) => { ecriture.erreur.set(None); choisi.set(Some(f)); }
                            Lecture::Refuse(m) => { input.set_value(""); choisi.set(None); ecriture.erreur.set(Some(m)); }
                        }
                    });
                }/>
            <p id="voy-piece-aide" class="ui-champ__aide">"PDF, image ou document bureautique, 10 Mo au maximum."</p>
        </div>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let Some(f) = choisi.get_untracked() else {
                ecriture.erreur.set(Some("Choisissez un fichier.".into()));
                return;
            };
            let c = categorie.get_untracked();
            ecriture.lancer(async move {
                let depot = depot_fichier(&f.nom, &f.mime, &f.octets);
                session::client().voyage_piece_jointe_ajouter(id, &c, &depot).await?;
                Ok("Fichier joint au dossier.".to_string())
            });
            choisi.set(None);
            if let Some(input) = champ.get_untracked() {
                input.set_value("");
            }
        })>"Joindre au dossier"</Bouton>
    }
}

fn telecharger(
    nom: String,
    erreur: RwSignal<Option<String>>,
    octets: impl std::future::Future<Output = Result<Vec<u8>, ApiError>> + 'static,
) {
    erreur.set(None);
    leptos::task::spawn_local(async move {
        match octets.await {
            Ok(o) => {
                if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement(
                    &nom,
                    "application/octet-stream",
                    &o,
                ) {
                    erreur.set(Some(m));
                }
            }
            Err(e) => erreur.set(Some(e.message_utilisateur())),
        }
    });
}

#[component]
fn ExportDossier(id: Uuid) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    view! {
        <p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                telecharger("dossier-sortie.zip".into(), erreur, async move {
                    session::client().voyage_dossier_zip(id).await
                })
            })>"Télécharger le dossier complet (ZIP)"</Bouton>
        </p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Carte d'assistance de l'établissement : l'équipe l'ouvre, la direction la dépose ou la remplace.
#[component]
fn CarteAssistance(id: Uuid) -> impl IntoView {
    let l =
        LocalResource::new(
            move || async move { session::client().voyage_carte_assistance(id).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    let erreur = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    view! {
        {move || l.get().and_then(Result::ok).map(|c| view! {
            <h3>"Carte d'assistance"</h3>
            <RetourEcriture ecriture=ecriture/>
            {match c.nom {
                Some(nom) => {
                    let n = StoredValue::new(nom.clone());
                    view! {
                        <p>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                telecharger(n.get_value(), erreur, async move {
                                    session::client().voyage_carte_assistance_contenu(id).await
                                })
                            })>{format!("Ouvrir la carte ({nom})")}</Bouton>
                        </p>
                    }.into_any()
                }
                None => view! { <p class="texte-attenue">"Aucune carte déposée par l'établissement."</p> }.into_any(),
            }}
            {c.peut_deposer.then(|| view! {
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="voy-carte-fichier">
                        "Déposer ou remplacer la carte (commune à toutes les sorties)"
                    </label>
                    <input id="voy-carte-fichier" class="ui-champ__controle" type="file" node_ref=champ
                        on:change=move |_| {
                            let Some(input) = champ.get() else { return };
                            leptos::task::spawn_local(async move {
                                match lire_piece_choisie(&input).await {
                                    Lecture::Aucun => {}
                                    Lecture::Refuse(m) => { input.set_value(""); ecriture.erreur.set(Some(m)); }
                                    Lecture::Fichier(f) => {
                                        input.set_value("");
                                        ecriture.lancer(async move {
                                            let depot = depot_fichier(&f.nom, &f.mime, &f.octets);
                                            session::client().voyage_carte_assistance_deposer(id, &depot).await?;
                                            Ok("Carte d'assistance enregistrée.".to_string())
                                        });
                                    }
                                }
                            });
                        }/>
                </div>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        })}
    }
}
