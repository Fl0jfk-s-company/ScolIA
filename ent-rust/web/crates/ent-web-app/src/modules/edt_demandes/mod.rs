//! Demandes des professeurs (socle 10, T13) : « Mes demandes » (suivre, retirer, répondre à un échange proposé) et « File de
//! l'adjoint » (accepter, refuser avec motif, régler l'auto-acceptation des changements de salle).
//! Routes `/edt/demandes…`. Les droits, les contrôles du réel et l'application sont décidés par le serveur ; ici, aucune règle.
//! Le dépôt part d'une vraie séance : le professeur choisit le jour, puis son cours.

mod depot;
pub mod modele;

use ent_web_api::{DemandeApi, ResultatDemandeApi};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    libelle_conflit, libelle_etat, libelle_nature, peut_annuler, peut_repondre, resume, ton_etat,
    trier, valider_refus,
};

#[component]
pub fn PageMesDemandesEdt() -> impl IntoView {
    let ctx = session::use_session();
    view! {
        <Title text="Mes demandes d'emploi du temps"/>
        <EnTetePage
            titre="Mes demandes d'emploi du temps".to_string()
            sous_titre="Déplacements, échanges, salles et rattrapages que vous avez demandés, et échanges qu'un collègue vous propose.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => view! { <MesDemandes moi=moi.user_id/> }.into_any(),
        }}
    }
}

#[component]
fn MesDemandes(moi: Uuid) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().edt_mes_demandes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <depot::NouvelleDemande moi=moi deposee=Callback::new(move |_| liste.refetch())/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide
                    titre="Aucune demande"
                    message="Vous n'avez rien demandé. Utilisez « Nouvelle demande » ci-dessus."
                />
            }
            .into_any(),
            Some(Ok(l)) => view! {
                <ul class="edtd-liste">
                    {trier(l, moi)
                        .into_iter()
                        .map(|d| view! { <CarteMaDemande demande=d moi=moi ecriture=ecriture/> })
                        .collect_view()}
                </ul>
            }
            .into_any(),
        }}
    }
}

#[component]
fn CarteMaDemande(demande: DemandeApi, moi: Uuid, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let annuler = peut_annuler(&demande, moi);
    let repondre = peut_repondre(&demande, moi);
    let reponse = move |accepte: bool| {
        ecriture.lancer(async move {
            session::client().edt_repondre_echange(id, accepte).await?;
            Ok(if accepte {
                "Échange accepté : l'adjoint va le traiter.".to_string()
            } else {
                "Échange refusé : rien ne change.".to_string()
            })
        });
    };
    view! {
        <li class="edtd-carte">
            <p class="edtd-carte__titre">{libelle_nature(&demande.nature)}</p>
            <p class="edtd-carte__resume">{resume(&demande)}</p>
            {demande.precisions.iter().map(|p| view! { <p>{p.clone()}</p> }).collect_view()}
            <p>
                <Badge libelle=libelle_etat(&demande.etat) ton=ton_etat(&demande.etat)/>
                {demande.auto.then(|| view! { <Badge libelle="Acceptée automatiquement" ton=ent_web_ui::TonEtat::Info/> })}
            </p>
            {demande.raison.clone().map(|r| view! { <p class="texte-attenue">{format!("Raison : {r}")}</p> })}
            {demande.decision_motif.clone().map(|m| view! { <p class="edtd-carte__motif">{format!("Motif de la décision : {m}")}</p> })}
            <div class="edtd-actions">
                {repondre.then(|| view! {
                    <Bouton on_click=Callback::new(move |_| reponse(true)) en_cours=ecriture.en_cours>"Accepter l'échange"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| reponse(false)) en_cours=ecriture.en_cours>"Refuser"</Bouton>
                })}
                {annuler.then(|| view! {
                    <Bouton
                        variante=Variante::Discret
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().edt_annuler_demande(id).await?;
                                Ok("Demande retirée.".to_string())
                            });
                        })
                    >
                        "Retirer ma demande"
                    </Bouton>
                })}
            </div>
        </li>
    }
}

#[component]
pub fn PageFileDemandesEdt() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().edt_file_demandes(None).await });
    let reglage = LocalResource::new(|| async { session::client().edt_reglage_salle_auto().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        reglage.refetch();
    }));
    // Conflits renvoyés par la dernière acceptation bloquée : la demande reste en attente.
    let blocage = RwSignal::new(None::<ResultatDemandeApi>);
    view! {
        <Title text="Demandes des professeurs"/>
        <EnTetePage
            titre="Demandes des professeurs".to_string()
            sous_titre="Acceptez en un geste : les contrôles de l'emploi du temps sont refaits à l'acceptation.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || blocage.get().map(|r| view! {
            <Alerte niveau=Niveau::Erreur titre="Demande non appliquée : elle reste en attente.".to_string()>
                <ul>{r.conflits.iter().map(|c| view! { <li>{libelle_conflit(c)}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien à traiter" message="Aucune demande n'attend votre décision."/>
            }
            .into_any(),
            Some(Ok(l)) => view! {
                <p class="texte-attenue" role="status">{format!("{} demande(s) à traiter.", l.len())}</p>
                <ul class="edtd-liste">
                    {l.into_iter().map(|d| view! { <CarteAdjoint demande=d ecriture=ecriture blocage=blocage/> }).collect_view()}
                </ul>
            }
            .into_any(),
        }}
        <section class="edtd-reglage" aria-labelledby="edtd-reglage-titre">
            <h2 id="edtd-reglage-titre" class="vs-section-titre">"Auto-acceptation"</h2>
            {move || match reglage.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement du réglage…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
                Some(Ok(actif)) => view! { <Reglage actif=actif ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Reglage(actif: bool, ecriture: Ecriture) -> impl IntoView {
    view! {
        <p>
            {if actif {
                "Les changements de salle sans aucun conflit sont acceptés tout seuls. Les déplacements, rattrapages et échanges passent toujours par vous."
            } else {
                "Toutes les demandes, y compris les changements de salle, attendent votre décision."
            }}
        </p>
        <Bouton
            variante=Variante::Secondaire
            en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let n = session::client().edt_regler_salle_auto(!actif).await?;
                    Ok(if n { "Auto-acceptation des changements de salle activée.".to_string() } else { "Auto-acceptation désactivée.".to_string() })
                });
            })
        >
            {if actif { "Désactiver l'auto-acceptation" } else { "Activer l'auto-acceptation" }}
        </Bouton>
    }
}

#[component]
fn CarteAdjoint(
    demande: DemandeApi,
    ecriture: Ecriture,
    blocage: RwSignal<Option<ResultatDemandeApi>>,
) -> impl IntoView {
    let id = demande.id;
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champ = format!("edtd-motif-{id}");
    let accepter = Callback::new(move |_| {
        blocage.set(None);
        ecriture.lancer(async move {
            let r = session::client()
                .edt_decider_demande(id, true, None)
                .await?;
            if r.demande.nature == "echange" && r.demande.etat == "acceptee" {
                Ok("Échange accepté : déplacez maintenant les deux séances dans l'emploi du temps.".to_string())
            } else if r.appliquee || r.demande.etat == "acceptee" {
                Ok("Demande acceptée.".to_string())
            } else {
                blocage.set(Some(r));
                Ok("Demande non appliquée : elle reste en attente.".to_string())
            }
        });
    });
    let refuser = Callback::new(move |_| match valider_refus(&motif.get_untracked()) {
        Ok(m) => {
            erreur.set(None);
            blocage.set(None);
            ecriture.lancer(async move {
                session::client()
                    .edt_decider_demande(id, false, Some(&m))
                    .await?;
                Ok("Demande refusée : le professeur reçoit votre motif.".to_string())
            });
        }
        Err(m) => erreur.set(Some(m)),
    });
    view! {
        <li class="edtd-carte">
            <p class="edtd-carte__titre">{libelle_nature(&demande.nature)}</p>
            <p class="edtd-carte__resume">{resume(&demande)}</p>
            {demande.precisions.iter().map(|p| view! { <p>{p.clone()}</p> }).collect_view()}
            <p><Badge libelle=libelle_etat(&demande.etat) ton=ton_etat(&demande.etat)/></p>
            {demande.raison.clone().map(|r| view! { <p class="texte-attenue">{format!("Raison du professeur : {r}")}</p> })}
            <div class="edtd-actions">
                <Bouton on_click=accepter en_cours=ecriture.en_cours>"Accepter"</Bouton>
            </div>
            <ChampTexte
                id=champ
                libelle="Motif en cas de refus"
                valeur=motif
                erreur=Signal::derive(move || erreur.get())
            />
            <div class="edtd-actions">
                <Bouton variante=Variante::Danger on_click=refuser en_cours=ecriture.en_cours>"Refuser avec ce motif"</Bouton>
            </div>
        </li>
    }
}
