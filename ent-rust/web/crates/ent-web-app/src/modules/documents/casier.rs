//! Casier : le professeur remet un document à ses élèves et suit qui l'a ouvert ; l'élève et sa famille lisent ce qu'ils
//! ont reçu.

use ent_web_api::{EleveCasier, EnvoiCasier, RemiseRecue};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::modules::cahier::fichiers::ouvrir_adresse;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};

/// Le dialogue « Remettre aux élèves » d'un fichier.
#[component]
pub(super) fn Remettre(element: Uuid, nom: String, fait: Callback<()>) -> impl IntoView {
    let espaces = LocalResource::new(|| async { session::client().espaces().await });
    let choisi = RwSignal::new(String::new());
    let eleves = RwSignal::new(Vec::<(EleveCasier, RwSignal<bool>)>::new());
    let sans_eleve = RwSignal::new(false);
    let consigne = RwSignal::new(String::new());
    let famille = RwSignal::new(false);
    let date = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(fait);

    Effect::new(move |_| {
        sans_eleve.set(false);
        let Ok(espace) = choisi.get().parse::<Uuid>() else {
            eleves.set(Vec::new());
            return;
        };
        spawn_local(async move {
            match session::client().casier_eleves(espace).await {
                Ok(l) => {
                    ecriture.erreur.set(None);
                    sans_eleve.set(l.is_empty());
                    eleves.set(l.into_iter().map(|e| (e, RwSignal::new(true))).collect());
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    });
    let envoyer = move |_| {
        let coches: Vec<Uuid> = eleves.with_untracked(|l| {
            l.iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(e, _)| e.eleve_id)
                .collect()
        });
        let Ok(espace) = choisi.get_untracked().parse::<Uuid>() else {
            return ecriture
                .erreur
                .set(Some("Choisissez une classe ou un cours.".into()));
        };
        if coches.is_empty() {
            return ecriture
                .erreur
                .set(Some("Cochez au moins un élève.".into()));
        }
        let (texte, montrer, quand) = (
            consigne.get_untracked(),
            famille.get_untracked(),
            date.get_untracked().parse().ok(),
        );
        ecriture.lancer(async move {
            let n = coches.len();
            session::client()
                .casier_remettre(element, espace, coches, &texte, montrer, quand)
                .await?;
            Ok(format!("Document remis à {n} élève(s)."))
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        <p>"« "{nom}" » sera remis tel qu'il est aujourd'hui : le modifier ensuite ne change pas ce que les élèves ont reçu."</p>
        {move || match espaces.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| espaces.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(l.into_iter()
                    .filter(|e| e.role == "animateur" && matches!(e.type_espace.as_str(), "cours" | "groupe" | "classe"))
                    .map(|e| (e.id.to_string(), e.libelle)));
                if options.len() == 1 {
                    view! { <p>"Vous n'animez aucun espace de classe ou de cours : créez-en un depuis la liste des documents."</p> }.into_any()
                } else {
                    view! { <Selection id="casier-espace" libelle="Classe ou cours" valeur=choisi options=options/> }.into_any()
                }
            }
        }}
        <ul class="documents__lignes">
            {move || eleves.get().into_iter().map(|(e, coche)| view! {
                <li><Case id=format!("casier-{}", e.eleve_id) libelle=e.nom_affiche coche=coche/></li>
            }).collect_view()}
        </ul>
        <Show when=move || sans_eleve.get()>
            <p>"Aucun élève dans cet espace aujourd'hui."</p>
        </Show>
        <ChampTexte id="casier-consigne" libelle="Consigne (facultative)" valeur=consigne/>
        <ChampTexte id="casier-date" libelle="À partir du (vide : tout de suite)" valeur=date genre="date"/>
        <Case id="casier-famille" libelle="Montrer aussi à la famille" coche=famille/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Remettre"</Bouton>
    }
}

/// Mes remises : qui a ouvert, relancer, retirer.
#[component]
pub(super) fn MesRemises() -> impl IntoView {
    let envois = LocalResource::new(|| async { session::client().casier_envois().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| envois.refetch()));
    view! {
        {move || envois.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <h2>"Remis à mes élèves"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ul class="documents__lignes">
                {l.into_iter().map(|e| view! { <Envoi e=e ecriture=ecriture/> }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn Envoi(e: EnvoiCasier, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let actifs = e.destinataires.iter().filter(|d| !d.retire).count();
    let ouverts = e
        .destinataires
        .iter()
        .filter(|d| !d.retire && d.ouvert_le.is_some())
        .count();
    let detail = RwSignal::new(false);
    let lignes = StoredValue::new(e.destinataires);
    view! {
        <li>
            <strong>{e.nom}</strong>
            <span class="documents__note">
                {format!("Disponible le {} · ouvert par {ouverts} sur {actifs}", date_complete(e.disponible_le))}
                {e.a_montrer_famille.then_some(" · visible des familles")}
                {e.consigne.map(|c| format!(" · {c}"))}
            </span>
            <span class="documents__actions">
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| detail.update(|v| *v = !*v))>"Détail"</Bouton>
                {(ouverts < actifs).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let n = session::client().casier_relancer(id).await?;
                        Ok(if n == 0 { "Tout le monde a déjà été relancé.".to_string() } else { format!("{n} élève(s) relancé(s).") })
                    }))>"Relancer"</Bouton>
                })}
                {(actifs > 0).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().casier_retirer(id, None).await?;
                        Ok("Remise retirée.".to_string())
                    }))>"Tout retirer"</Bouton>
                })}
            </span>
            <Show when=move || detail.get()>
                <ul class="documents__lignes">
                    {lignes.get_value().into_iter().map(|d| {
                        let rid = d.remise_id;
                        view! {
                            <li>
                                {d.nom_affiche}
                                <span class="documents__note">
                                    {if d.retire { "retiré".to_string() } else {
                                        d.ouvert_le.map(|o| format!("ouvert le {}", date_heure_paris(o))).unwrap_or_else(|| "pas encore ouvert".to_string())
                                    }}
                                </span>
                                {(!d.retire).then(|| view! {
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().casier_retirer(id, Some(rid)).await?;
                                        Ok("Remise retirée.".to_string())
                                    }))>"Retirer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </Show>
        </li>
    }
}

/// Le casier d'un élève (`enfant` absent : le mien). Rien n'est affiché tant qu'il est vide.
#[component]
pub fn CasierRecu(enfant: Option<Uuid>, titre: String) -> impl IntoView {
    let recu =
        LocalResource::new(move || async move { session::client().casier_recu(enfant).await });
    let titre = StoredValue::new(titre);
    view! {
        {move || match recu.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| recu.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <h2>{titre.get_value()}</h2>
                <ul class="documents__lignes">
                    {l.into_iter().map(|r| view! { <Recu r=r enfant=enfant/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Recu(r: RemiseRecue, enfant: Option<Uuid>) -> impl IntoView {
    let id = r.remise_id;
    let erreur = RwSignal::new(None::<String>);
    view! {
        <li>
            {if r.retire {
                view! { <span>{r.nom}" (retiré par l'expéditeur)"</span> }.into_any()
            } else {
                view! {
                    <button type="button" class="documents__lien" on:click=move |_| spawn_local(async move {
                        let r = match session::client().casier_lien(id, enfant).await {
                            Ok(l) => ouvrir_adresse(&session::client().adresse_signee(&l.url)),
                            Err(e) => Err(message_echec(e)),
                        };
                        erreur.set(r.err());
                    })>{r.nom}</button>
                }.into_any()
            }}
            <span class="documents__note">
                {format!("De {} · {}", r.de_nom, date_complete(r.recu_le))}
                {(enfant.is_none() && !r.ouvert && !r.retire).then_some(" · nouveau")}
                {r.consigne.map(|c| format!(" · {c}"))}
            </span>
            {move || erreur.get().map(|m| view! { <span role="alert" class="documents__note">{m}</span> })}
        </li>
    }
}
