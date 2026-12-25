//! Mandats de prélèvement SEPA (socle 25, lot P2) : espace famille `/web/mes-mandats` (le payeur crée, signe par passkey,
//! change de compte par avenant, révoque) et comptabilité `/web/mandats` (suivi, contrôle d'un mandat papier,
//! suspension, révocation motivée, invitation à re-signer). Atteints depuis les pages « Factures » et « Comptabilité »,
//! sans entrée de menu propre. Le serveur décide ; l'écran n'affiche jamais un IBAN complet.

mod modele;

use ent_types::paiements_mandats::MandatDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::webauthn;

use modele::{libelle_origine, libelle_statut, ton_statut};

pub const ADRESSE_MES_MANDATS: &str = "/web/mes-mandats";
pub const ADRESSE_MANDATS: &str = "/web/mandats";

fn echec_navigateur(m: String) -> ApiError {
    ApiError::Invalide(m)
}

#[component]
pub fn PageMandatsFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mandats().await }
    });
    let foyer = RwSignal::new(String::new());
    // Les foyers de facturation de la personne connectée : jamais un identifiant à saisir.
    let famille = LocalResource::new(|| async { session::client().finances_famille().await });
    let foyers = move || {
        famille.get().map(|r| {
            r.map(|e| {
                modele::foyers_proposes(e.comptes.iter().map(|c| (c.foyer_id, c.foyer.clone())))
            })
        })
    };
    Effect::new(move |_| {
        if let Some(Ok(l)) = foyers() {
            if let [(id, _)] = l.as_slice() {
                foyer.set(id.clone());
            }
        }
    });
    let iban = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let creer = move || {
        let (f, i, t) = (
            foyer.get_untracked(),
            iban.get_untracked(),
            titulaire.get_untracked(),
        );
        let Ok(foyer_id) = Uuid::parse_str(f.trim()) else {
            invalide.set(Some("Choisissez le foyer du mandat.".into()));
            return;
        };
        if let Err(e) = modele::saisie_recevable(&i, &t) {
            invalide.set(Some(e.to_string()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .mandat_creer(foyer_id, &i, None, &t)
                .await?;
            Ok("Mandat créé : signez-le avec votre passkey.".to_string())
        });
    };
    view! {
        <Title text="Mes mandats de prélèvement"/>
        <EnTetePage titre="Mes mandats de prélèvement"
            sous_titre="Vous seul(e), en tant que payeur, pouvez autoriser un prélèvement sur votre compte".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des mandats…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun mandat" message="Aucun mandat de prélèvement n'est enregistré à votre nom. Créez-en un ci-dessous."/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|m| view! { <CarteMandat mandat=m ecriture=ecriture famille=true/> }).collect_view().into_any(),
        }}
        <section class="pile carte" aria-labelledby="mandat-nouveau">
            <h2 id="mandat-nouveau" class="vs-section-titre">"Nouveau mandat"</h2>
            <p>"Votre IBAN est chiffré et ne s'affiche plus jamais en entier. La signature se fait avec votre passkey."</p>
            {move || match foyers() {
                None => view! { <Squelette lignes=1 libelle="Chargement de votre foyer…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| famille.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <Alerte niveau=Niveau::Info titre="Aucun compte de facturation n'est à votre nom : adressez-vous à la comptabilité.".to_string()/>
                }.into_any(),
                Some(Ok(l)) if l.len() == 1 => view! { <p>"Foyer : "<strong>{l[0].1.clone()}</strong></p> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisissez le foyer".to_string())];
                    options.extend(l);
                    view! { <Selection id="mandat-foyer" libelle="Foyer" valeur=foyer options=options requis=true/> }.into_any()
                }
            }}
            <ChampTexte id="mandat-iban".to_string() libelle="IBAN".to_string() valeur=iban requis=true/>
            <ChampTexte id="mandat-titulaire".to_string() libelle="Titulaire du compte".to_string() valeur=titulaire requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| creer())>
                "Créer le mandat"
            </Bouton>
        </section>
    }
}

#[component]
pub fn PageMandatsPersonnel() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mandats().await }
    });
    view! {
        <Title text="Mandats de prélèvement"/>
        <EnTetePage titre="Mandats de prélèvement"
            sous_titre="Suivi, contrôle des mandats papier, suspension et révocation motivée".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des mandats…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <ent_web_ui::AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun mandat" message="Aucun mandat n'est enregistré."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|m| view! { <CarteMandat mandat=m ecriture=ecriture famille=false/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn CarteMandat(mandat: MandatDto, ecriture: Ecriture, famille: bool) -> impl IntoView {
    let id = mandat.id;
    let motif = RwSignal::new(String::new());
    let signer = move || {
        ecriture.lancer(async move {
            let client = session::client();
            let defi = client.mandat_defi(id).await?;
            let assertion = webauthn::signer_defi(&defi.options)
                .await
                .map_err(echec_navigateur)?;
            client.mandat_signer(id, defi.defi_id, assertion).await?;
            Ok("Mandat signé.".to_string())
        });
    };
    let geste = move |nom: &'static str, avec_motif: bool, message: &'static str| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let texte = m.trim().to_string();
            let motif = if avec_motif && !texte.is_empty() {
                Some(texte.as_str())
            } else {
                None
            };
            session::client().mandat_geste(id, nom, motif).await?;
            Ok(message.to_string())
        });
    };
    let a_signer = mandat.statut == "en_attente_signature" || mandat.avenant_en_attente;
    let actif = mandat.statut == "actif";
    let suspendu = mandat.statut == "suspendu";
    let papier_a_controler = mandat.statut == "en_attente_controle";
    let en_cours =
        mandat.statut != "revoke" && mandat.statut != "caduc" && mandat.statut != "remplace";
    view! {
        <section class="pile carte" aria-label=format!("Mandat {}", mandat.rum)>
            <h2 class="vs-section-titre">{format!("Mandat {}", mandat.rum)}</h2>
            <p>
                <Badge libelle=libelle_statut(&mandat.statut).to_string() ton=ton_statut(&mandat.statut)/>
                " "{libelle_origine(&mandat.origine)}" — version "{mandat.version}
            </p>
            <p>"Compte : "<strong>{mandat.iban_masque.clone()}</strong>" ("{mandat.titulaire.clone()}")"</p>
            {mandat.a_resigner.then(|| view! {
                <Alerte niveau=Niveau::Info titre="Ce mandat reste valable ; signez-le en ligne pour en conserver la preuve.".to_string()/>
            })}
            {mandat.ne_sert_plus.then(|| view! { <p class="texte-attenue">"Ce mandat ne sert plus pour les prélèvements."</p> })}
            {mandat.motif.clone().map(|m| view! { <p class="texte-attenue">"Motif : "{m}</p> })}
            {mandat.caduc_avis_le.map(|d| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Sans prélèvement depuis 36 mois : caduc 30 jours après l'avis du {}.", d.format("%d/%m/%Y"))/>
            })}
            <div class="rangee">
                {a_signer.then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| signer())>"Lire et signer (passkey)"</Bouton>
                })}
                {(papier_a_controler && !famille).then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("controle", false, "Mandat papier contrôlé."))>"Contrôler le mandat papier"</Bouton>
                })}
                {(actif && !famille).then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("invitation", false, "Invitation envoyée."))>"Inviter à re-signer"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("suspension", true, "Mandat suspendu."))>"Suspendre"</Bouton>
                })}
                {(suspendu && !famille).then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("reactivation", true, "Mandat réactivé."))>"Réactiver"</Bouton>
                })}
                {en_cours.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("revocation", true, "Mandat révoqué."))>"Révoquer"</Bouton>
                })}
            </div>
            {(!famille && en_cours).then(|| view! {
                <ChampTexte id=format!("mandat-motif-{id}") libelle="Motif (obligatoire pour suspendre, réactiver ou révoquer)".to_string() valeur=motif requis=false/>
            })}
        </section>
    }
}
