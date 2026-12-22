//! Pouvoirs de signature et délégations par objet (socle 6, lot P6, PRS-80 à PRS-84) :
//! `/web/personnels/signature`. Tout le personnel voit ses pouvoirs et peut déléguer sa signature (le serveur refuse
//! de déléguer ce qu'on ne détient pas) ; `delegations.gerer` ou `signature.habiliter` ouvrent la liste des
//! délégations ; `signature.habiliter` (chef d'établissement) ouvre les habilitations et l'intérim de direction.
//! Le serveur reste l'autorité (anti-escalade, intérim sans gouvernance des rôles) ; l'écran n'applique aucune règle.

pub mod modele;

use std::collections::HashMap;

use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_delegations::{DelegationObjetDto, HabilitationDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    deleguer_signature, formule_par_defaut, habiliter, libelle_etat_delegation, libelle_objet,
    nom_agent, noms_agents, options_agents, options_motifs, organiser_interim, phrase_habilitation,
    phrase_periode, revocable, SaisiePouvoir,
};

#[component]
pub fn PagePouvoirsSignature() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Pouvoirs de signature"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Pouvoirs de signature".to_string()
            sous_titre="Qui peut signer quoi, pour qui, et jusqu'à quand.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let agents =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match agents.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let m = moteur.get();
                let habiliter_droit = m.peut_habiliter_signature();
                let voir_delegations = habiliter_droit || m.peut_gerer_delegations();
                view! {
                    <MesPouvoirs version=version/>
                    <FormulaireDelegation agents=a.clone() ecriture=ecriture/>
                    {voir_delegations.then(|| view! { <Delegations agents=a.clone() version=version ecriture=ecriture peut_revoquer=m.peut_gerer_delegations()/> })}
                    {habiliter_droit.then(|| view! {
                        <Habilitations agents=a.clone() version=version ecriture=ecriture/>
                        <FormulaireInterim agents=a ecriture=ecriture/>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn MesPouvoirs(version: RwSignal<u32>) -> impl IntoView {
    let pouvoirs = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().mes_pouvoirs_signature().await }
    });
    view! {
        <section class="psg-section" aria-labelledby="psg-moi">
            <h2 id="psg-moi" class="vs-section-titre">"Mes pouvoirs de signature"</h2>
            {move || match pouvoirs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pouvoirs.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let actifs: Vec<HabilitationDto> = l.into_iter().filter(|h| h.active && !h.revoquee).collect();
                    if actifs.is_empty() {
                        view! { <EtatVide titre="Aucun pouvoir délégué" message="Vous ne signez que ce que votre fonction vous permet de signer."/> }.into_any()
                    } else {
                        view! {
                            <ul class="psg-liste">
                                {actifs.into_iter().map(|h| {
                                    let phrase = phrase_habilitation(&h, "Vous");
                                    view! { <li class="psg-ligne">{phrase}</li> }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}

fn champs_communs(
    prefixe: &'static str,
    s: RwSignal<SaisiePouvoir>,
    agents: Vec<AgentResumeDto>,
    avec_natures: bool,
    fin_requise: bool,
    avec_motif: bool,
) -> impl IntoView {
    let personne = RwSignal::new(String::new());
    let natures = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new("autre".to_string());
    let formule = RwSignal::new(String::new());
    // La saisie suit les champs : le bouton lit un seul signal.
    Effect::new(move |_| {
        s.set(SaisiePouvoir {
            personne: personne.get(),
            natures: natures.get(),
            du: du.get(),
            au: au.get(),
            motif: motif.get(),
            formule: formule.get(),
        });
    });
    view! {
        <Selection id=format!("{prefixe}-personne") libelle="Personne concernée" valeur=personne options=options_agents(&agents) requis=true/>
        {avec_natures.then(|| view! {
            <ChampTexte
                id=format!("{prefixe}-natures")
                libelle="Natures de documents"
                valeur=natures
                requis=true
                aide="Codes séparés par des virgules, ex. certificat_scolarite, attestation_inscription."
            />
        })}
        <ChampTexte id=format!("{prefixe}-du") libelle="À partir du (facultatif)" valeur=du genre="date" aide="Sans date : aujourd'hui."/>
        <ChampTexte
            id=format!("{prefixe}-au")
            libelle=if fin_requise { "Jusqu'au" } else { "Jusqu'au (facultatif)" }
            valeur=au
            genre="date"
            requis=fin_requise
            aide=if fin_requise { "Une délégation est toujours limitée dans le temps." } else { "Sans date : permanente." }
        />
        {avec_motif.then(|| view! {
            <Selection id=format!("{prefixe}-motif") libelle="Motif" valeur=motif options=options_motifs()/>
        })}
        <ChampTexte
            id=format!("{prefixe}-formule")
            libelle="Formule sous la signature (facultatif)"
            valeur=formule
            aide=format!("Vide : signature en son nom propre. Usuel : « {} ».", formule_par_defaut())
        />
    }
}

#[component]
fn FormulaireDelegation(agents: Vec<AgentResumeDto>, ecriture: Ecriture) -> impl IntoView {
    let s = RwSignal::new(SaisiePouvoir::default());
    let envoyer = move |_| match deleguer_signature(&s.get_untracked()) {
        Err(m) => ecriture.erreur.set(Some(m)),
        Ok(corps) => ecriture.lancer(async move {
            session::client().deleguer_signature(&corps).await?;
            Ok("Signature déléguée.".to_string())
        }),
    };
    view! {
        <section class="psg-section" aria-labelledby="psg-deleguer">
            <h2 id="psg-deleguer" class="vs-section-titre">"Déléguer ma signature"</h2>
            <p class="texte-attenue">
                "Vous ne pouvez déléguer que les natures que vous signez vous-même, et le délégataire ne peut pas les déléguer à son tour. La délégation prend fin à la date indiquée."
            </p>
            <fieldset class="psg-champs">
                <legend>"Nouvelle délégation de signature"</legend>
                {champs_communs("psg-del", s, agents, true, true, true)}
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(envoyer)>"Déléguer"</Bouton>
            </fieldset>
        </section>
    }
}

#[component]
fn FormulaireInterim(agents: Vec<AgentResumeDto>, ecriture: Ecriture) -> impl IntoView {
    let s = RwSignal::new(SaisiePouvoir::default());
    let envoyer = move |_| match organiser_interim(&s.get_untracked()) {
        Err(m) => ecriture.erreur.set(Some(m)),
        Ok(corps) => ecriture.lancer(async move {
            session::client().organiser_interim(&corps).await?;
            Ok("Intérim de direction organisé.".to_string())
        }),
    };
    view! {
        <section class="psg-section" aria-labelledby="psg-interim">
            <h2 id="psg-interim" class="vs-section-titre">"Organiser l'intérim de direction"</h2>
            <p class="texte-attenue">
                "Pendant l'intérim, la personne choisie exerce les droits du chef d'établissement et signe toutes les natures de documents, à l'exception de la gestion des rôles, de la politique de sécurité, des délégations et des habilitations."
            </p>
            <fieldset class="psg-champs">
                <legend>"Nouvel intérim"</legend>
                {champs_communs("psg-int", s, agents, false, true, true)}
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(envoyer)>"Organiser l'intérim"</Bouton>
            </fieldset>
        </section>
    }
}

#[component]
fn Delegations(
    agents: Vec<AgentResumeDto>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
    peut_revoquer: bool,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().delegations_par_objet().await }
    });
    let noms = StoredValue::new(noms_agents(&agents));
    let a_revoquer = RwSignal::new(None::<(Uuid, String)>);
    let ouvert = RwSignal::new(false);
    let confirmer = Callback::new(move |_| {
        if let Some((id, nom)) = a_revoquer.get_untracked() {
            ecriture.lancer(async move {
                session::client().revoquer_delegation(id).await?;
                Ok(format!("Délégation à {nom} révoquée."))
            });
        }
    });
    let message = Signal::derive(move || match a_revoquer.get() {
        Some((_, nom)) => format!("Révoquer la délégation accordée à {nom} ?"),
        None => String::new(),
    });
    view! {
        <section class="psg-section" aria-labelledby="psg-delegations">
            <h2 id="psg-delegations" class="vs-section-titre">"Délégations de l'établissement"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des délégations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune délégation" message="Aucune délégation par objet n'a été accordée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="psg-liste">
                        {l.into_iter().map(|d| view! { <LigneDelegation d=d noms=noms a_revoquer=a_revoquer ouvert=ouvert peut_revoquer=peut_revoquer/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <ConfirmationDetaillee
            ouvert=ouvert
            id="psg-revoquer"
            titre="Révoquer la délégation"
            message=message
            rappel=Signal::derive(|| "Ce que la délégation a produit (mission copiée, pouvoir de signature) est fermé immédiatement.".to_string())
            libelle_confirmer="Révoquer"
            danger=true
            on_confirmer=confirmer
        />
    }
}

#[component]
fn LigneDelegation(
    d: DelegationObjetDto,
    noms: StoredValue<HashMap<Uuid, String>>,
    a_revoquer: RwSignal<Option<(Uuid, String)>>,
    ouvert: RwSignal<bool>,
    peut_revoquer: bool,
) -> impl IntoView {
    let (etat, ton) = libelle_etat_delegation(&d.etat);
    let delegant = nom_agent(&noms.get_value(), d.delegant_agent_id);
    let delegataire = nom_agent(&noms.get_value(), d.delegataire_agent_id);
    let periode = phrase_periode(d.du, Some(d.au));
    let phrase = format!(
        "{} : {delegant} → {delegataire}, {periode}",
        libelle_objet(&d.objet)
    );
    let id = d.id;
    let vivante = revocable(&d);
    let pour = delegataire.clone();
    view! {
        <li class="psg-ligne" aria-label=phrase.clone()>
            <strong>{libelle_objet(&d.objet)}</strong>
            <span>{format!(" : {delegant} → {delegataire}")}</span>
            <span class="texte-attenue">{format!(" · {periode}")}</span>
            <Badge libelle=etat ton=ton/>
            {(peut_revoquer && vivante).then(|| {
                let pour = pour.clone();
                view! {
                    <Bouton variante=Variante::Danger taille=Taille::Compacte libelle_accessible=format!("Révoquer la délégation à {pour}")
                        on_click=Callback::new(move |_| {
                            a_revoquer.set(Some((id, pour.clone())));
                            ouvert.set(true);
                        })>"Révoquer"</Bouton>
                }
            })}
        </li>
    }
}

#[component]
fn Habilitations(
    agents: Vec<AgentResumeDto>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().habilitations_signature().await }
    });
    let noms = StoredValue::new(noms_agents(&agents));
    let s = RwSignal::new(SaisiePouvoir::default());
    let envoyer = move |_| match habiliter(&s.get_untracked()) {
        Err(m) => ecriture.erreur.set(Some(m)),
        Ok(corps) => ecriture.lancer(async move {
            session::client().habiliter_signature(&corps).await?;
            Ok("Habilitation accordée.".to_string())
        }),
    };
    view! {
        <section class="psg-section" aria-labelledby="psg-habilitations">
            <h2 id="psg-habilitations" class="vs-section-titre">"Habilitations à signer"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des habilitations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune habilitation" message="Personne n'est habilité à signer en dehors de sa fonction."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="psg-liste">
                        {l.into_iter().map(|h| {
                            let nom = h.agent_nom.clone().unwrap_or_else(|| nom_agent(&noms.get_value(), Some(h.agent_id)));
                            let phrase = phrase_habilitation(&h, &nom);
                            let id = h.id;
                            let retirable = h.origine == "habilitation" && !h.revoquee;
                            let pour = nom.clone();
                            view! {
                                <li class="psg-ligne">
                                    <span>{phrase}</span>
                                    {retirable.then(|| {
                                        let pour = pour.clone();
                                        view! {
                                            <Bouton variante=Variante::Danger taille=Taille::Compacte libelle_accessible=format!("Retirer l'habilitation de {pour}")
                                                on_click=Callback::new(move |_| {
                                                    let nom = pour.clone();
                                                    ecriture.lancer(async move {
                                                        session::client().retirer_habilitation(id).await?;
                                                        Ok(format!("Habilitation de {nom} retirée."))
                                                    });
                                                })>"Retirer"</Bouton>
                                        }
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <fieldset class="psg-champs">
                <legend>"Habiliter une personne"</legend>
                <p class="texte-attenue">{format!("Une habilitation permanente n'a pas de date de fin. La formule usuelle d'un délégataire est « {} ».", formule_par_defaut())}</p>
                {champs_communs("psg-hab", s, agents, true, false, false)}
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(envoyer)>"Habiliter"</Bouton>
            </fieldset>
        </section>
    }
}
