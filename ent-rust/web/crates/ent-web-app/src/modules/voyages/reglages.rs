//! Réglages des sorties de l'établissement : adresse de réponse des e-mails aux transporteurs et à la cuisine,
//! boîte comptabilité, pied de page des documents, boîte de la cuisine. Réservé à la direction et à la
//! comptabilité (la cuisine : direction seule). Le serveur vérifie le droit ; l'écran n'ajoute aucune règle.

use base64::Engine as _;
use ent_web_api::{ApiError, ImageSignatureDto, ReglageSortiesDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, LienBouton, Niveau, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::achats::{lire_fichier, telecharger};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageReglagesSorties() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().voyages_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    view! {
        <Title text="Réglages des sorties"/>
        <EnTetePage
            surtitre="Sorties et voyages".to_string()
            titre="Réglages des sorties".to_string()
            sous_titre="Ce qui accompagne les messages aux transporteurs et à la cuisine.".to_string()
        />
        <div class="voy-barre">
            <LienBouton href=navigation::VOYAGES.to_string() variante=Variante::Discret>"Retour aux sorties"</LienBouton>
        </div>
        <RetourEcriture ecriture=ecriture/>
        {move || match reglage.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <AccesRefuse message="Ces réglages sont réservés à la direction et à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <Formulaire r=r ecriture=ecriture/> }.into_any(),
        }}
        <ImagesAccord/>
        <super::premier_degre::ReglagePremierDegre/>
        <super::fijais::ReglageFijais/>
    }
}

/// Signature personnelle et cachet apposés sur les « Bon pour accord ». Montré à qui peut signer (le
/// serveur refuse les autres : la section reste alors absente).
#[component]
fn ImagesAccord() -> impl IntoView {
    let images =
        LocalResource::new(|| async { session::client().voyages_images_signature().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| images.refetch()));
    view! {
        {move || match images.get() {
            Some(Ok(v)) => view! {
                <section aria-labelledby="voy-accord">
                    <h2 id="voy-accord" class="vs-section-titre">"Signature et cachet des bons pour accord"</h2>
                    <p class="texte-attenue">"Image PNG ou JPEG de 1 Mo au plus. Sans image, le document porte la mention en toutes lettres."</p>
                    <RetourEcriture ecriture=ecriture/>
                    <ImageAccord nature="signature" libelle="Ma signature" image=v.signature ecriture=ecriture/>
                    <ImageAccord nature="cachet" libelle="Cachet de l'établissement" image=v.cachet ecriture=ecriture/>
                </section>
            }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) | None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| images.refetch())/> }.into_any(),
        }}
    }
}

#[component]
fn ImageAccord(
    nature: &'static str,
    libelle: &'static str,
    image: Option<ImageSignatureDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let erreur = RwSignal::new(None::<String>);
    let id = format!("voy-image-{nature}");
    let pour = id.clone();
    let etat = image.as_ref().map_or_else(
        || "Aucune image déposée.".to_string(),
        |i| format!("Image déposée le {}.", date_heure_paris(i.depose_le)),
    );
    let extension = image.map(|i| {
        if i.mime == "image/png" {
            ("png", "image/png")
        } else {
            ("jpg", "image/jpeg")
        }
    });
    let deposer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        ecriture.lancer(async move {
            let Some((nom, octets)) = lire_fichier(champ).await.map_err(ApiError::Decodage)? else {
                return Ok("Choisissez d'abord une image.".to_string());
            };
            let b64 = base64::engine::general_purpose::STANDARD.encode(octets);
            session::client()
                .voyages_image_signature_deposer(nature, &nom, &b64)
                .await?;
            Ok("Image enregistrée.".to_string())
        });
    };
    view! {
        <form class="voy-motif" on:submit=deposer>
            <label for=pour>{libelle}</label>
            <p class="texte-attenue">{etat}</p>
            <input id=id node_ref=champ type="file" accept="image/png,image/jpeg"/>
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Enregistrer l'image"</Bouton>
            {extension.map(|(ext, mime)| view! {
                <Bouton variante=Variante::Discret libelle_accessible=format!("Télécharger : {libelle}")
                    on_click=Callback::new(move |_| telecharger(
                        format!("{nature}.{ext}"), mime, erreur,
                        async move { session::client().voyages_image_signature(nature).await },
                    ))>"Voir"</Bouton>
                <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer : {libelle}") en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().voyages_image_signature_retirer(nature).await?;
                        Ok("Image retirée.".to_string())
                    }))>"Retirer"</Bouton>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </form>
    }
}

#[component]
fn Formulaire(r: ReglageSortiesDto, ecriture: Ecriture) -> impl IntoView {
    let reponse = RwSignal::new(r.reponse_email.clone().unwrap_or_default());
    let compta = RwSignal::new(r.boite_comptabilite.clone().unwrap_or_default());
    let pied = RwSignal::new(r.pied_de_page.clone().unwrap_or_default());
    let cuisine = RwSignal::new(r.boite_restauration.clone().unwrap_or_default());
    let defaut = match &r.reponse_defaut {
        Some(c) => format!("Sans adresse réglée, les réponses vont au courriel de contact de l'établissement ({c})."),
        None => "Sans adresse réglée, les réponses vont à la personne qui envoie le message.".to_string(),
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (b, p, rep) = (
            compta.get_untracked(),
            pied.get_untracked(),
            reponse.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .voyages_reglage_enregistrer(&b, &p, &rep)
                .await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };
    let direction = r.peut_modifier_restauration;
    let relances = RwSignal::new(r.relances_familles_auto);
    let basculer = move |ev: leptos::ev::Event| {
        let actives = event_target_checked(&ev);
        if ecriture.en_cours.get_untracked() {
            relances.set(!actives);
            return;
        }
        relances.set(actives);
        ecriture.lancer(async move {
            if let Err(e) = session::client().voyages_relances_familles(actives).await {
                // La case revient à l'état réellement enregistré.
                relances.set(!actives);
                return Err(e);
            }
            Ok(if actives {
                "Les familles seront relancées automatiquement."
            } else {
                "Relances automatiques coupées."
            }
            .to_string())
        });
    };
    view! {
        <form class="voy-motif" on:submit=envoyer>
            <ChampTexte id="voy-reg-reponse" libelle="Adresse de réponse des e-mails" valeur=reponse genre="email"/>
            <p class="texte-attenue">{defaut}</p>
            <ChampTexte id="voy-reg-compta" libelle="Boîte de la comptabilité (copie des bons de commande)" valeur=compta genre="email"/>
            <ZoneTexte id="voy-reg-pied" libelle="Pied de page des documents" valeur=pied/>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
        {direction.then(|| view! {
            <p><label>
                <input type="checkbox" prop:checked=relances on:change=basculer/>
                " Relancer automatiquement les familles (J-21, J-10, J-5) pour les autorisations manquantes"
            </label></p>
        })}
        {if direction {
            view! {
                <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let b = cuisine.get_untracked();
                    ecriture.lancer(async move {
                        session::client().voyages_boite_restauration(&b).await?;
                        Ok("Adresse de la cuisine enregistrée.".to_string())
                    });
                }>
                    <ChampTexte id="voy-reg-cuisine" libelle="Adresse de la cuisine" valeur=cuisine genre="email"/>
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Enregistrer l'adresse de la cuisine"</Bouton>
                </form>
            }.into_any()
        } else {
            let texte = r.boite_restauration.clone().map_or_else(
                || "Adresse de la cuisine non réglée (la direction la saisit).".to_string(),
                |b| format!("Adresse de la cuisine : {b} (réglée par la direction)."),
            );
            view! { <p class="texte-attenue">{texte}</p> }.into_any()
        }}
    }
}
