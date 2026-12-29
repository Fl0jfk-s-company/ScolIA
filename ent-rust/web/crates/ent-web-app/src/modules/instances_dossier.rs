//! Socle 46, lot DEM5 : le dossier d'une séance (documents joints), le secrétaire, les arrivées et départs et
//! l'amendement d'un projet. Le serveur juge tout ; l'écran ne fait que proposer.

use base64::Engine;
use ent_web_api::{ApiError, ElectionDetail, PieceSeance, SeanceDetail};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Selection, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::modules::cahier::fichiers::ouvrir_adresse;
use crate::modules::evaluations_cohabitation::fichiers::lire_fichiers;
use crate::modules::instances::date_saisie;
use crate::modules::instances_l28::poster;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Lit le premier fichier choisi ; `None` si le champ est vide.
async fn fichier_choisi(
    champ: Option<web_sys::HtmlInputElement>,
) -> Result<Option<(String, String)>, ApiError> {
    let Some(champ) = champ else { return Ok(None) };
    match lire_fichiers(&champ).await.into_iter().next() {
        None => Ok(None),
        Some(Ok((nom, octets))) => Ok(Some((
            nom,
            base64::engine::general_purpose::STANDARD.encode(octets),
        ))),
        Some(Err((nom, raison))) => Err(ApiError::Invalide(format!("{nom} : {raison}"))),
    }
}

fn lire(ecr: Ecriture, piece: Uuid) {
    ecr.lancer(async move {
        let lien = session::client().seance_piece_lien(piece).await?;
        ouvrir_adresse(&session::client().adresse_signee(&lien.url)).map_err(ApiError::Invalide)?;
        Ok("Document ouvert : le lien expire au bout d'une minute.".to_string())
    });
}

/// Documents d'une séance pour un membre : lecture seule (le serveur retire ce qu'il ne doit pas voir).
#[component]
pub fn LecturePieces(pieces: Vec<PieceSeance>, ecr: Ecriture) -> impl IntoView {
    (!pieces.is_empty()).then(|| view! {
        <ul>
            {pieces.into_iter().map(|p| {
                let id = p.id;
                view! {
                    <li>{p.intitule.clone()}" "
                        <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=format!("Lire : {}", p.intitule) on_click=Callback::new(move |_| lire(ecr, id))>"Lire"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    })
}

#[component]
pub fn Dossier(d: SeanceDetail, ecr: Ecriture) -> impl IntoView {
    let seance = d.seance.id;
    let preparable = d.seance.etat == "preparation" || d.seance.etat == "convoquee";
    let intitule = RwSignal::new(String::new());
    let nominative = RwSignal::new(false);
    let champ = NodeRef::<leptos::html::Input>::new();
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (titre, nom) = (intitule.get_untracked(), nominative.get_untracked());
        let entree = champ.get_untracked();
        ecr.lancer(async move {
            let mut corps = json!({ "intitule": titre, "nominative": nom });
            if let Some((fichier, contenu)) = fichier_choisi(entree).await? {
                corps["nom_fichier"] = Value::String(fichier);
                corps["contenu_base64"] = Value::String(contenu);
            }
            session::client()
                .post_json(&format!("/seances/{seance}/pieces"), corps)
                .await?;
            Ok("Document ajouté au dossier.".to_string())
        });
    };
    view! {
        <section class="fgc-section" aria-label="Documents de séance">
            <h2 class="vs-section-titre">"Documents de séance"</h2>
            {(d.pieces.is_empty()).then(|| view! { <p>"Aucun document joint."</p> })}
            <ul class="jvs-liste">
                {d.pieces.into_iter().map(|p| view! { <LignePiece piece=p preparable=preparable ecr=ecr/> }).collect_view()}
            </ul>
            {preparable.then(|| view! {
                <details>
                    <summary>"Ajouter un document"</summary>
                    <form class="fgc-formulaire" on:submit=ajouter novalidate=true>
                        <ChampTexte id="pc-intitule" libelle="Intitulé" valeur=intitule requis=true/>
                        <Case id="pc-nominative" libelle="Contient des informations sur des personnes (jamais remis à un élève)" coche=nominative/>
                        <label class="ui-champ__libelle" for="pc-fichier">"Fichier (facultatif : sans lui, la convocation attendra)"</label>
                        <input id="pc-fichier" class="ui-champ__controle" type="file" accept=".pdf,.jpg,.jpeg,.png,.docx,.xlsx,.odt,.ods" node_ref=champ/>
                        <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Ajouter"</Bouton></div>
                    </form>
                </details>
            })}
        </section>
    }
}

#[component]
fn LignePiece(piece: PieceSeance, preparable: bool, ecr: Ecriture) -> impl IntoView {
    let id = piece.id;
    let champ = NodeRef::<leptos::html::Input>::new();
    let deposer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let entree = champ.get_untracked();
        ecr.lancer(async move {
            let Some((fichier, contenu)) = fichier_choisi(entree).await? else {
                return Err(ApiError::Invalide("choisissez un fichier".to_string()));
            };
            session::client()
                .post_json(
                    &format!("/seances/pieces/{id}/fichier"),
                    json!({ "nom_fichier": fichier, "contenu_base64": contenu }),
                )
                .await?;
            Ok("Fichier déposé.".to_string())
        });
    };
    view! {
        <li class="pile carte">
            <p>
                <strong>{piece.intitule.clone()}</strong>" "
                {piece.nominative.then(|| view! { <Badge libelle="Nominatif" ton=TonEtat::Neutre/> })}" "
                {(!piece.fournie).then(|| view! { <Badge libelle="Fichier manquant" ton=TonEtat::Info/> })}
            </p>
            <div class="fgc-actions">
                {piece.fournie.then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=format!("Lire : {}", piece.intitule) on_click=Callback::new(move |_| lire(ecr, id))>"Lire"</Bouton>
                })}
                {preparable.then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=format!("Retirer : {}", piece.intitule)
                        on_click=Callback::new(move |_| poster(ecr, format!("/seances/pieces/{id}/retrait"), json!({}), "Document retiré."))>"Retirer"</Bouton>
                })}
            </div>
            {(preparable && !piece.fournie).then(|| view! {
                <form class="fgc-formulaire" on:submit=deposer novalidate=true>
                    <label class="ui-champ__libelle" for=format!("pcf-{id}")>"Fichier"</label>
                    <input id=format!("pcf-{id}") class="ui-champ__controle" type="file" accept=".pdf,.jpg,.jpeg,.png,.docx,.xlsx,.odt,.ods" node_ref=champ/>
                    <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Déposer"</Bouton></div>
                </form>
            })}
        </li>
    }
}

#[component]
pub fn Secretaire(d: SeanceDetail, ecr: Ecriture) -> impl IntoView {
    let seance = d.seance.id;
    let approuve = d.seance.pv_etat == "approuve";
    let actuel = d.secretaire_mandat_id.and_then(|i| {
        d.membres
            .iter()
            .find(|m| m.mandat_id == i)
            .map(|m| m.nom.clone())
    });
    let choix = RwSignal::new(
        d.secretaire_mandat_id
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let mut options = vec![(String::new(), "Personne".to_string())];
    options.extend(
        d.membres
            .iter()
            .map(|m| (m.mandat_id.to_string(), m.nom.clone())),
    );
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = choix.get_untracked().parse::<Uuid>().ok();
        poster(
            ecr,
            format!("/seances/{seance}/secretaire"),
            json!({ "mandat_id": m }),
            "Secrétaire enregistré.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Secrétaire de séance">
            <h2 class="vs-section-titre">"Secrétaire de séance"</h2>
            {if approuve || d.membres.is_empty() {
                view! { <p>{actuel.unwrap_or_else(|| "Non désigné".to_string())}</p> }.into_any()
            } else {
                view! {
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        <Selection id="se-secretaire" libelle="Secrétaire" valeur=choix options=options/>
                        <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Enregistrer"</Bouton></div>
                    </form>
                }.into_any()
            }}
        </section>
    }
}

/// Arrivées et départs pendant la séance : le quorum et les voix suivent.
#[component]
pub fn Mouvements(d: SeanceDetail, ecr: Ecriture) -> impl IntoView {
    let seance = d.seance.id;
    view! {
        <section class="fgc-section" aria-label="Arrivées et départs">
            <h2 class="vs-section-titre">"Arrivées et départs"</h2>
            <ul class="jvs-liste">
                {d.membres.into_iter().map(|m| {
                    let present = m.statut.as_deref() == Some("present") && m.parti_a.is_none();
                    let mandat = m.mandat_id;
                    let heures = [m.arrive_a.map(|h| format!("arrivée à {h}")), m.parti_a.map(|h| format!("départ à {h}"))]
                        .into_iter().flatten().collect::<Vec<_>>().join(", ");
                    let libelle = if present { "Noter le départ" } else { "Noter l'arrivée" };
                    view! {
                        <li class="pile carte">
                            <p>{m.nom.clone()}{(!heures.is_empty()).then(|| format!(" ({heures})"))}</p>
                            <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=format!("{libelle} : {}", m.nom)
                                on_click=Callback::new(move |_| poster(ecr, format!("/seances/{seance}/mouvements"), json!({ "mandat_id": mandat, "depart": present }), "Enregistré."))>{libelle}</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
pub fn Amendement(point: Uuid, depart: String, ecr: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(depart);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/seances/points/{point}/amendement"),
            json!({ "texte": texte.get_untracked() }),
            "Texte amendé : c'est lui qui sera voté.",
        );
    };
    view! {
        <details>
            <summary>"Amender le projet"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ZoneTexte id=format!("am-{point}") libelle="Texte soumis au vote" valeur=texte/>
                <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Enregistrer l'amendement"</Bouton></div>
            </form>
        </details>
    }
}

/// Incidents, report et rappel d'un scrutin au conseil d'administration.
#[component]
pub fn VieScrutin(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.election.id;
    let etat = d.election.etat.clone();
    let ouverte = !["ouverte", "proclamee", "annulee"].contains(&etat.as_str());
    let reportable = ["ouverte", "liste_figee", "candidatures_arretees"].contains(&etat.as_str());
    let incident = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let consigner = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/elections-ca/{id}/incidents"),
            json!({ "texte": incident.get_untracked() }),
            "Incident consigné au procès-verbal.",
        );
    };
    let reporter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(date) = date_saisie(&jour.get_untracked()) else {
            return erreur.set(Some("Date au format AAAA-MM-JJ.".into()));
        };
        erreur.set(None);
        poster(
            ecr,
            format!("/elections-ca/{id}/report"),
            json!({ "date_scrutin": date, "motif": motif.get_untracked() }),
            "Scrutin reporté, électeurs prévenus.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Vie du scrutin">
            <h2 class="vs-section-titre">"Incidents, rappels et report"</h2>
            <ul class="jvs-liste">
                {d.journal.into_iter().map(|x| view! { <li>{format!("{} : {}", x.saisi_le.format("%d/%m/%Y"), x.texte)}</li> }).collect_view()}
            </ul>
            {(etat == "candidatures_arretees").then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                        on_click=Callback::new(move |_| poster(ecr, format!("/elections-ca/{id}/rappel"), json!({}), "Rappel envoyé aux électeurs qui n'ont pas voté."))>"Rappeler le vote aux retardataires"</Bouton>
                </div>
            })}
            {ouverte.then(|| view! {
                <details>
                    <summary>"Consigner un incident"</summary>
                    <form class="fgc-formulaire" on:submit=consigner novalidate=true>
                        <ZoneTexte id="el-incident" libelle="Ce qui s'est passé" valeur=incident/>
                        <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Consigner"</Bouton></div>
                    </form>
                </details>
            })}
            {reportable.then(|| view! {
                <details>
                    <summary>"Reporter le scrutin"</summary>
                    <form class="fgc-formulaire" on:submit=reporter novalidate=true>
                        <ChampTexte id="el-report-date" libelle="Nouvelle date" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                        <ChampTexte id="el-report-motif" libelle="Motif" valeur=motif requis=true/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Reporter et prévenir les électeurs"</Bouton></div>
                    </form>
                </details>
            })}
        </section>
    }
}

#[component]
pub fn PvDelegues(scrutin: Uuid) -> impl IntoView {
    let voir = RwSignal::new(false);
    let pv = LocalResource::new(move || {
        let v = voir.get();
        async move {
            if v {
                session::client().scrutin_pv(scrutin).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <Case id="voir-pv-delegues" libelle="Afficher le procès-verbal à imprimer et signer" coche=voir/>
        {move || match pv.get() {
            Some(Ok(Some(p))) => view! { <pre class="inst-texte">{p.texte}</pre> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pv.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}
