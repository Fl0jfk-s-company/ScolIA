//! Psychologue (SO5) : accords des titulaires, opposition de l'élève, message écrit à un titulaire dans l'ENT.
//! Le serveur juge ; un envoi demande toujours une confirmation.

use ent_web_api::TitulaireDto;
use ent_web_ui::{
    Alerte, Bouton, Case, Confirmation, Niveau, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_social::{choix, libelle, OBJETS};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub(super) fn AccordsPsy() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section aria-labelledby="psy-accords-titre">
            <h2 id="psy-accords-titre">"Accords, opposition et messages à la famille"</h2>
            <RechercheEleve id="psy-accords-eleve" libelle="Élève" on_choisir=Callback::new(move |v| eleve.set(Some(v)))/>
            {move || eleve.get().map(|(id, nom)| view! {
                <p><strong>{format!("Élève : {nom}")}</strong></p>
                <DossierEleve eleve=id/>
            })}
        </section>
    }
}

fn nom_de(titulaires: &[TitulaireDto], id: Uuid) -> String {
    titulaires
        .iter()
        .find(|t| t.user_id == id)
        .map_or_else(|| "Titulaire".to_string(), |t| t.nom.clone())
}

#[component]
fn DossierEleve(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let titulaires =
        LocalResource::new(
            move || async move { session::client().suivi_psy_titulaires(eleve).await },
        );
    let accords = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().suivi_psy_consentements(eleve).await }
    });
    let oppositions = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().suivi_psy_oppositions(eleve).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match titulaires.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des titulaires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| titulaires.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <Alerte niveau=Niveau::Info titre="Aucun titulaire avec un compte">"Aucun accord ni message ne peut être enregistré ici."</Alerte>
            }.into_any(),
            Some(Ok(l)) => {
                let liste = StoredValue::new(l);
                view! {
                    <h3>"Accords recueillis"</h3>
                    {move || match accords.get() {
                        Some(Ok(a)) if a.is_empty() => view! { <p class="texte-attenue">"Aucun accord enregistré."</p> }.into_any(),
                        Some(Ok(a)) => view! {
                            <ul class="jvs-liste">{a.into_iter().map(|c| {
                                let id = c.id;
                                view! {
                                    <li class="jvs-ligne">
                                        <p>{format!("{} : {} le {}", nom_de(&liste.get_value(), c.titulaire_user_id), libelle(&OBJETS, &c.objet), date_heure_paris(c.donne_le))}
                                            {c.retire_le.map(|d| format!(" · retiré le {}", date_heure_paris(d)))}</p>
                                        {c.retire_le.is_none().then(|| view! {
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().suivi_psy_retirer_consentement(id).await.map(|()| "Accord retiré.".to_string())
                                            }))>"Enregistrer le retrait"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}</ul>
                        }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accords.refetch())/> }.into_any(),
                        None => ().into_any(),
                    }}
                    <Recueil eleve=eleve titulaires=liste.get_value() ecriture=ecriture/>
                    <h3>"Opposition de l'élève à l'information de ses parents"</h3>
                    {move || match oppositions.get() {
                        Some(Ok(o)) => {
                            let ouverte = o.iter().find(|x| x.leve_le.is_none()).map(|x| (x.id, x.le));
                            match ouverte {
                                Some((id, le)) => view! {
                                    <Alerte niveau=Niveau::Avertissement titre="Opposition en cours">{format!("Enregistrée le {}.", date_heure_paris(le))}</Alerte>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().suivi_psy_lever_opposition(id).await.map(|()| "Opposition levée.".to_string())
                                    }))>"Lever l'opposition"</Bouton>
                                }.into_any(),
                                None => view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().suivi_psy_opposition(eleve).await.map(|()| "Opposition enregistrée.".to_string())
                                    }))>"Enregistrer une opposition"</Bouton>
                                }.into_any(),
                            }
                        }
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| oppositions.refetch())/> }.into_any(),
                        None => ().into_any(),
                    }}
                    <Message eleve=eleve titulaires=liste.get_value() ecriture=ecriture/>
                }.into_any()
            }
        }}
    }
}

fn options_titulaires(t: &[TitulaireDto]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(t.iter().map(|t| (t.user_id.to_string(), t.nom.clone())))
        .collect()
}

#[component]
fn Recueil(eleve: Uuid, titulaires: Vec<TitulaireDto>, ecriture: Ecriture) -> impl IntoView {
    let qui = RwSignal::new(String::new());
    let objet = RwSignal::new("suivi".to_string());
    let enregistrer = move |_| {
        let Ok(t) = Uuid::parse_str(&qui.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez le titulaire.".into()));
            return;
        };
        let o = objet.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .suivi_psy_consentir(eleve, &o, t)
                .await
                .map(|()| "Accord enregistré.".to_string())
        });
    };
    view! {
        <Selection id="psy-accord-qui" libelle="Titulaire qui consent" valeur=qui options=options_titulaires(&titulaires)/>
        <Selection id="psy-accord-objet" libelle="Objet" valeur=objet options=choix(&OBJETS)/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer l'accord"</Bouton>
    }
}

#[component]
fn Message(eleve: Uuid, titulaires: Vec<TitulaireDto>, ecriture: Ecriture) -> impl IntoView {
    let qui = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let malgre = RwSignal::new(false);
    let confirmer = RwSignal::new(false);
    let demander = move |_| {
        if Uuid::parse_str(&qui.get_untracked()).is_err() || texte.get_untracked().trim().is_empty()
        {
            ecriture.erreur.set(Some(
                "Choisissez le titulaire et écrivez le message.".into(),
            ));
            return;
        }
        confirmer.set(true);
    };
    let envoyer = Callback::new(move |_| {
        let Ok(t) = Uuid::parse_str(&qui.get_untracked()) else {
            ecriture.manque("Choisissez la personne.");
            return;
        };
        let (m, force) = (
            texte.get_untracked().trim().to_string(),
            malgre.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .suivi_psy_communiquer(eleve, t, &m, force)
                .await?;
            texte.try_set(String::new());
            malgre.try_set(false);
            Ok("Message envoyé dans l'ENT.".to_string())
        });
    });
    view! {
        <h3>"Écrire à un titulaire"</h3>
        <Selection id="psy-msg-qui" libelle="Destinataire" valeur=qui options=options_titulaires(&titulaires)/>
        <ZoneTexte id="psy-msg-texte" libelle="Message (lu dans l'ENT seulement)" valeur=texte/>
        <Case id="psy-msg-malgre" libelle="Écrire malgré l'opposition de l'élève (danger grave)" coche=malgre/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(demander)>"Envoyer"</Bouton>
        <Confirmation ouvert=confirmer id="psy-msg-confirmer" titre="Envoyer ce message ?"
            message="Le titulaire le lira dans l'ENT. Un message envoyé ne se retire pas."
            libelle_confirmer="Envoyer" on_confirmer=envoyer/>
    }
}
