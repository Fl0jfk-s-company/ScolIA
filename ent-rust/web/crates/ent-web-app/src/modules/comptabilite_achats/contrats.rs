//! Contrats et abonnements (CG4a) : `/web/comptabilite/contrats`. Liste, échéances, résiliation avec motif, passage d'une
//! échéance en commande, nouveau contrat. Droits et règles sont ceux du serveur (`achats.commander` pour écrire ;
//! `achats.commander`, `achats.valider` ou `budget.voter` pour lire). Aucune donnée d'élève ni de famille.

use ent_types::comptabilite_achats::{ContratDetailDto, ContratDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use super::ActionMotif;
use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_CONTRATS: &str = "/web/comptabilite/contrats";

#[component]
pub fn PageContrats() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Contrats et abonnements"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Contrats et abonnements".to_string()
            sous_titre="Maintenance, location, abonnements : échéances à commander et date limite pour résilier.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !(moteur.get().a("achats.commander") || moteur.get().a("achats.valider") || moteur.get().a("budget.voter")) => {
                view! { <AccesRefuse message="Cette page est réservée aux achats et au budget."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisi = RwSignal::new(None::<Uuid>);
    let contrats = LocalResource::new(|| async { session::client().cg_contrats().await });
    let a_echoir =
        LocalResource::new(|| async { session::client().cg_contrats_a_echoir(90).await });
    let detail = LocalResource::new(move || {
        let id = choisi.get();
        async move {
            match id {
                Some(id) => session::client().cg_contrat(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        contrats.refetch();
        a_echoir.refetch();
        detail.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match a_echoir.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <Alerte niveau=Niveau::Avertissement titre=format!(
                    "{} contrat{} à résilier ou à renégocier dans les 90 jours : {}.",
                    l.len(),
                    if l.len() > 1 { "s" } else { "" },
                    l.iter().map(|c| format!("{} (avant le {})", c.objet, c.date_limite_resiliation.format("%d/%m/%Y"))).collect::<Vec<_>>().join(" ; ")
                )/>
            }.into_any(),
            _ => ().into_any(),
        }}
        <section aria-labelledby="ct-liste">
            <h2 id="ct-liste" class="vs-section-titre">"Contrats"</h2>
            {move || match contrats.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des contrats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contrats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun contrat" message="Un contrat d'entretien ou un abonnement se saisit ci-dessous : ses échéances sont calculées."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| view! { <LigneContrat c=c choisi=choisi/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du contrat…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(d))) => view! { <DetailContrat d=d ecriture=ecriture/> }.into_any(),
        }}
        {move || moteur.get().a("achats.commander").then(|| view! { <NouveauContrat ecriture=ecriture/> })}
    }
}

#[component]
fn LigneContrat(c: ContratDto, choisi: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = c.id;
    let ton = if c.etat == "actif" {
        TonEtat::Ok
    } else {
        TonEtat::Neutre
    };
    view! {
        <li class="voy-ligne">
            <Badge libelle=libelle_etat_contrat(&c.etat) ton=ton/>
            " "{phrase_contrat(&c)}" "
            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Voir le contrat {}", c.numero)
                on_click=Callback::new(move |_| choisi.set(Some(id)))>"Voir"</Bouton>
        </li>
    }
}

#[component]
fn DetailContrat(d: ContratDetailDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = d.contrat.id;
    let actif = d.contrat.etat == "actif";
    let titre = format!("Contrat {} · {}", d.contrat.numero, d.contrat.objet);
    let motif_resiliation = d.contrat.resilie_motif.clone();
    view! {
        <section aria-labelledby="ct-detail">
            <h2 id="ct-detail" class="vs-section-titre">{titre}</h2>
            <p>{phrase_contrat(&d.contrat)}</p>
            {motif_resiliation.map(|m| view! { <p class="texte-attenue">{format!("Résilié : {m}")}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {d.echeances.iter().map(|e| {
                    let echeance = e.id;
                    let prevue = e.etat == "prevue";
                    view! {
                        <li class="voy-ligne">
                            {format!("{} · {} HT · {}", e.date_echeance.format("%d/%m/%Y"), euros(e.montant_ht_centimes), libelle_etat_echeance(&e.etat))}
                            {(prevue && actif && moteur.get().a("achats.commander")).then(|| view! {
                                " "
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                    libelle_accessible=format!("Commander l'échéance du {}", e.date_echeance.format("%d/%m/%Y"))
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let c = session::client().cg_commander_echeance(id, echeance).await?;
                                            Ok(format!("Échéance commandée : {}.", c.commande.numero))
                                        });
                                    })>"Commander"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {(actif && moteur.get().a("achats.commander")).then(|| view! {
                <ActionMotif id=format!("ct-res-{id}") libelle_bouton="Résilier le contrat" libelle_motif="Motif de la résiliation" ecriture=ecriture
                    action=Callback::new(move |motif: String| {
                        ecriture.lancer(async move {
                            session::client().cg_resilier_contrat(id, &motif).await?;
                            Ok("Contrat résilié : les échéances restantes sont annulées.".to_string())
                        });
                    })/>
            })}
        </section>
    }
}

#[component]
fn NouveauContrat(ecriture: Ecriture) -> impl IntoView {
    let fournisseurs =
        LocalResource::new(|| async { session::client().cg_fournisseurs(None, None).await });
    let fournisseur = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let periodicite = RwSignal::new("mensuelle".to_string());
    let montant = RwSignal::new(String::new());
    let tva = RwSignal::new("20".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let tacite = RwSignal::new(true);
    let preavis = RwSignal::new(String::new());
    let envoyer = move || match composer_contrat(
        &fournisseur.get_untracked(),
        &objet.get_untracked(),
        &compte.get_untracked(),
        &periodicite.get_untracked(),
        &montant.get_untracked(),
        &tva.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
        tacite.get_untracked(),
        &preavis.get_untracked(),
    ) {
        Err(m) => ecriture.erreur.set(Some(m)),
        Ok(b) => ecriture.lancer(async move {
            let c = session::client().cg_creer_contrat(&b).await?;
            Ok(format!(
                "Contrat {} créé, {} échéances prévues.",
                c.contrat.numero,
                c.echeances.len()
            ))
        }),
    };
    let options_periodicite: Vec<(String, String)> = PERIODICITES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section aria-labelledby="ct-nouveau">
            <h2 id="ct-nouveau" class="vs-section-titre">"Nouveau contrat"</h2>
            {move || match fournisseurs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des fournisseurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fournisseurs.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l.iter().filter(|f| f.etat == "actif")
                        .map(|f| (f.id.to_string(), format!("{} · {}", f.numero, f.raison_sociale))).collect();
                    let options_periodicite = options_periodicite.clone();
                    view! {
                        <form on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                            <Selection id="ct-fournisseur" libelle="Fournisseur" valeur=fournisseur options=options requis=true/>
                            <ChampTexte id="ct-objet" libelle="Objet du contrat" valeur=objet requis=true/>
                            <ChampTexte id="ct-compte" libelle="Compte de charge (ex. 6135)" valeur=compte inputmode="numeric" requis=true/>
                            <Selection id="ct-periodicite" libelle="Périodicité" valeur=periodicite options=options_periodicite requis=true/>
                            <ChampTexte id="ct-montant" libelle="Montant d'une échéance (€ HT)" valeur=montant inputmode="decimal" requis=true/>
                            <ChampTexte id="ct-tva" libelle="TVA en % (0 pour une assurance ou un contrat sans TVA)" valeur=tva inputmode="decimal" requis=true/>
                            <ChampTexte id="ct-debut" libelle="Début" valeur=debut genre="date" requis=true/>
                            <ChampTexte id="ct-fin" libelle="Fin" valeur=fin genre="date" requis=true/>
                            <Case id="ct-tacite" libelle="Reconduction tacite" coche=tacite/>
                            <ChampTexte id="ct-preavis" libelle="Préavis de résiliation en jours (facultatif)" valeur=preavis inputmode="numeric"/>
                            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer le contrat"</Bouton>
                        </form>
                    }.into_any()
                }
            }}
        </section>
    }
}
