//! Fil du voyage : l'équipe publie des nouvelles et des photos, les familles les lisent. Le serveur ne montre
//! aux familles que les photos dont le consentement de chaque élève visible le permet.

use base64::Engine as _;
use ent_web_api::{ApiError, NouvellePublication, PhotoFilDto, PublicationFilDto};
use ent_web_ui::{Bouton, Case, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::absences_personnels::fichiers::{lire_piece_choisie, Lecture, PieceChoisie};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

fn intitule(p: &PublicationFilDto) -> &'static str {
    match (p.type_.as_str(), p.nature_point.as_deref()) {
        ("point_de_situation", Some("depart")) => "Départ",
        ("point_de_situation", Some("arrivee")) => "Arrivée",
        ("point_de_situation", Some("changement_programme")) => "Changement de programme",
        _ => "Message",
    }
}

#[component]
fn Photo(sortie: Uuid, photo: PhotoFilDto) -> impl IntoView {
    let pid = photo.id;
    let l =
        LocalResource::new(
            move || async move { session::client().voyage_fil_photo(sortie, pid).await },
        );
    let nom = StoredValue::new(photo.nom);
    view! {
        {move || l.get().map(|r| match r {
            Ok(octets) => {
                let n = nom.get_value();
                let type_ = if n.to_ascii_lowercase().ends_with(".png") { "png" } else { "jpeg" };
                let src = format!("data:image/{type_};base64,{}", base64::engine::general_purpose::STANDARD.encode(octets));
                view! { <img class="voy-fil__photo" src=src alt=format!("Photo du voyage : {n}")/> }.into_any()
            }
            Err(_) => view! { <p class="texte-attenue">"Photo indisponible."</p> }.into_any(),
        })}
    }
}

#[component]
fn Publication(sortie: Uuid, p: PublicationFilDto) -> impl IntoView {
    let titre = format!(
        "{} · {}",
        intitule(&p),
        a_paris(p.publiee_le).format("%d/%m %H:%M")
    );
    let masquees = p.photos_masquees.unwrap_or(0);
    view! {
        <p><strong>{titre}</strong>{(p.retiree == Some(true)).then_some(" · retirée")}</p>
        {(!p.texte.is_empty()).then(|| view! { <p>{p.texte.clone()}</p> })}
        {p.photos.into_iter().map(|ph| view! { <Photo sortie=sortie photo=ph/> }).collect_view()}
        {(masquees > 0).then(|| view! {
            <p class="texte-attenue">{format!("{masquees} photo(s) non montrée(s) aux familles, faute de consentement.")}</p>
        })}
    }
}

/// Fil lu par une famille (rien tant que l'équipe n'a pas publié).
#[component]
pub(super) fn FilFamille(sortie: Uuid) -> impl IntoView {
    let l = LocalResource::new(|| async { session::client().voyage_fil_famille().await });
    view! {
        {move || l.get().and_then(Result::ok)
            .and_then(|v| v.into_iter().find(|f| f.sortie_id == sortie))
            .filter(|f| !f.publications.is_empty())
            .map(|f| view! {
                <section aria-labelledby="voy-fil-famille">
                    <h2 id="voy-fil-famille" class="vs-section-titre">"Nouvelles du voyage"</h2>
                    <ul class="voy-liste voy-liste--simple">
                        {f.publications.into_iter().map(|p| view! {
                            <li><Publication sortie=sortie p=p/></li>
                        }).collect_view()}
                    </ul>
                </section>
            })}
    }
}

/// Fil côté équipe : absent pour qui ne peut pas publier.
#[component]
pub(super) fn FilEquipe(id: Uuid) -> impl IntoView {
    let l = LocalResource::new(move || async move { session::client().voyage_fil(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du fil du voyage…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(f)) => {
                let ouvert = f.actif && f.ferme_le.is_none();
                view! {
                    <section aria-labelledby="voy-fil">
                        <h2 id="voy-fil" class="vs-section-titre">"Fil du voyage"</h2>
                        <p class="texte-attenue">"Les familles des participants lisent ici les nouvelles du voyage."</p>
                        <RetourEcriture ecriture=ecriture/>
                        {(!f.actif).then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().voyage_fil_activer(id).await?;
                                    Ok("Fil ouvert.".to_string())
                                }))>"Ouvrir le fil"</Bouton>
                        })}
                        {f.ferme_le.map(|_| view! { <p class="texte-attenue">"Le fil est fermé."</p> })}
                        <ul class="voy-liste voy-liste--simple">
                            {f.publications.into_iter().map(|p| {
                                let pid = p.id;
                                let retiree = p.retiree == Some(true);
                                view! {
                                    <li>
                                        <Publication sortie=id p=p/>
                                        {(!retiree && ouvert).then(|| view! {
                                            <PrevenirFamilles sortie=id publication=pid ecriture=ecriture/>
                                        })}
                                        {(!retiree).then(|| view! {
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().voyage_fil_retirer(id, pid).await?;
                                                    Ok("Publication retirée.".to_string())
                                                }))>"Retirer la publication"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {ouvert.then(|| view! {
                            <Redaction id=id ecriture=ecriture/>
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().voyage_fil_fermer(id).await?;
                                    Ok("Fil fermé : plus de nouvelle publication.".to_string())
                                }))>"Fermer le fil"</Bouton>
                        })}
                    </section>
                }.into_any()
            }
        }}
    }
}

/// Deux gestes : demander, puis confirmer l'envoi de l'avis aux familles.
#[component]
fn PrevenirFamilles(sortie: Uuid, publication: Uuid, ecriture: Ecriture) -> impl IntoView {
    let confirme = RwSignal::new(false);
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                if !confirme.get_untracked() {
                    confirme.set(true);
                    return;
                }
                confirme.set(false);
                ecriture.lancer(async move {
                    let n = session::client().voyage_fil_prevenir(sortie, publication).await?;
                    Ok(format!("Familles prévenues : {n} compte(s)."))
                });
            })>
            {move || if confirme.get() { "Confirmer l'avis aux familles" } else { "Prévenir les familles" }}
        </Bouton>
    }
}

#[component]
fn Redaction(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<PieceChoisie>);
    let aucun = RwSignal::new(false);
    let visibles = RwSignal::new(Vec::<Uuid>::new());
    let champ = NodeRef::<leptos::html::Input>::new();
    let eleves =
        LocalResource::new(move || async move { session::client().voyage_participants(id).await });
    let options = vec![
        (String::new(), "Message".to_string()),
        (
            "depart".to_string(),
            "Point de situation : départ".to_string(),
        ),
        (
            "arrivee".to_string(),
            "Point de situation : arrivée".to_string(),
        ),
        (
            "changement_programme".to_string(),
            "Changement de programme".to_string(),
        ),
    ];
    view! {
        <Selection id="voy-fil-nature" libelle="Type de publication" valeur=nature options=options/>
        <ZoneTexte id="voy-fil-texte" libelle="Nouvelle aux familles" valeur=texte/>
        // Le serveur refuse une photo sur un point de situation.
        <div class="ui-champ" hidden=move || !nature.get().is_empty()>
            <label class="ui-champ__libelle" for="voy-fil-photo">"Photo (facultative)"</label>
            <input id="voy-fil-photo" class="ui-champ__controle" type="file" accept="image/jpeg,image/png" node_ref=champ
                on:change=move |_| {
                    let Some(input) = champ.get() else { return };
                    // Autre photo, autres élèves : rien de ce qui a été déclaré pour la précédente ne vaut pour elle.
                    aucun.set(false);
                    visibles.set(Vec::new());
                    leptos::task::spawn_local(async move {
                        match lire_piece_choisie(&input).await {
                            Lecture::Aucun => choisi.set(None),
                            Lecture::Fichier(f) => { ecriture.erreur.set(None); choisi.set(Some(f)); }
                            Lecture::Refuse(m) => { input.set_value(""); choisi.set(None); ecriture.erreur.set(Some(m)); }
                        }
                    });
                }/>
        </div>
        {move || (choisi.with(Option::is_some) && nature.get().is_empty()).then(|| view! {
            <Case id="voy-fil-aucun" libelle="Aucun élève n'est identifiable sur la photo" coche=aucun/>
            {move || (!aucun.get()).then(|| view! {
                <fieldset>
                    <legend>"Élèves visibles sur la photo"</legend>
                    {move || eleves.get().and_then(Result::ok).map(|l| l.into_iter().map(|e| {
                        let eid = e.eleve_id;
                        let coche = RwSignal::new(visibles.with_untracked(|v| v.contains(&eid)));
                        Effect::new(move |_| {
                            let c = coche.get();
                            visibles.update(|v| {
                                v.retain(|x| *x != eid);
                                if c { v.push(eid); }
                            });
                        });
                        view! { <Case id=format!("voy-fil-el-{eid}") libelle=format!("{} {}", e.prenom, e.nom) coche=coche/> }
                    }).collect_view())}
                </fieldset>
            })}
        })}
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let t = texte.get_untracked();
            let photo = choisi.get_untracked().filter(|_| nature.get_untracked().is_empty());
            if t.trim().is_empty() && photo.is_none() {
                ecriture.erreur.set(Some("Écrivez un message ou choisissez une photo.".into()));
                return;
            }
            let sans_eleve = photo.is_some() && aucun.get_untracked();
            let marques = if sans_eleve { Vec::new() } else { visibles.get_untracked() };
            if photo.is_some() && !sans_eleve && marques.is_empty() {
                ecriture.erreur.set(Some("Cochez les élèves visibles sur la photo, ou indiquez qu'aucun n'est identifiable.".into()));
                return;
            }
            let n = nature.get_untracked();
            let p = NouvellePublication {
                type_: if n.is_empty() { "message".into() } else { "point_de_situation".into() },
                nature_point: (!n.is_empty()).then_some(n),
                texte: t,
                aucun_eleve_identifiable: sans_eleve,
                photo: photo.map(|f| (f.nom, base64::engine::general_purpose::STANDARD.encode(&f.octets), marques)),
            };
            ecriture.lancer(async move {
                session::client().voyage_fil_publier(id, p).await?;
                texte.set(String::new());
                choisi.set(None);
                visibles.set(Vec::new());
                aucun.set(false);
                if let Some(input) = champ.get_untracked() {
                    input.set_value("");
                }
                Ok("Publié.".to_string())
            });
        })>"Publier"</Bouton>
    }
}
