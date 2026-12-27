//! Page d'une sortie pour la famille (`/web/voyages/:id/famille`) : informations pratiques saisies par l'organisateur,
//! panier-repas, téléphone et pièces à déposer pour chacun de ses enfants. Le serveur décide de qui peut répondre.

use ent_types::voyages_familles::{
    DepotDto, EnfantPageDto, InfoFamilleDto, PageFamilleDto, PieceDemandeeDto, ReponseFamilleDto,
};
use ent_web_api::{depot_fichier, ApiError};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, LienBouton, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::absences_personnels::fichiers::{lire_piece_choisie, Lecture, PieceChoisie};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{date_heure_paris, date_longue};

use super::modele_famille::{libelle_panier, montant};

#[component]
pub fn PageSortieFamille() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let page = LocalResource::new(move || async move {
        match id() {
            Some(i) => session::client().voyage_page_famille(i).await,
            None => Err(ApiError::Introuvable("identifiant invalide".into())),
        }
    });
    view! {
        <Title text="Ma sortie"/>
        <p><LienBouton href=navigation::VOYAGES.to_string() variante=Variante::Discret>"Retour aux sorties"</LienBouton></p>
        {move || match page.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de la sortie…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Page p=p recharger=Callback::new(move |_| page.refetch())/> }.into_any(),
        }}
    }
}

/// Les textes saisis par l'organisateur (aussi montrés en aperçu côté équipe).
#[component]
pub(super) fn InformationsPratiques(info: InfoFamilleDto) -> impl IntoView {
    let bloc = |titre: &'static str, texte: Option<String>| {
        texte.map(|t| {
            view! {
                <section class="classe-section">
                    <h3>{titre}</h3>
                    <p class="voy-texte-libre">{t}</p>
                </section>
            }
        })
    };
    view! {
        {bloc("Programme", info.programme)}
        {bloc("Dans la valise", info.valise)}
        {bloc("Argent à prévoir", info.argent_prevoir)}
    }
}

#[component]
fn Page(p: PageFamilleDto, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let id = p.sortie_id;
    let pieces = StoredValue::new(p.pieces.clone());
    let info = StoredValue::new(p.info.clone());
    let ouvertes = p.reponses_ouvertes;
    let fin = p.fin;
    view! {
        <EnTetePage
            surtitre="Sortie".to_string()
            titre=p.titre.clone()
            sous_titre=format!("Du {} au {}", date_heure_paris(p.debut), date_heure_paris(fin))
        />
        <ul class="ui-liste">
            {p.lieu.clone().map(|l| view! { <li>{format!("Lieu : {l}")}</li> })}
            {p.point_rendez_vous.clone().map(|l| view! { <li>{format!("Rendez-vous : {l}")}</li> })}
            {p.consignes_transport.clone().map(|l| view! { <li>{format!("Transport : {l}")}</li> })}
            {p.prix_centimes.map(|c| view! { <li>{format!("Participation demandée : {}", montant(c))}</li> })}
            {p.paiement_modalites.clone().map(|m| view! { <li>{format!("Paiement : {m}")}</li> })}
            {p.reunion.clone().map(|r| view! {
                <li>{format!(
                    "Réunion d'information des parents : {}, {}{}",
                    date_heure_paris(r.planifiee_le),
                    r.lieu,
                    if r.deplacee { " (date modifiée)" } else { "" }
                )}</li>
            })}
            {p.etapes.iter().map(|e| {
                let lieu = e.lieu.clone().unwrap_or_default();
                view! { <li>{format!("{} {lieu}", date_heure_paris(e.debut))}</li> }
            }).collect_view()}
        </ul>
        <InformationsPratiques info=p.info.clone()/>
        <super::fil::FilFamille sortie=id/>
        <RetourEcriture ecriture=ecriture/>
        {p.enfants.into_iter().map(|e| view! {
            <Enfant sortie=id e=e pieces=pieces.get_value() info=info.get_value() ouvertes=ouvertes ecriture=ecriture/>
        }).collect_view()}
    }
}

#[component]
fn Enfant(
    sortie: Uuid,
    e: EnfantPageDto,
    pieces: Vec<PieceDemandeeDto>,
    info: InfoFamilleDto,
    ouvertes: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let participant = e.participant_id;
    let telephone = RwSignal::new(e.telephone.clone().unwrap_or_default());
    let choix = e.panier.clone();
    let titre = format!("Pour {}", e.prenom);
    if !e.peut_repondre {
        return view! {
            <section class="classe-section">
                <h2>{titre}</h2>
                <p class="texte-attenue">"Les réponses et les documents sont donnés par un responsable légal."</p>
            </section>
        }
        .into_any();
    }
    let repondre = move |r: ReponseFamilleDto, fait: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .voyage_famille_repondre(sortie, participant, &r)
                .await?;
            Ok(fait.to_string())
        })
    };
    view! {
        <section class="classe-section">
            <h2>{titre}</h2>
            {info.demander_panier.then(|| view! {
                <fieldset>
                    <legend>"Panier-repas"</legend>
                    <p class="texte-attenue">{libelle_panier(choix.as_deref())}</p>
                    {ouvertes.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(
                            ReponseFamilleDto { panier: Some("etablissement".into()), telephone: None },
                            "Panier préparé par l'établissement : noté."))>
                            "Panier préparé par l'établissement"
                        </Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(
                            ReponseFamilleDto { panier: Some("famille".into()), telephone: None },
                            "Repas préparé par la famille : noté."))>
                            "Repas préparé à la maison"
                        </Bouton>
                    })}
                </fieldset>
            })}
            {info.demander_telephone.then(|| view! {
                <div>
                    <ChampTexte id=format!("sf-tel-{participant}") libelle="Votre téléphone pendant la sortie" valeur=telephone
                        genre="tel" inputmode="tel" autocomplete="tel"
                        aide="Communiqué aux seuls responsables et accompagnateurs de la sortie."/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(
                        ReponseFamilleDto { panier: None, telephone: Some(telephone.get_untracked()) },
                        "Téléphone enregistré."))>
                        "Enregistrer le téléphone"
                    </Bouton>
                </div>
            })}
            {(!pieces.is_empty()).then(|| view! {
                <h3>"Documents demandés"</h3>
                <ul class="ui-liste">
                    {pieces.into_iter().map(|p| {
                        let depot = e.depots.iter().find(|d| d.piece_id == p.id).cloned();
                        view! { <Piece sortie=sortie participant=participant p=p depot=depot ouvertes=ouvertes ecriture=ecriture/> }
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
    .into_any()
}

#[component]
fn Piece(
    sortie: Uuid,
    participant: Uuid,
    p: PieceDemandeeDto,
    depot: Option<DepotDto>,
    ouvertes: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let piece = p.id;
    let champ_id = format!("sf-f-{participant}-{piece}");
    let pour = champ_id.clone();
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisi = RwSignal::new(None::<PieceChoisie>);
    let erreur = RwSignal::new(None::<String>);
    let etat = match &depot {
        Some(d) => format!("Reçu le {}", date_heure_paris(d.depose_le)),
        None => "À déposer".to_string(),
    };
    let mien = depot.and_then(|d| d.nom);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{p.libelle.clone()}</span>
                {p.consigne.clone().map(|c| view! { <span class="ui-liste__detail">{c}</span> })}
                {p.date_limite.map(|d| view! { <span class="ui-liste__detail">{format!("Pour le {}", date_longue(d))}</span> })}
                <span class="ui-liste__detail">{etat}</span>
                {mien.map(|nom| {
                    let n = nom.clone();
                    view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                            let n = n.clone();
                            erreur.set(None);
                            leptos::task::spawn_local(async move {
                                match session::client().voyage_famille_relire(sortie, participant, piece).await {
                                    Ok(o) => if let Err(m) = enregistrer_telechargement(&n, "application/octet-stream", &o) {
                                        erreur.set(Some(m));
                                    },
                                    Err(e) => erreur.set(Some(e.message_utilisateur())),
                                }
                            });
                        })>{format!("Revoir {nom}")}</Bouton>
                    }
                })}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            </div>
            {ouvertes.then(|| view! {
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for=pour>"Fichier (PDF, JPEG ou PNG)"</label>
                    <input id=champ_id class="ui-champ__controle" type="file" accept="application/pdf,image/jpeg,image/png" node_ref=champ
                        on:change=move |_| {
                            let Some(input) = champ.get() else { return };
                            leptos::task::spawn_local(async move {
                                match lire_piece_choisie(&input).await {
                                    Lecture::Aucun => choisi.set(None),
                                    Lecture::Fichier(f) => { erreur.set(None); choisi.set(Some(f)); }
                                    Lecture::Refuse(m) => { input.set_value(""); choisi.set(None); erreur.set(Some(m)); }
                                }
                            });
                        }/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some(f) = choisi.get_untracked() else {
                            erreur.set(Some("Choisissez un fichier.".into()));
                            return;
                        };
                        ecriture.lancer(async move {
                            let depot = depot_fichier(&f.nom, &f.mime, &f.octets);
                            session::client().voyage_famille_deposer(sortie, participant, piece, &depot).await?;
                            Ok("Document envoyé.".to_string())
                        });
                    })>"Envoyer"</Bouton>
                </div>
            })}
        </li>
    }
}
