//! Pièces justificatives d'un dossier de bourse (socle 26, B1b) : le personnel dépose le scan dans le dossier de
//! l'élève (tiroir administratif, accès restreint) puis le joint au dossier de bourse.

use base64::Engine;
use ent_web_api::NouvellePieceEleve;
use ent_web_ui::{Bouton, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::modules::mandats::fichiers;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const NATURES: [(&str, &str); 6] = [
    ("avis_imposition", "Avis d'imposition"),
    ("justificatif_domicile", "Justificatif de domicile"),
    ("attestation_allocations", "Attestation d'allocations"),
    ("rib", "Relevé d'identité bancaire"),
    ("decision_precedente", "Décision de l'année précédente"),
    ("autre", "Autre pièce"),
];

fn libelle(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Autre pièce", |(_, l)| l)
}

#[component]
pub fn PiecesDossier(dossier: Uuid, eleve: Uuid, ouvert: bool) -> impl IntoView {
    let version = RwSignal::new(0_u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let visible = RwSignal::new(false);
    let pieces = LocalResource::new(move || {
        let charger = visible.get();
        version.track();
        async move {
            if !charger {
                return None;
            }
            Some(session::client().bourses_pieces(dossier).await)
        }
    });
    let nature = RwSignal::new("avis_imposition".to_string());
    let scan = RwSignal::new(None::<fichiers::Scan>);
    // Scan déjà déposé chez l'élève : un refus du rattachement ne le redépose pas.
    let depose = RwSignal::new(None::<Uuid>);
    let invalide = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let id_champ = format!("brs-piece-{dossier}");
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        scan.set(None);
        depose.set(None);
        spawn_local(async move {
            match fichiers::lire_scan(&input).await {
                Ok(s) => {
                    invalide.set(None);
                    scan.set(s);
                }
                Err(m) => {
                    input.set_value("");
                    invalide.set(Some(m));
                }
            }
        });
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(piece) = scan.get_untracked() else {
            return invalide.set(Some("Choisissez un fichier (PDF ou image).".into()));
        };
        invalide.set(None);
        let code = nature.get_untracked();
        ecriture.lancer(async move {
            let client = session::client();
            let document = match depose.get_untracked() {
                Some(d) => d,
                None => {
                    let d = client
                        .deposer_piece_eleve(
                            eleve,
                            &NouvellePieceEleve {
                                titre: format!("Bourse : {}", libelle(&code).to_lowercase()),
                                tiroir: "administratif".into(),
                                confidentialite: "restreint".into(),
                                mime_type: piece.mime.clone(),
                                contenu_base64: base64::engine::general_purpose::STANDARD
                                    .encode(&piece.octets),
                            },
                        )
                        .await?
                        .id;
                    depose.set(Some(d));
                    d
                }
            };
            client
                .bourses_joindre_piece(dossier, document, &code)
                .await?;
            scan.set(None);
            depose.set(None);
            if let Some(input) = champ.get_untracked() {
                input.set_value("");
            }
            Ok("Pièce jointe au dossier.".to_string())
        });
    };
    view! {
        <details on:toggle=move |_| visible.set(true)>
            <summary>"Pièces justificatives"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match pieces.get().flatten() {
                None => view! { <Squelette lignes=1 libelle="Chargement des pièces…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pieces.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let l: Vec<_> = l.into_iter().filter(|p| !p.retiree).collect();
                    if l.is_empty() {
                        view! { <p class="texte-attenue">"Aucune pièce jointe."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="pile">
                                {l.into_iter().map(|p| {
                                    let id = p.id;
                                    view! {
                                        <li>
                                            {p.nature_libelle}
                                            {ouvert.then(|| view! {
                                                " "
                                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().bourses_retirer_piece(id).await?;
                                                        Ok("Pièce retirée du dossier.".to_string())
                                                    });
                                                })>"Retirer"</Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
            {ouvert.then(|| view! {
                <form class="pile" on:submit=envoyer novalidate>
                    <Selection
                        id=format!("brs-nature-{dossier}")
                        libelle="Nature de la pièce"
                        options=NATURES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()
                        valeur=nature
                    />
                    <label class="ui-champ__libelle" for=id_champ.clone()>"Fichier (PDF ou image, 10 Mo au plus)"</label>
                    <input id=id_champ.clone() class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg,image/webp" node_ref=champ on:change=choisir/>
                    {move || invalide.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Joindre la pièce"</Bouton>
                </form>
            })}
        </details>
    }
}
