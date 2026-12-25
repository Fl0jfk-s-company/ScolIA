//! File de tri des courriers des prestataires : rattacher à une sortie, créer le prestataire de
//! l'expéditeur, ignorer avec motif. Rien n'est rattaché ni ajouté à l'annuaire sans un geste.

use base64::Engine as _;
use ent_types::voyages::SortieResumeDto;
use ent_types::voyages_achats::{CourrierDto, PrestataireDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::achats::{lire_fichier, telecharger};
use super::modele_achats::{SaisiePrestataire, CATEGORIES_PRESTATAIRE};
use super::prestataires::chemin_annuaire;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageTriCourrier() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Courriers à trier"/>
        <EnTetePage
            surtitre="Sorties et voyages".to_string()
            titre="Courriers à trier".to_string()
            sous_titre="Les messages de prestataires que l'ENT n'a pas pu rattacher seul à une sortie.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des courriers…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <File/> }.into_any(),
        }}
    }
}

#[component]
fn File() -> impl IntoView {
    let courriers = LocalResource::new(|| async { session::client().courrier_a_trier().await });
    let annuaire = LocalResource::new(|| async { session::client().prestataires().await });
    let sorties =
        LocalResource::new(|| async { session::client().voyages("", None, false, true).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        courriers.refetch();
        annuaire.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="voy-barre">
            <LienBouton href=chemin_annuaire() variante=Variante::Secondaire>"Transporteurs et prestataires"</LienBouton>
            <LienBouton href=navigation::VOYAGES.to_string() variante=Variante::Discret>"Retour aux sorties"</LienBouton>
        </div>
        {move || matches!(courriers.get(), Some(Ok(_))).then(|| view! { <Depot ecriture=ecriture/> })}
        {move || match (courriers.get(), annuaire.get(), sorties.get()) {
            (Some(Err(e)), _, _) | (_, Some(Err(e)), _) | (_, _, Some(Err(e))) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| {
                    courriers.refetch();
                    annuaire.refetch();
                    sorties.refetch();
                })/>
            }.into_any(),
            (Some(Ok(c)), Some(Ok(p)), Some(Ok(s))) => {
                if c.is_empty() {
                    view! { <EtatVide titre="Rien à trier" message="Aucun courrier en attente."/> }.into_any()
                } else {
                    view! {
                        <ul class="voy-liste">
                            {c.into_iter().map(|x| view! { <Courrier c=x annuaire=p.clone() sorties=s.clone() ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
            _ => view! { <Squelette lignes=4 libelle="Chargement des courriers…"/> }.into_any(),
        }}
    }
}

/// Dépôt à la main d'un message reçu (fichier `.eml`) ; le serveur vérifie le droit et lit le message.
#[component]
fn Depot(ecriture: Ecriture) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let deposer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        ecriture.lancer(async move {
            let Some((_, octets)) = lire_fichier(champ).await.map_err(ApiError::Decodage)? else {
                return Ok("Choisissez d'abord un fichier .eml.".to_string());
            };
            let b64 = base64::engine::general_purpose::STANDARD.encode(octets);
            Ok(match session::client().courrier_deposer_eml(&b64).await? {
                Some(true) => "Message rattaché à sa sortie : le devis est à confirmer.",
                Some(false) => "Message ajouté aux courriers à trier.",
                None => "Ce message avait déjà été déposé.",
            }
            .to_string())
        });
    };
    view! {
        <form class="voy-motif" on:submit=deposer>
            <label for="voy-eml">"Déposer un message reçu (fichier .eml, 15 Mo au plus)"</label>
            <input id="voy-eml" node_ref=champ type="file" accept=".eml,message/rfc822"/>
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Déposer le message"</Bouton>
        </form>
    }
}

#[component]
fn Courrier(
    c: CourrierDto,
    annuaire: Vec<PrestataireDto>,
    sorties: Vec<SortieResumeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let cid = c.id;
    // La référence d'une sortie dans l'objet la propose d'avance ; la personne confirme.
    let objet = c.objet.to_uppercase();
    let sortie = RwSignal::new(
        sorties
            .iter()
            .find(|s| {
                !matches!(s.etat.as_str(), "close" | "refusee" | "annulee")
                    && objet.contains(&s.reference.to_uppercase())
            })
            .map(|s| s.id.to_string())
            .unwrap_or_default(),
    );
    let presta = RwSignal::new(
        c.prestataire_connu_id
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let motif = RwSignal::new(String::new());
    let raison = RwSignal::new(String::new());
    let categorie = RwSignal::new("transporteur".to_string());
    let mut options_sortie = vec![(String::new(), "Choisir la sortie…".to_string())];
    options_sortie.extend(
        sorties
            .iter()
            .filter(|s| !matches!(s.etat.as_str(), "close" | "refusee" | "annulee"))
            .map(|s| (s.id.to_string(), format!("{} · {}", s.reference, s.titre))),
    );
    let mut options_presta = vec![(String::new(), "Choisir le prestataire…".to_string())];
    options_presta.extend(
        annuaire
            .iter()
            .map(|p| (p.id.to_string(), p.raison_sociale.clone())),
    );
    let categories: Vec<(String, String)> = CATEGORIES_PRESTATAIRE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let rattacher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(s), Ok(p)) = (
            Uuid::parse_str(&sortie.get_untracked()),
            Uuid::parse_str(&presta.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez la sortie et le prestataire.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client().courrier_rattacher(cid, s, p).await?;
            Ok("Courrier rattaché : le devis est au dossier, montant à confirmer.".to_string())
        });
    };
    let ignorer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez pourquoi ce courrier est ignoré.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client().courrier_ignorer(cid, m.trim()).await?;
            Ok("Courrier ignoré.".to_string())
        });
    };
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisiePrestataire {
            raison_sociale: raison.get_untracked(),
            categories: vec![categorie.get_untracked()],
            actif: true,
            ..Default::default()
        };
        match saisie.composer(None) {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(dto) => ecriture.lancer(async move {
                session::client()
                    .courrier_nouveau_prestataire(cid, &dto)
                    .await?;
                Ok("Prestataire ajouté à l'annuaire.".to_string())
            }),
        }
    };
    let inconnu = c.prestataire_connu_id.is_none();
    let expediteur = c.expediteur_email.clone();
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete">
                <strong class="voy-carte__titre">{c.objet.clone()}</strong>
            </div>
            <p class="voy-carte__detail">{format!("De {} le {}", c.expediteur_email, date_heure_paris(c.recu_le))}</p>
            <p class="voy-carte__detail">{match c.prestataire_connu.clone() {
                Some(n) => format!("Adresse de l'annuaire : {n}"),
                None => "Expéditeur inconnu de l'annuaire.".to_string(),
            }}</p>
            {c.alerte_domaine_voisin.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Le domaine de l'expéditeur ressemble à celui d'un prestataire connu : méfiance."/> })}
            {(c.pieces_refusees > 0).then(|| view! { <p class="voy-carte__detail">{format!("{} pièce(s) refusée(s) à la réception.", c.pieces_refusees)}</p> })}
            <p>{c.extrait.clone()}</p>
            {(c.nb_pieces > 0).then(|| view! { <Pieces courrier=cid/> })}
            <form class="voy-motif" on:submit=rattacher>
                <Selection id=format!("voy-tri-sortie-{cid}") libelle="Sortie" valeur=sortie options=options_sortie requis=true/>
                <Selection id=format!("voy-tri-presta-{cid}") libelle="Prestataire" valeur=presta options=options_presta requis=true/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Rattacher comme devis"</Bouton>
            </form>
            {inconnu.then(|| view! {
                <details>
                    <summary>"Ajouter l'expéditeur à l'annuaire"</summary>
                    <form class="voy-motif" on:submit=creer>
                        <p class="texte-attenue">{format!("L'adresse {expediteur} sera enregistrée comme vérifiée par vous : contrôlez-la avant.")}</p>
                        <ChampTexte id=format!("voy-tri-raison-{cid}") libelle="Raison sociale" valeur=raison requis=true/>
                        <Selection id=format!("voy-tri-categorie-{cid}") libelle="Catégorie" valeur=categorie options=categories.clone()/>
                        <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Créer le prestataire"</Bouton>
                    </form>
                </details>
            })}
            <details>
                <summary>"Ignorer ce courrier"</summary>
                <form class="voy-motif" on:submit=ignorer>
                    <ChampTexte id=format!("voy-tri-motif-{cid}") libelle="Motif" valeur=motif requis=true/>
                    <Bouton soumettre=true variante=Variante::Danger en_cours=ecriture.en_cours>"Ignorer"</Bouton>
                </form>
            </details>
        </li>
    }
}

#[component]
fn Pieces(courrier: Uuid) -> impl IntoView {
    let pieces =
        LocalResource::new(
            move || async move { session::client().courrier_pieces(courrier).await },
        );
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || pieces.get().and_then(Result::ok).map(|v| view! {
            <ul class="voy-liste voy-liste--simple">
                {v.into_iter().map(|p| {
                    let (pid, nom) = (p.id, p.nom.clone());
                    view! {
                        <li class="voy-ligne">
                            <span>{nom.clone()}</span>
                            <Bouton variante=Variante::Discret
                                libelle_accessible=format!("Télécharger {nom}")
                                on_click=Callback::new(move |_| {
                                    let n = nom.clone();
                                    telecharger(n, "application/octet-stream", erreur, async move {
                                        session::client().courrier_piece(courrier, pid).await
                                    });
                                })>"Télécharger"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        })}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}
