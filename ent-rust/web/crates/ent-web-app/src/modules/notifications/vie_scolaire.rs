//! Familles à prévenir autrement, bilan du matin et SMS reçus (socle 8, N8 et N13) : l'écran de la vie scolaire.

use std::collections::HashSet;

use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use ent_web_ui::{Badge, Bouton, EnTetePage, EtatVide, Squelette, Taille, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

const RESULTATS: [(&str, &str); 5] = [
    ("joint", "Jointe"),
    ("message_laisse", "Message laissé"),
    ("pas_de_reponse", "Pas de réponse"),
    ("numero_faux", "Numéro faux"),
    ("courrier_envoye", "Courrier envoyé"),
];

/// Élèves dont une famille reste à prévenir. Sans le droit de voir les avis : personne, et aucun appel au serveur.
pub fn eleves_a_prevenir() -> Signal<HashSet<Uuid>> {
    let moteur = use_droits_moteur();
    let peut = Memo::new(move |_| moteur.with(|d| d.a("notifications.avis_voir")));
    let taches = LocalResource::new(move || {
        let peut = peut.get();
        async move {
            if !peut {
                return Vec::new();
            }
            session::client()
                .familles_a_prevenir()
                .await
                .unwrap_or_default()
        }
    });
    Signal::derive(move || {
        taches
            .get()
            .unwrap_or_default()
            .iter()
            .filter_map(|t| t.eleve_id)
            .collect()
    })
}

/// La pastille « à prévenir » : elle mène à la liste où l'on note l'appel ou le courrier.
#[component]
pub fn PastilleAPrevenir(eleves: Signal<HashSet<Uuid>>, eleve_id: Uuid) -> impl IntoView {
    view! {
        <Show when=move || eleves.with(|e| e.contains(&eleve_id))>
            <a href="/web/notifications/familles">
                <Badge libelle="Famille à prévenir" ton=TonEtat::Avertissement/>
            </a>
        </Show>
    }
}

#[component]
pub fn PageFamillesAPrevenir() -> impl IntoView {
    let bilan = LocalResource::new(|| async { session::client().bilan_matin_avis().await });
    let taches = LocalResource::new(|| async { session::client().familles_a_prevenir().await });
    let sms = LocalResource::new(|| async { session::client().sms_recus().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        bilan.refetch();
        taches.refetch();
        sms.refetch();
    }));
    view! {
        <Title text="Familles à prévenir"/>
        <EnTetePage
            titre="Familles à prévenir".to_string()
            sous_titre="Celles qu'aucun message n'a atteintes, et les SMS qu'elles envoient.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || bilan.get().and_then(Result::ok).map(|b| view! {
            <p>{format!("Aujourd'hui : {} destinataire(s), {} ont ouvert, {} à vérifier, {} non joint(s).", b.prevenues, b.lues, b.a_verifier, b.non_jointes)}</p>
        })}
        <section class="ra-section" aria-labelledby="a-prevenir">
            <h2 id="a-prevenir" class="vs-section-titre">"À prévenir autrement"</h2>
            {move || match taches.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| taches.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Personne à appeler."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|t| {
                            let id = t.id;
                            let qui = t.destinataire.clone();
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{t.destinataire}</strong>
                                        <span class="texte-attenue">{format!(" · {} · {}", t.eleve.unwrap_or_default(), t.libelle)}</span>
                                        <p class="texte-attenue">{format!("Avant le {}", date_heure_paris(t.echeance))}</p>
                                    </div>
                                    {t.en_retard.then(|| view! { <Badge libelle="En retard" ton=TonEtat::Avertissement/> })}
                                    <div class="ra-actions">
                                        {RESULTATS.into_iter().map(|(code, libelle)| view! {
                                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                libelle_accessible=format!("{libelle} : {qui}")
                                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().resultat_appel_famille(id, code).await?;
                                                    Ok("Résultat noté.".to_string())
                                                }))
                                            >{libelle}</Bouton>
                                        }).collect_view()}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="sms-recus">
            <h2 id="sms-recus" class="vs-section-titre">"SMS reçus"</h2>
            {move || match sms.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sms.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun SMS reçu."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|s| {
                            let id = s.id;
                            let qui = s.personne.unwrap_or_else(|| s.expediteur.clone());
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{qui.clone()}</strong>
                                        <span class="texte-attenue">{format!(" · {} · {}", s.expediteur, date_heure_paris(s.recu_le))}</span>
                                        <p>{s.texte}</p>
                                        {(s.classement == "stop").then(|| view! { <p class="texte-attenue">"Cette personne ne veut plus de SMS."</p> })}
                                    </div>
                                    {if s.traite {
                                        view! { <Badge libelle="Traité" ton=TonEtat::Ok/> }.into_any()
                                    } else {
                                        view! {
                                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                libelle_accessible=format!("Marquer traité : {qui}")
                                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().traiter_sms_recu(id).await?;
                                                    Ok("SMS marqué traité.".to_string())
                                                }))
                                            >"Marquer traité"</Bouton>
                                        }.into_any()
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
