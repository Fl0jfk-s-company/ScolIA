//! Écoles (socle 50, premier degré) : profils des écoles de l'établissement.
//!
//! Données : `GET /ecoles` d'`ent-api` ; droits décidés par le serveur (un refus 403 reste un refus). L'écran
//! n'ajoute aucune règle métier.

pub mod appel;
pub mod configuration;
pub mod equipe;
pub mod modele;
pub mod modele_appel;
pub mod modele_configuration;
pub mod modele_equipe;
pub mod modele_suivi;
pub mod modele_tableau;
pub mod photos;
pub mod suivi;
pub mod tableau;

use ent_web_api::EcoleProfilApi;
use ent_web_ui::{Badge, EnTetePage, EtatVide, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{libelle_jours, libelle_seuil, libelle_type, libelle_uai};

/// Écran « Écoles » : type, UAI, jours de classe et seuil de signalement de chaque école.
#[component]
pub fn PageEcoles() -> impl IntoView {
    let ecoles = LocalResource::new(|| async { session::client().ecoles().await });
    let moteur = use_droits_moteur();
    let peut_gerer = Signal::derive(move || moteur.get().peut_gerer_referentiel());
    view! {
        <Title text="Écoles"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Écoles".to_string()
            sous_titre="Les écoles de l'établissement : type, jours de classe et seuil de signalement d'absentéisme.".to_string()
        />
        {move || match ecoles.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des écoles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecoles.refetch())/> }.into_any(),
            Some(Ok(liste)) if liste.is_empty() => view! {
                <EtatVide
                    titre="Aucune école"
                    message="Aucun site de l'établissement n'est encore déclaré comme école."
                />
            }.into_any(),
            Some(Ok(liste)) => view! { <TableauEcoles ecoles=liste/> }.into_any(),
        }}
        {move || peut_gerer.get().then(|| view! {
            <configuration::ProfilEcole ecoles=ecoles/>
            <configuration::NiveauxClasse/>
        })}
    }
}

#[component]
fn TableauEcoles(ecoles: Vec<EcoleProfilApi>) -> impl IntoView {
    view! {
        <div class="ui-tableau-cadre">
            <div class="ui-tableau-defile">
                <table class="ui-tableau">
                    <caption class="ui-sr">"Écoles de l'établissement"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Type"</th>
                            <th scope="col">"UAI"</th>
                            <th scope="col">"Jours de classe"</th>
                            <th scope="col">"Seuil de signalement"</th>
                            <th scope="col">"Direction"</th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || ecoles.clone()
                            key=|e| e.id
                            children=|e| {
                                let direction = if e.directeur_user_id.is_some() {
                                    view! { <Badge libelle="Désignée" ton=TonEtat::Ok/> }.into_any()
                                } else {
                                    view! { <Badge libelle="À désigner" ton=TonEtat::Avertissement/> }.into_any()
                                };
                                view! {
                                    <tr>
                                        <th scope="row">{libelle_type(&e.type_ecole)}</th>
                                        <td>{libelle_uai(&e)}</td>
                                        <td>{libelle_jours(&e.jours)}</td>
                                        <td>{libelle_seuil(&e)}</td>
                                        <td>{direction}</td>
                                    </tr>
                                }
                            }
                        />
                    </tbody>
                </table>
            </div>
        </div>
    }
}
