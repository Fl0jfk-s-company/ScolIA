//! Changement d'état civil et nom d'usage (ELV-04, ELV-05). Le changement garde l'ancienne valeur
//! dans l'historique et exige une pièce du dossier de l'élève, choisie ou déposée ici.

use base64::Engine;
use ent_web_api::NouvellePieceEleve;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, Niveau, Selection, Variante, ZoneTexte,
};
use leptos::html::Input;
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{options, SaisieIdentite};
use super::modele_identite::{
    avec_piece, motif_sensible, pieces_admissibles, pieces_du_dossier, preparer_changement,
    preparer_usage,
    SaisieChangement, SaisieUsage, MOTIFS_CHANGEMENT, MOTIFS_USAGE,
};
use crate::modules::cahier::fichiers::{lire_fichier_choisi, FichierChoisi, Lecture};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn ChangementEtatCivil(eleve: Uuid, recharger: Callback<()>) -> impl IntoView {
    let champ = || RwSignal::new(String::new());
    let (nom, prenoms, sexe, naissance, commune) = (champ(), champ(), champ(), champ(), champ());
    let (motif, texte, effet, piece) = (champ(), champ(), champ(), champ());
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let pieces = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pieces_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(recharger);
    let champ_fichier: NodeRef<Input> = NodeRef::new();
    let choisir = move |_| {
        let Some(input) = champ_fichier.get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Aucun => fichier.set(None),
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let saisie = move || SaisieChangement {
        identite: SaisieIdentite {
            nom_naissance: nom.get_untracked(),
            nom_usage: String::new(),
            prenoms: prenoms.get_untracked(),
            sexe: sexe.get_untracked(),
            date_naissance: naissance.get_untracked(),
            commune: commune.get_untracked(),
        },
        effet_du: effet.get_untracked(),
        motif_code: motif.get_untracked(),
        motif: texte.get_untracked(),
    };
    let demander = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        if let Err(m) = preparer_changement(&saisie()) {
            return erreur.set(Some(m));
        }
        if fichier.with_untracked(Option::is_none) && piece.get_untracked().is_empty() {
            return erreur.set(Some(
                "Joignez la pièce justificative (acte, jugement, livret de famille…).".into(),
            ));
        }
        ouvert.set(true);
    };
    let confirmer = Callback::new(move |_| {
        ouvert.set(false);
        let body = match preparer_changement(&saisie()) {
            Ok(b) => b,
            Err(m) => return erreur.set(Some(m)),
        };
        let nouveau = fichier.get_untracked();
        let choisie = piece.get_untracked().parse::<Uuid>().ok();
        ecriture.lancer(async move {
            let client = session::client();
            let document = match (nouveau, choisie) {
                (Some(f), _) => {
                    let depot = NouvellePieceEleve {
                        titre: format!("Justificatif d'état civil : {}", f.nom),
                        tiroir: "administratif".into(),
                        confidentialite: if motif_sensible(&body.motif_code) {
                            "restreint".into()
                        } else {
                            "standard".into()
                        },
                        mime_type: f.mime.clone(),
                        contenu_base64: base64::engine::general_purpose::STANDARD.encode(&f.octets),
                    };
                    let d = client.deposer_piece_eleve(eleve, &depot).await?;
                    // Déposée : un second essai la réutilise au lieu de la redéposer.
                    fichier.set(None);
                    if let Some(i) = champ_fichier.get_untracked() {
                        i.set_value("");
                    }
                    piece.set(d.id.to_string());
                    version.update(|v| *v += 1);
                    d.id
                }
                (None, Some(id)) => id,
                (None, None) => {
                    return Err(ent_web_api::ApiError::Invalide(
                        "pièce justificative manquante".into(),
                    ))
                }
            };
            client
                .changer_etat_civil_eleve(eleve, &avec_piece(body, document))
                .await?;
            for s in [
                nom, prenoms, sexe, naissance, commune, motif, texte, effet, piece,
            ] {
                s.set(String::new());
            }
            Ok("Changement d'état civil enregistré.".to_string())
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="g-etat-civil">
            <h2 id="g-etat-civil">"Changement d'état civil"</h2>
            <p class="texte-attenue">
                "La personne a changé à une date (adoption, jugement, changement de prénom…). Pour une simple faute, utilisez la correction ci-dessus. Ne remplissez que ce qui change."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=demander novalidate>
                <ChampTexte id="ec-nom" libelle="Nouveau nom de naissance" valeur=nom autocomplete="off"/>
                <ChampTexte id="ec-prenoms" libelle="Nouveaux prénoms (séparés par des virgules)" valeur=prenoms autocomplete="off"/>
                <Selection id="ec-sexe" libelle="Sexe à l'état civil" valeur=sexe
                    options=options("Ne pas changer", &[("F", "Féminin"), ("M", "Masculin")])/>
                <ChampTexte id="ec-naissance" libelle="Date de naissance" valeur=naissance genre="date"/>
                <ChampTexte id="ec-commune" libelle="Commune de naissance" valeur=commune autocomplete="off"/>
                <crate::noyau::adresse::SuggestionCommune commune=commune/>
                <ChampTexte id="ec-effet" libelle="Date d'effet" valeur=effet genre="date" requis=true/>
                <Selection id="ec-motif" libelle="Motif" valeur=motif options=options("Choisir…", &MOTIFS_CHANGEMENT) requis=true/>
                <ZoneTexte id="ec-precision" libelle="Précision (obligatoire pour « Autre »)" valeur=texte/>
                {move || {
                    let lues = pieces.get().and_then(Result::ok).unwrap_or_default();
                    view! {
                        <Selection id="ec-piece" libelle="Pièce déjà au dossier" valeur=piece options=pieces_admissibles(&lues)/>
                    }
                }}
                <label class="ui-champ" for="ec-fichier">
                    <span>"Ou déposer une pièce (PDF ou image)"</span>
                    <input id="ec-fichier" class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg,image/webp" node_ref=champ_fichier on:change=choisir/>
                </label>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer le changement"
                </Bouton>
            </form>
            {move || pieces.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
                <h3>"Pièces du dossier"</h3>
                <ul class="ui-liste">
                    {pieces_du_dossier(&l).into_iter().map(|(id, titre, ouvrable)| view! {
                        <LignePiece id=id titre=titre ouvrable=ouvrable/>
                    }).collect_view()}
                </ul>
            })}
            <Confirmation
                ouvert=ouvert
                id="ec-confirmer"
                titre="Enregistrer le changement d'état civil ?"
                message="Une nouvelle version de l'identité prend effet à la date indiquée, sur la fiche et les documents à venir. L'ancienne reste dans l'historique. Pour l'adoption, le changement de prénom ou de mention de sexe et la protection, la version est sensible : seules les personnes habilitées la voient."
                libelle_confirmer="Enregistrer"
                on_confirmer=confirmer
            />
        </section>
    }
}

/// Une pièce du dossier : le lien court est demandé au geste, puis ouvert dans un nouvel onglet (la saisie
/// en cours reste en place).
#[component]
fn LignePiece(id: Uuid, titre: String, ouvrable: bool) -> impl IntoView {
    let lien = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let libelle = format!("Ouvrir la pièce {titre}");
    let obtenir = Callback::new(move |_| {
        erreur.set(None);
        leptos::task::spawn_local(async move {
            let client = session::client();
            match client.lien_piece_eleve(id).await {
                Ok(l) => lien.set(Some(client.adresse_signee(&l.url))),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__titre">{titre}</span>
            {ouvrable.then(|| view! {
                <Bouton variante=Variante::Secondaire libelle_accessible=libelle on_click=obtenir>"Obtenir la pièce"</Bouton>
            })}
            {(!ouvrable).then(|| view! { <span class="texte-attenue">"Accès sur autorisation"</span> })}
            {move || lien.get().map(|u| view! {
                <a class="ui-btn ui-btn--primaire ui-btn--compact" href=u target="_blank" rel="external noopener noreferrer">
                    "Ouvrir (lien valable quelques minutes)"
                </a>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </li>
    }
}

#[component]
pub fn NomUsage(eleve: Uuid, recharger: Callback<()>) -> impl IntoView {
    let champ = || RwSignal::new(String::new());
    let (nom, prenom, effet, motif, texte) = (champ(), champ(), champ(), champ(), champ());
    let retirer_nom = RwSignal::new(false);
    let retirer_prenom = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let body = match preparer_usage(&SaisieUsage {
            nom: nom.get_untracked(),
            retirer_nom: retirer_nom.get_untracked(),
            prenom: prenom.get_untracked(),
            retirer_prenom: retirer_prenom.get_untracked(),
            effet_du: effet.get_untracked(),
            motif_code: motif.get_untracked(),
            motif: texte.get_untracked(),
        }) {
            Ok(b) => b,
            Err(m) => return erreur.set(Some(m)),
        };
        ecriture.lancer(async move {
            session::client().definir_usage_eleve(eleve, &body).await?;
            for s in [nom, prenom, effet, motif, texte] {
                s.set(String::new());
            }
            retirer_nom.set(false);
            retirer_prenom.set(false);
            Ok("Nom d'usage enregistré.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="g-usage">
            <h2 id="g-usage">"Nom et prénom d'usage"</h2>
            <p class="texte-attenue">"L'état civil ne change pas. Un champ laissé vide reste tel quel."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=enregistrer novalidate>
                <ChampTexte id="us-nom" libelle="Nom d'usage" valeur=nom autocomplete="off"/>
                <Case id="us-retirer-nom" libelle="Retirer le nom d'usage" coche=retirer_nom/>
                <ChampTexte id="us-prenom" libelle="Prénom d'usage" valeur=prenom autocomplete="off"/>
                <Case id="us-retirer-prenom" libelle="Retirer le prénom d'usage" coche=retirer_prenom/>
                <ChampTexte id="us-effet" libelle="À partir du (aujourd'hui si vide)" valeur=effet genre="date"/>
                <Selection id="us-motif" libelle="Motif" valeur=motif options=options("Non précisé", &MOTIFS_USAGE)/>
                <ZoneTexte id="us-precision" libelle="Précision (obligatoire pour « Autre »)" valeur=texte/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer le nom d'usage"
                </Bouton>
            </form>
        </section>
    }
}
