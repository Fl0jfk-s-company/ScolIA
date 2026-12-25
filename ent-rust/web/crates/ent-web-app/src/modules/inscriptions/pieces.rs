//! Contrôle des pièces d'un dossier et accords des responsables (socle 3, lots I3 et I4 ; `03_INSCRIPTIONS.md` §6, §7).
//!
//! [`PanneauPieces`] affiche les pièces attendues (règles de la campagne, fichier reçu, conseil du serveur) et permet de
//! les accepter, refuser ou dispenser, chaque refus et chaque dispense étant motivé. [`PanneauAccords`] affiche l'accord
//! de chaque responsable et les gestes du secrétariat : relancer, consigner un accord papier ou un désaccord, dispenser,
//! lever un désaccord. Le serveur décide (droits, règle d'accord, pièces justificatives) et son refus est affiché tel quel.
//! Le dépôt et la lecture des fichiers ne sont pas dans ces écrans.

use ent_web_api::types_inscriptions_pieces::{AccordDto, AccordsDossierDto, PieceAttendueDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_pieces::{
    a_confirmer, controlable, corps_controle, corps_desaccord, corps_dispense, corps_levee,
    corps_papier, dispensable, libelle_moyen, libelle_piece, libelle_reponse_accord,
    phrase_accords, phrase_pieces, pieces_justificatives, relancable, ton_accord, ton_piece,
    MOTIFS_REFUS,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PanneauPieces(dossier_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let pieces = LocalResource::new(move || async move {
        session::client()
            .inscription_pieces_attendues(dossier_id)
            .await
    });
    let apres = Callback::new(move |_| {
        pieces.refetch();
        recharger.run(());
    });
    view! {
        <section class="pile carte" aria-labelledby="ins-pieces-attendues">
            <h4 id="ins-pieces-attendues">"Contrôle des pièces"</h4>
            {move || match pieces.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des pièces attendues…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pieces.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune pièce attendue" message="La campagne n'exige aucune pièce pour ce dossier."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <p>{phrase_pieces(&l)}</p>
                    <ul class="pile" aria-label="Pièces attendues">
                        {l.into_iter().map(|p| view! { <LignePiece p=p dossier_id=dossier_id apres=apres/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LignePiece(p: PieceAttendueDto, dossier_id: Uuid, apres: Callback<()>) -> impl IntoView {
    let code = StoredValue::new(p.code.clone());
    let motif = RwSignal::new(String::new());
    let validite = RwSignal::new(String::new());
    let motif_refus = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(apres);
    let a_controler = controlable(&p);
    let a_dispenser = dispensable(&p);
    let geste = move |decision: &'static str| {
        Callback::new(move |_| {
            let (saisi, note) = if decision == "refuser" {
                (motif_refus.get_untracked(), commentaire.get_untracked())
            } else {
                (motif.get_untracked(), String::new())
            };
            let corps = match corps_controle(decision, &saisi, &note, &validite.get_untracked()) {
                Ok(c) => c,
                Err(m) => {
                    ecriture.erreur.set(Some(m));
                    return;
                }
            };
            let c = code.get_value();
            ecriture.lancer(async move {
                session::client()
                    .inscription_controler_piece(dossier_id, &c, &corps)
                    .await
                    .map(|_| match decision {
                        "accepter" => "Pièce acceptée.".to_string(),
                        "refuser" => {
                            "Pièce refusée : la famille est prévenue du motif.".to_string()
                        }
                        _ => "Pièce dispensée.".to_string(),
                    })
            });
        })
    };
    view! {
        <li class="pile">
            <p>
                <strong>{p.libelle.clone()}{p.bloquante.then_some(" (bloquante)")}</strong>" · "
                <Badge libelle=libelle_piece(&p.statut) ton=ton_piece(&p.statut)/>
                {p.nb_pages.map(|n| format!(" · {n} page(s)"))}
            </p>
            {p.consigne.clone().map(|c| view! { <p class="texte-attenue">{c}</p> })}
            {p.motif_refus.clone().map(|m| view! { <p>"Motif du refus : "{m}</p> })}
            {p.dispense_motif.clone().map(|m| view! { <p>"Motif de la dispense : "{m}</p> })}
            {(!p.conseil.is_empty()).then(|| view! { <p class="texte-attenue">{p.conseil.clone()}</p> })}
            <RetourEcriture ecriture=ecriture/>
            {(a_controler || a_dispenser).then(|| {
                let id = code.get_value();
                view! {
                    {a_controler.then(|| view! {
                        <Selection id=format!("ins-piece-refus-{id}") libelle="Motif du refus".to_string() valeur=motif_refus
                            options=std::iter::once((String::new(), "Choisir…".to_string()))
                                .chain(MOTIFS_REFUS.iter().map(|(c, l)| (c.to_string(), l.to_string())))
                                .collect()/>
                        <ChampTexte id=format!("ins-piece-commentaire-{id}")
                            libelle="Commentaire du refus (obligatoire pour « autre »)".to_string() valeur=commentaire/>
                    })}
                    <ChampTexte id=format!("ins-piece-motif-{id}") libelle="Motif de la dispense".to_string() valeur=motif/>
                    {a_controler.then(|| view! {
                        <ChampTexte id=format!("ins-piece-valide-{id}") libelle="Valable jusqu'au (facultatif)".to_string()
                            valeur=validite genre="date"/>
                    })}
                    <div class="barre-actions">
                        {a_controler.then(|| view! {
                            <Bouton taille=Taille::Compacte variante=Variante::Secondaire
                                en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=geste("accepter")>"Accepter"</Bouton>
                            <Bouton taille=Taille::Compacte variante=Variante::Discret
                                en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=geste("refuser")>"Refuser"</Bouton>
                        })}
                        {a_dispenser.then(|| view! {
                            <Bouton taille=Taille::Compacte variante=Variante::Discret
                                en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=geste("dispenser")>"Dispenser"</Bouton>
                        })}
                    </div>
                }
            })}
        </li>
    }
}

// ───────────────────────────── Accords des responsables ─────────────────────────────

#[component]
pub fn PanneauAccords(dossier_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let accords = LocalResource::new(move || async move {
        session::client().inscription_accords(dossier_id).await
    });
    // Une pièce déjà acceptée au dossier (acte de naissance, livret de famille) peut appuyer une dispense.
    let pieces = LocalResource::new(move || async move {
        session::client()
            .inscription_pieces_attendues(dossier_id)
            .await
    });
    let justificatifs = Signal::derive(move || {
        pieces_justificatives(&pieces.get().and_then(Result::ok).unwrap_or_default())
    });
    let apres = Callback::new(move |_| {
        accords.refetch();
        pieces.refetch();
        recharger.run(());
    });
    view! {
        <section class="pile carte" aria-labelledby="ins-accords">
            <h4 id="ins-accords">"Accords des responsables"</h4>
            {move || match accords.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des accords…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accords.refetch())/>
                }.into_any(),
                Some(Ok(a)) => view! { <ContenuAccords a=a dossier_id=dossier_id justificatifs=justificatifs apres=apres/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuAccords(
    a: AccordsDossierDto,
    dossier_id: Uuid,
    justificatifs: Signal<Vec<(String, String)>>,
    apres: Callback<()>,
) -> impl IntoView {
    let niveau = if a.bloque_desaccord {
        Niveau::Erreur
    } else if a.complet {
        Niveau::Succes
    } else {
        Niveau::Info
    };
    let ecriture = Ecriture::nouveau(apres);
    let relancer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .inscription_demander_accords(dossier_id, Vec::new())
                .await
                .map(|n| format!("{n} demande(s) d'accord envoyée(s)."))
        });
    };
    view! {
        <p class="texte-attenue">{a.objet.clone()}" — règle : "{a.regle.clone()}</p>
        <Alerte niveau=niveau titre=phrase_accords(&a)/>
        <RetourEcriture ecriture=ecriture/>
        <ul class="pile" aria-label="Accord de chaque responsable">
            {a.accords.into_iter().map(|x| view! { <LigneAccord x=x dossier_id=dossier_id justificatifs=justificatifs apres=apres/> }).collect_view()}
        </ul>
        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(relancer)>"Relancer les responsables sans réponse"</Bouton>
    }
}

#[component]
fn LigneAccord(
    x: AccordDto,
    dossier_id: Uuid,
    justificatifs: Signal<Vec<(String, String)>>,
    apres: Callback<()>,
) -> impl IntoView {
    let confirmation = a_confirmer(&x);
    let titulaire = !x.sans_autorite;
    let rang = x.rang;
    let motif = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let issue = RwSignal::new("accord_ecrit".to_string());
    let ecriture = Ecriture::nouveau(apres);
    let refuse = x.reponse == "refuse";
    let sans_reponse = relancable(&x);
    let papier = move |reponse: &'static str| {
        Callback::new(
            move |_| match corps_papier(rang, reponse, &piece.get_untracked()) {
                Ok(b) => ecriture.lancer(async move {
                    session::client()
                        .inscription_accord_papier(dossier_id, &b)
                        .await
                        .map(|_| "Réponse papier consignée.".to_string())
                }),
                Err(m) => ecriture.erreur.set(Some(m)),
            },
        )
    };
    let desaccord = Callback::new(
        move |_| match corps_desaccord(rang, &motif.get_untracked()) {
            Ok(b) => ecriture.lancer(async move {
                session::client()
                    .inscription_desaccord(dossier_id, &b)
                    .await
                    .map(|_| "Désaccord consigné.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        },
    );
    let dispenser = Callback::new(move |_| {
        match corps_dispense(rang, &motif.get_untracked(), &piece.get_untracked()) {
            Ok(b) => ecriture.lancer(async move {
                session::client()
                    .inscription_dispenser_accord(dossier_id, &b)
                    .await
                    .map(|_| "Dispense enregistrée.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    });
    let lever = Callback::new(move |_| {
        match corps_levee(
            rang,
            &issue.get_untracked(),
            &piece.get_untracked(),
            &motif.get_untracked(),
        ) {
            Ok(b) => ecriture.lancer(async move {
                session::client()
                    .inscription_lever_desaccord(dossier_id, &b)
                    .await
                    .map(|_| "Désaccord levé.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    });
    view! {
        <li class="pile">
            <p>
                <strong>{format!("Responsable {rang} — {}", x.nom)}</strong>" · "
                <Badge libelle=libelle_reponse_accord(&x.reponse) ton=ton_accord(&x.reponse)/>
                {x.repondu_le.map(|d| format!(" · {}", date_heure_paris(d)))}
                {(!libelle_moyen(x.moyen.as_deref()).is_empty()).then(|| format!(" · {}", libelle_moyen(x.moyen.as_deref())))}
                {x.demande_en_cours.then_some(" · demande envoyée, réponse attendue")}
                {confirmation.then_some(" · déclaré sans autorité parentale, à confirmer avec une pièce")}
            </p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id=format!("ins-acc-motif-{rang}") libelle="Motif (désaccord, dispense ou levée)".to_string() valeur=motif/>
            {move || view! {
                <Selection id=format!("ins-acc-piece-{rang}") libelle="Pièce justificative".to_string() valeur=piece
                    options=justificatifs.get()/>
            }}
            {refuse.then(|| view! {
                <Selection id=format!("ins-acc-issue-{rang}") libelle="Issue du désaccord".to_string() valeur=issue
                    options=vec![
                        ("accord_ecrit".to_string(), "Accord écrit obtenu".to_string()),
                        ("decision_justice".to_string(), "Décision de justice".to_string()),
                    ]/>
                <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=lever>"Lever le désaccord"</Bouton>
            })}
            {sans_reponse.then(|| view! {
                <div class="barre-actions">
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire
                        en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=papier("donne")>"Accord reçu sur papier"</Bouton>
                    {titulaire.then(|| view! {
                        <Bouton taille=Taille::Compacte variante=Variante::Discret
                            en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=desaccord>"Consigner un désaccord"</Bouton>
                    })}
                    <Bouton taille=Taille::Compacte variante=Variante::Discret
                        en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=dispenser>"Dispenser (direction)"</Bouton>
                </div>
            })}
        </li>
    }
}
