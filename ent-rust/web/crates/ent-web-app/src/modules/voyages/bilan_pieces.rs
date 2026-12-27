//! Pièces du bilan pédagogique : dépôt (avec la déclaration « aucun élève identifiable » ou le marquage des élèves visibles),
//! liste, lecture, retrait avant la clôture. Droit à l'image, plafonds et état de la sortie : serveur ; une pièce dont le
//! droit à l'image n'est plus valable est listée mais jamais servie.

use base64::Engine as _;
use ent_types::voyages::{ParticipantDto, SortieDetailDto};
use ent_web_api::{ApiError, BilanPiecesDto};
use ent_web_ui::{Alerte, Bouton, Case, Confirmation, Niveau, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::achats::{lire_fichier, telecharger};
use super::modele_bilan_pieces::{
    composer_depot, mime_statique, nom_telechargement, phrase_nombre, phrase_piece,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PiecesBilan(d: SortieDetailDto) -> impl IntoView {
    let id = d.sortie.id;
    let visible = matches!(d.sortie.etat.as_str(), "rentree" | "close")
        && (d.acces.porteur || d.acces.valider);
    visible.then(move || {
        let liste = LocalResource::new(move || async move { session::client().voyage_bilan_pieces(id).await });
        let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
        view! {
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des pièces du bilan…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(p)) => view! {
                    <section aria-labelledby="voy-bilan-pieces">
                        <h2 id="voy-bilan-pieces" class="vs-section-titre">"Pièces du bilan pédagogique"</h2>
                        <RetourEcriture ecriture=ecriture/>
                        <ContenuPieces id=id p=p ecriture=ecriture/>
                    </section>
                }.into_any(),
            }}
        }
    })
}

#[component]
fn ContenuPieces(id: Uuid, p: BilanPiecesDto, ecriture: Ecriture) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let peut_deposer = p.peut_deposer;
    let phrase = phrase_nombre(p.pieces.len());
    view! {
        <p>{phrase}</p>
        {(!p.pieces.is_empty()).then(|| view! {
            <ul class="voy-liste voy-liste--simple">
                {p.pieces.iter().map(|x| {
                    let (pid, montrable, mime) = (x.id, x.montrable, mime_statique(&x.mime));
                    let nom = x.nom.clone();
                    let fichier = nom_telechargement(&x.nom);
                    let retrait = RwSignal::new(false);
                    let (a1, a2) = (format!("Télécharger {nom}"), format!("Retirer {nom}"));
                    view! {
                        <li class="voy-ligne">
                            <span>{phrase_piece(x)}</span>
                            {montrable.then(|| view! {
                                <Bouton variante=Variante::Secondaire libelle_accessible=a1
                                    on_click=Callback::new(move |_| {
                                        let f = fichier.clone();
                                        telecharger(f, mime, erreur, async move { session::client().voyage_bilan_piece_lire(id, pid).await })
                                    })>"Télécharger"</Bouton>
                            })}
                            {peut_deposer.then(|| view! {
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=a2
                                    on_click=Callback::new(move |_| retrait.set(true))>"Retirer…"</Bouton>
                            })}
                            <Confirmation ouvert=retrait id=format!("voy-bp-retrait-{pid}") titre="Retirer cette pièce du bilan"
                                message="Le fichier est détruit et le marquage des élèves effacé. Seuls la date et l'auteur du retrait restent au journal."
                                libelle_confirmer="Retirer la pièce" libelle_annuler="Retour" danger=true
                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().voyage_bilan_piece_retirer(id, pid).await?;
                                    Ok("Pièce retirée du bilan.".to_string())
                                }))/>
                        </li>
                    }
                }).collect_view()}
            </ul>
        })}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {if peut_deposer {
            view! { <Depot id=id ecriture=ecriture/> }.into_any()
        } else {
            view! { <p class="texte-attenue">"Le dépôt de pièces n'est plus ouvert (la sortie est close ou vous n'avez pas le droit de déposer)."</p> }.into_any()
        }}
    }
}

/// Dépôt : fichier, puis déclaration obligatoire (élèves marqués sur une image, ou « aucun élève identifiable »).
#[component]
fn Depot(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let participants =
        LocalResource::new(move || async move { session::client().voyage_participants(id).await });
    let aucun = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3 class="vs-section-titre">"Joindre une pièce"</h3>
        <p class="texte-attenue">"PDF, PNG, JPEG ou WebP, 8 Mo au plus, 12 pièces au plus. Les informations de localisation des images sont retirées avant le stockage."</p>
        {move || match participants.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des élèves…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| participants.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let marques: Vec<(Uuid, String, RwSignal<bool>)> = l
                    .into_iter()
                    .filter(|p: &ParticipantDto| !matches!(p.etat.as_str(), "desiste" | "retire"))
                    .map(|p| (p.eleve_id, format!("{} {}", p.prenom, p.nom), RwSignal::new(false)))
                    .collect();
                let cases = marques.iter().map(|(e, n, s)| view! { <Case id=format!("voy-bp-eleve-{e}") libelle=n.clone() coche=*s/> }).collect_view();
                let marques = StoredValue::new(marques);
                view! {
                    <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
                        ev.prevent_default();
                        let cochees: Vec<Uuid> = marques.with_value(|v| v.iter().filter(|(_, _, s)| s.get_untracked()).map(|(e, _, _)| *e).collect());
                        let sans = aucun.get_untracked();
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let Some((nom, octets)) = lire_fichier(champ).await.map_err(ApiError::Decodage)? else {
                                return Ok("Choisissez d'abord un fichier.".to_string());
                            };
                            let eleves = composer_depot(&nom, octets.len(), &cochees, sans).map_err(ApiError::Decodage)?;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(octets);
                            session::client().voyage_bilan_piece_deposer(id, &nom, &b64, &eleves, sans).await?;
                            Ok("Pièce jointe au bilan.".to_string())
                        });
                    }>
                        <label for="voy-bp-fichier">"Fichier"</label>
                        <input id="voy-bp-fichier" node_ref=champ type="file" accept="application/pdf,image/png,image/jpeg,image/webp"/>
                        <fieldset class="ui-champ">
                            <legend class="ui-champ__libelle">"Élèves visibles ou concernés"</legend>
                            <Case id="voy-bp-aucun" libelle="Aucun élève identifiable (PDF : aucune donnée d'élève)" coche=aucun/>
                            <p class="texte-attenue">"Sur une image, cochez à la place les élèves visibles : tous doivent avoir un droit à l'image effectif, vérifié au dépôt et à chaque lecture. « Aucun élève identifiable » exclut le marquage."</p>
                            {cases}
                        </fieldset>
                        <Bouton soumettre=true en_cours=ecriture.en_cours>"Joindre la pièce"</Bouton>
                    </form>
                }.into_any()
            }
        }}
    }
}
