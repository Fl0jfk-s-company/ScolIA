//! Socle 46, lot DEM5 : le dossier d'une séance (documents joints), le secrétaire, les arrivées et départs et
//! l'amendement d'un projet. Le serveur juge tout ; l'écran ne fait que proposer.

use base64::Engine;
use ent_web_api::{ApiError, ElectionDetail, PieceSeance, SeanceDetail};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Selection, Squelette, Taille, TonEtat, Variante, ZoneTexte,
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
                    &format!("/seances/pieces/{id}/depot"),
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

/// Vote sur papier : accords des candidats, remplacement, matériel à imprimer, envoi, plis et dépôt des résultats.
#[component]
pub fn MaterielScrutin(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.election.id;
    let etat = d.election.etat.clone();
    let modifiable = ["liste_figee", "candidatures_arretees"].contains(&etat.as_str());
    let en_vote = etat == "candidatures_arretees";
    let envoye = d.journal.iter().any(|x| x.nature == "materiel");
    let depose = d.journal.iter().any(|x| x.nature == "depot");
    let candidats: Vec<(Uuid, Uuid, String, bool)> = d
        .listes
        .iter()
        .filter(|l| l.etat != "retiree" && l.etat != "irrecevable")
        .flat_map(|l| {
            l.candidats.iter().map(move |c| {
                let nom = format!("{} ({}, rang {})", c.nom, l.libelle, c.rang);
                (l.id, c.personne_id, nom, c.accord_le.is_some())
            })
        })
        .collect();
    view! {
        <section class="fgc-section" aria-label="Matériel de vote">
            <h2 class="vs-section-titre">"Matériel de vote"</h2>
            {modifiable.then(|| {
                let attente: Vec<_> = candidats.iter().filter(|c| !c.3).cloned().collect();
                view! {
                    <p>{format!("Accords de candidature manquants : {}.", attente.len())}</p>
                    <ul class="jvs-liste">{attente.into_iter().map(|(liste, personne, nom, _)| view! {
                        <li class="pile carte">
                            <p>{nom}</p>
                            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                                on_click=Callback::new(move |_| poster(ecr, format!("/elections-ca/listes/{liste}/accord"), json!({ "personne_id": personne }), "Accord enregistré."))>"Déclaration signée reçue"</Bouton>
                        </li>
                    }).collect_view()}</ul>
                    <Remplacement id=id candidats=candidats.clone() ecr=ecr/>
                }
            })}
            <Impressions id=id/>
            {(en_vote && !envoye).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                        on_click=Callback::new(move |_| poster(ecr, format!("/elections-ca/{id}/materiel"), json!({}), "Notice envoyée aux électeurs."))>"Envoyer la notice aux électeurs"</Bouton>
                </div>
            })}
            {en_vote.then(|| view! { <Plis id=id ecr=ecr/> })}
            {(etat == "proclamee" && !depose).then(|| view! { <DepotResultats id=id ecr=ecr/> })}
        </section>
    }
}

#[component]
fn Impressions(id: Uuid) -> impl IntoView {
    let voir = RwSignal::new(false);
    let materiel = LocalResource::new(move || {
        let v = voir.get();
        async move {
            if v {
                session::client().election_materiel(id).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <Case id="voir-materiel" libelle="Afficher la notice, les bulletins et les déclarations à imprimer" coche=voir/>
        {move || match materiel.get() {
            Some(Ok(Some(m))) => view! {
                <h3>"Notice aux électeurs"</h3>
                <pre class="inst-texte">{m.notice}</pre>
                <h3>"Bulletins"</h3>
                {m.bulletins.into_iter().map(|b| view! { <pre class="inst-texte">{b.texte}</pre> }).collect_view()}
                {(!m.declarations.is_empty()).then(|| view! {
                    <h3>"Déclarations à faire signer"</h3>
                    {m.declarations.into_iter().map(|t| view! { <pre class="inst-texte">{t}</pre> }).collect_view()}
                })}
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| materiel.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Remplacement(
    id: Uuid,
    candidats: Vec<(Uuid, Uuid, String, bool)>,
    ecr: Ecriture,
) -> impl IntoView {
    let electeurs =
        LocalResource::new(move || async move { session::client().election_electeurs(id).await });
    let sortant = RwSignal::new(String::new());
    let entrant = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let mut sortants = vec![(String::new(), "Choisir…".to_string())];
    sortants.extend(
        candidats
            .iter()
            .map(|(liste, personne, nom, _)| (format!("{liste}/{personne}"), nom.clone())),
    );
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let choix = sortant.get_untracked();
        let (Some((liste, personne)), Ok(nouveau)) = (
            choix.split_once('/'),
            entrant.get_untracked().parse::<Uuid>(),
        ) else {
            return erreur.set(Some(
                "Choisissez le candidat sortant et son remplaçant.".into(),
            ));
        };
        erreur.set(None);
        poster(
            ecr,
            format!("/elections-ca/listes/{liste}/remplacement"),
            json!({ "sortant": personne, "entrant": nouveau }),
            "Candidat remplacé ; son accord reste à recueillir.",
        );
    };
    view! {
        <details>
            <summary>"Remplacer un candidat (jusqu'à 8 jours francs avant le scrutin)"</summary>
            {move || match electeurs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| electeurs.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut entrants = vec![(String::new(), "Choisir…".to_string())];
                    entrants.extend(l.iter().filter(|x| !x.retire).map(|x| (x.personne_id.to_string(), x.nom.clone())));
                    view! {
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <Selection id="el-sortant" libelle="Candidat sortant" valeur=sortant options=sortants.clone()/>
                            <Selection id="el-entrant" libelle="Remplaçant" valeur=entrant options=entrants/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Remplacer"</Bouton></div>
                        </form>
                    }.into_any()
                }
            }}
        </details>
    }
}

#[component]
fn Plis(id: Uuid, ecr: Ecriture) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/elections-ca/{id}/plis"),
            json!({ "classe": classe.get_untracked() }),
            "Remise des plis tracée.",
        );
    };
    view! {
        <details>
            <summary>"Tracer la remise des plis aux élèves"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="el-plis-classe" libelle="Classe" valeur=classe requis=true/>
                <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Tracer"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn DepotResultats(id: Uuid, ecr: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(date) = date_saisie(&jour.get_untracked()) else {
            return erreur.set(Some("Date au format AAAA-MM-JJ.".into()));
        };
        erreur.set(None);
        poster(
            ecr,
            format!("/elections-ca/{id}/depot-resultats"),
            json!({ "date": date }),
            "Dépôt des résultats enregistré.",
        );
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id="el-depot" libelle="Résultats déposés à l'académie le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Déclarer le dépôt"</Bouton></div>
        </form>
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
