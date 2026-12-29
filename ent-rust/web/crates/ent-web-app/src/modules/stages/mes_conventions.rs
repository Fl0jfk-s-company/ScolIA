//! « Mes conventions de stage » : l'élève ou le responsable voit où en est chaque signature, télécharge la convention et
//! se fait renvoyer son lien personnel.

use ent_types::stages::MaConventionDto;
use ent_web_ui::{Badge, Bouton, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::convention::phrase_envois;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_en_phrase;
use ent_types::stages::SignalerStageBody;
use ent_web_ui::{Selection, ZoneTexte};

#[component]
pub fn PageMesConventions() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().stages_mes_conventions().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Conventions de stage"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Conventions de stage".to_string()
            sous_titre="Les conventions à signer et celles déjà signées.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des conventions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune convention" message="Les conventions de stage apparaîtront ici dès leur envoi."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|c| view! { <Ligne c=c ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <super::attestation::MesAttestations ecriture=ecriture/>
        <super::allocation::MesAllocations ecriture=ecriture/>
        <super::college::MesRapports ecriture=ecriture/>
        <p><a href="/web/stages/offres">"Offres de stage et mes candidatures"</a></p>
        <p><a href="/web/stages/recherche">"Mes démarches de recherche de stage"</a></p>
    }
}

#[component]
fn Ligne(c: MaConventionDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.stage_id;
    let (etat, ton) = if c.a_signer {
        ("À signer", TonEtat::Mal)
    } else if c.etat == "signee" {
        ("Signée", TonEtat::Ok)
    } else {
        ("Signatures en cours", TonEtat::Neutre)
    };
    let telecharger = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().stages_mon_pdf(id).await?;
            enregistrer_telechargement("convention-de-stage.pdf", "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Convention téléchargée.".to_string())
        });
    };
    let renvoyer = move |_| {
        ecriture.lancer(async move {
            let e = session::client().stages_mon_lien(id).await?;
            Ok(phrase_envois(&e))
        });
    };
    view! {
        <li class="stg-carte">
            <strong>{c.eleve.clone()}</strong>{format!(" · {}", c.organisme)}" "
            <Badge libelle=etat.to_string() ton=ton/>
            <p class="texte-attenue">{format!("Du {} au {}", date_en_phrase(c.du), date_en_phrase(c.au))}</p>
            <div class="stg-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(telecharger)>"Télécharger"</Bouton>
                {c.a_signer.then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(renvoyer)>"Recevoir mon lien de signature"</Bouton>
                })}
                <a href=format!("/web/stages/avenants?stage={id}")>"Demander un changement de dates ou de tuteur"</a>
            </div>
            {(c.etat == "signee").then(|| view! { <Alerter id=id urgence=c.message_urgence.clone() ecriture=ecriture/> })}
        </li>
    }
}

/// « J'ai un problème » : le référent est prévenu tout de suite. Le signalement protégé n'est lu que de lui et de la
/// direction ; le serveur le refuse à un responsable.
#[component]
fn Alerter(id: uuid::Uuid, urgence: String, ecriture: Ecriture) -> impl IntoView {
    let urgence = StoredValue::new(if urgence.is_empty() {
        "En cas de danger immédiat, appelez le 17 ou le 112.".to_string()
    } else {
        urgence
    });
    let ouvert = RwSignal::new(false);
    let quoi = RwSignal::new("aide".to_string());
    let motif = RwSignal::new(String::new());
    let envoyer = move |_| {
        let b = SignalerStageBody {
            type_signalement: quoi.get_untracked(),
            jour: None,
            heure: None,
            motif: Some(motif.get_untracked()),
        };
        let protege = b.type_signalement == "protege";
        ecriture.lancer(async move {
            session::client().stages_alerter(id, &b).await?;
            Ok(if protege {
                "Votre message est parti. L'organisme ne reçoit plus rien de notre part pour ce stage.".to_string()
            } else {
                "Votre message est parti.".to_string()
            })
        });
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            "J'ai un problème"
        </Bouton>
        {move || ouvert.get().then(|| view! {
            <p class="texte-attenue">{urgence.get_value()}</p>
            <Selection id=format!("stg-quoi-{id}") libelle="De quoi s'agit-il ?" valeur=quoi options=vec![
                ("aide".to_string(), "J'ai besoin d'aide sur mon stage".to_string()),
                ("protege".to_string(), "Violence, harcèlement, discrimination ou danger dans l'organisme (élève, lu par le référent et la direction)".to_string()),
            ]/>
            <ZoneTexte id=format!("stg-motif-{id}") libelle="Ce qui se passe" valeur=motif/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer"</Bouton>
        })}
    }
}
