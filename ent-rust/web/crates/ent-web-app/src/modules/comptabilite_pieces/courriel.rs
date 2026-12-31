//! « Reçus par courriel » (CG20) : réglage de la réception, expéditeurs acceptés, quarantaine et simulation d'un message
//! (aucune boîte de messagerie n'est reliée). Le serveur décide de tout ; l'écran n'ajoute aucune règle.

use ent_types::comptabilite_pieces::{CourrielRecuDto, ReglageReception};
use ent_web_api::ApiError;
use ent_web_ui::{Badge, Bouton, Case, ChampTexte, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::commun::{a_un, ActionMotif};
use super::modele::*;
use crate::modules::cahier::fichiers::{lire_fichier_choisi, FichierChoisi, Lecture};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const GESTION: [&str; 2] = ["factures_fournisseurs.gerer", "comptabilite.parametrer"];
const PARAMETRAGE: [&str; 1] = ["comptabilite.parametrer"];

#[component]
pub fn Courriels(
    ecriture: Ecriture,
    version: RwSignal<u32>,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <section aria-labelledby="pie-courriels">
            <h2 id="pie-courriels" class="vs-section-titre">"Reçus par courriel"</h2>
            <p class="texte-attenue">"Aucune boîte de messagerie n'est encore reliée : la simulation suit le même chemin qu'un message reçu. Un expéditeur inconnu reste en quarantaine et ses pièces ne sont pas lues."</p>
            {move || if a_un(&moteur.get(), &GESTION) {
                view! {
                    <Messages ecriture=ecriture version=version choisie=choisie/>
                    <Simulation ecriture=ecriture/>
                    <Expediteurs ecriture=ecriture version=version/>
                }.into_any()
            } else {
                view! { <p role="status">"La boîte de réception est réservée aux personnes qui gèrent les factures fournisseurs."</p> }.into_any()
            }}
            <Reglage ecriture=ecriture version=version/>
        </section>
    }
}

#[component]
fn Messages(
    ecriture: Ecriture,
    version: RwSignal<u32>,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pie_courriels().await }
    });
    view! {
        <h3>"Messages"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des messages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun message" message="Les factures envoyées à l'adresse de réception apparaîtront ici."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|m| view! { <Message m=m ecriture=ecriture choisie=choisie/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Message(
    m: CourrielRecuDto,
    ecriture: Ecriture,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = m.id;
    let ton = match m.etat.as_str() {
        "traite" => TonEtat::Ok,
        "rejete" => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    };
    let titre = format!(
        "{} · {} · {} pièce(s) jointe(s)",
        m.expediteur,
        if m.objet.is_empty() {
            "(sans objet)"
        } else {
            &m.objet
        },
        m.nb_pieces
    );
    let attente = m.etat == "quarantaine" || m.etat == "a_traiter";
    let expediteur = m.expediteur.clone();
    let retenir = RwSignal::new(false);
    view! {
        <li class="voy-ligne">
            <span>{titre}</span>
            <Badge libelle=libelle_etat_courriel(&m.etat) ton=ton/>
            {m.motif.clone().map(|t| view! { <span class="texte-attenue">{t}</span> })}
            <ul>
                {m.pieces.iter().map(|p| {
                    let texte = phrase_piece_courriel(p);
                    let numero = p.piece_numero.clone().unwrap_or_default();
                    let ouvrir = p.piece_id.map(|piece| view! {
                        <Bouton variante=Variante::Discret libelle_accessible=format!("Ouvrir la pièce {numero}") on_click=Callback::new(move |_| choisie.set(Some(piece)))>"Ouvrir"</Bouton>
                    });
                    view! { <li>{texte}{ouvrir}</li> }
                }).collect_view()}
            </ul>
            {attente.then(|| view! {
                {move || a_un(&moteur.get(), &PARAMETRAGE).then(|| view! {
                    <Case id=format!("pie-retenir-{id}") libelle=format!("Accepter désormais {expediteur}") coche=retenir/>
                })}
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let r = retenir.get_untracked();
                    ecriture.lancer(async move {
                        session::client().pie_accepter_courriel(id, r).await?;
                        Ok("Message accepté : ses pièces jointes sont enregistrées, à valider.".to_string())
                    });
                })>"Accepter et lire les pièces"</Bouton>
                <ActionMotif id=format!("pie-courriel-rejet-{id}") libelle="Rejeter le message" aide="Motif du rejet (3 caractères au moins)" variante=Variante::Danger ecriture=ecriture on_valider=Callback::new(move |motif: String| {
                    ecriture.lancer(async move {
                        session::client().pie_rejeter_courriel(id, &motif).await?;
                        Ok("Message rejeté.".to_string())
                    });
                })/>
            })}
        </li>
    }
}

#[component]
fn Simulation(ecriture: Ecriture) -> impl IntoView {
    let expediteur = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let erreur = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => fichier.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    input.set_value("");
                    fichier.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let de = expediteur.get_untracked().trim().to_string();
        let piece = fichier.get_untracked();
        // Un fichier « .eml » est un message complet ; tout autre fichier est la pièce jointe d'un message composé ici.
        let est_message = piece
            .as_ref()
            .is_some_and(|f| f.nom.to_lowercase().ends_with(".eml"));
        if !est_message && de.is_empty() {
            erreur.set(Some(
                "Indiquez l'adresse de l'expéditeur, ou choisissez un message « .eml ».".into(),
            ));
            return;
        }
        erreur.set(None);
        let sujet = objet.get_untracked();
        if let Some(input) = champ.get_untracked() {
            input.set_value("");
        }
        fichier.set(None);
        ecriture.lancer(async move {
            let client = session::client();
            let m = match &piece {
                Some(f) if est_message => {
                    client
                        .pie_simuler_courriel(Some(&f.octets), "", "", None)
                        .await?
                }
                p => {
                    client
                        .pie_simuler_courriel(
                            None,
                            &de,
                            &sujet,
                            p.as_ref().map(|f| (f.nom.as_str(), f.octets.as_slice())),
                        )
                        .await?
                }
            };
            Ok(match m.etat.as_str() {
                "quarantaine" => {
                    "Message reçu d'un expéditeur inconnu : il attend en quarantaine.".to_string()
                }
                "traite" => {
                    "Message reçu et traité : voyez ci-dessus ce que sont devenues ses pièces."
                        .to_string()
                }
                _ => "Message reçu.".to_string(),
            })
        });
    };
    view! {
        <details class="ach-action">
            <summary>"Simuler un message reçu"</summary>
            <form on:submit=envoyer>
                <ChampTexte id="pie-sim-de" libelle="Expéditeur" valeur=expediteur genre="email"/>
                <ChampTexte id="pie-sim-objet" libelle="Objet" valeur=objet/>
                <label for="pie-sim-fichier">"Pièce jointe, ou message complet (.eml)"</label>
                <input id="pie-sim-fichier" type="file" accept="application/pdf,image/png,image/jpeg,image/webp,.xml,.eml,message/rfc822" node_ref=champ on:change=choisir/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Faire arriver le message"</Bouton>
            </form>
        </details>
    }
}

#[component]
fn Expediteurs(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let nouveau = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pie_expediteurs().await }
    });
    view! {
        <details class="ach-action">
            <summary>"Expéditeurs acceptés"</summary>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune adresse ajoutée à la main."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|e| {
                        let id = e.id;
                        let texte = match &e.fournisseur_nom {
                            Some(f) => format!("{} ({f})", e.motif),
                            None => e.motif.clone(),
                        };
                        let libelle = format!("Retirer {}", e.motif);
                        view! {
                            <li>{texte}" "
                                {move || a_un(&moteur.get(), &PARAMETRAGE).then(|| view! {
                                    <Bouton variante=Variante::Discret libelle_accessible=libelle.clone() on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().pie_retirer_expediteur(id).await?;
                                            Ok("Expéditeur retiré.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            {move || a_un(&moteur.get(), &PARAMETRAGE).then(|| view! {
                <ChampTexte id="pie-exp" libelle="Ajouter une adresse ou un domaine (@fournisseur.fr)" valeur=nouveau/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let motif = nouveau.get_untracked();
                    ecriture.lancer(async move {
                        session::client().pie_ajouter_expediteur(&motif).await?;
                        nouveau.set(String::new());
                        Ok("Expéditeur accepté.".to_string())
                    });
                })>"Ajouter"</Bouton>
            })}
        </details>
    }
}

#[component]
fn Reglage(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let r = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pie_reglage().await }
    });
    view! {
        <details class="ach-action">
            <summary>"Réglages de la réception et des scans"</summary>
            {move || match r.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p role="status">"Réglages non accessibles avec vos droits."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
                Some(Ok(reglage)) => view! { <Formulaire reglage=reglage ecriture=ecriture/> }.into_any(),
            }}
        </details>
    }
}

#[component]
fn Formulaire(reglage: ReglageReception, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let adresse = RwSignal::new(reglage.adresse.clone().unwrap_or_default());
    let actif = RwSignal::new(reglage.actif);
    let contacts = RwSignal::new(reglage.contacts_fournisseurs);
    let jours = RwSignal::new(reglage.jours_quarantaine.to_string());
    let scans = RwSignal::new(reglage.lecture_scans);
    let rejetes = RwSignal::new(reglage.jours_conservation_rejetes.to_string());
    let attribuee = reglage.adresse_attribuee.clone();
    let provisoire = reglage.adresse_provisoire;
    let erreur = RwSignal::new(None::<String>);
    let fige = Signal::derive(move || !a_un(&moteur.get(), &PARAMETRAGE));
    view! {
        {(!reglage.lecteur_disponible).then(|| view! { <p role="status">"Le lecteur de scans n'est pas installé sur ce serveur : les scans se saisissent à la main."</p> })}
        <p>"Adresse propre à votre établissement : "<strong>{attribuee}</strong></p>
        {provisoire.then(|| view! { <p class="texte-attenue">"Adresse provisoire : aucune boîte de messagerie n'est encore reliée."</p> })}
        <ChampTexte id="pie-reg-adresse" libelle="Autre adresse à donner aux fournisseurs (laisser vide sinon)" valeur=adresse genre="email" desactive=fige/>
        <Case id="pie-reg-actif" libelle="Recevoir les factures par courriel" coche=actif desactive=fige/>
        <Case id="pie-reg-contacts" libelle="Accepter les adresses des contacts de nos fournisseurs" coche=contacts desactive=fige/>
        <Case id="pie-reg-scans" libelle="Lire automatiquement les scans et les photos" coche=scans desactive=fige/>
        <ChampTexte id="pie-reg-jours" libelle="Rejeter un message laissé en quarantaine après (jours)" valeur=jours genre="number" desactive=fige/>
        <ChampTexte id="pie-reg-rejetes" libelle="Détruire le fichier d'un message rejeté après (jours)" valeur=rejetes genre="number" desactive=fige/>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        {move || (!fige.get()).then(|| view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(j) = jours.get_untracked().trim().parse::<i32>() else {
                    erreur.set(Some("Le délai est un nombre de jours, de 1 à 180.".into()));
                    return;
                };
                let Ok(r) = rejetes.get_untracked().trim().parse::<i32>() else {
                    erreur.set(Some("La conservation des rejetés est un nombre de jours, de 0 à 180.".into()));
                    return;
                };
                erreur.set(None);
                let a = adresse.get_untracked().trim().to_string();
                let corps = ReglageReception {
                    adresse: (!a.is_empty()).then_some(a),
                    actif: actif.get_untracked(),
                    contacts_fournisseurs: contacts.get_untracked(),
                    jours_quarantaine: j,
                    lecture_scans: scans.get_untracked(),
                    lecteur_disponible: false,
                    jours_conservation_rejetes: r,
                    adresse_attribuee: String::new(),
                    adresse_provisoire: false,
                };
                ecriture.lancer(async move {
                    session::client().pie_regler(&corps).await?;
                    Ok("Réglages enregistrés.".to_string())
                });
            })>"Enregistrer les réglages"</Bouton>
        })}
    }
}
