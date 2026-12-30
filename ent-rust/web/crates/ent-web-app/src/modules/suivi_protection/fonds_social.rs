//! Socle 36, lot SO6 : fonds social. `/web/suivi/fonds-social` (personnel) : budget de l'exercice (agrégats) et décisions à appliquer
//! (le gestionnaire voit l'identité à ce seul moment). `/web/suivi/aides` : les demandes d'aide de la famille et leur état.
//! La commission ne travaille que sur des dossiers anonymes (serveur). Le serveur décide des droits ; un refus s'affiche tel quel.

use ent_web_ui::{Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{etat_aide_libelle, libelle_nature_aide, montant_euros};
use super::modele_social::{centimes, NATURES};
use super::GardePersonnel;
use crate::composants_metier::choix_enfant::{enfant_choisi, ChoixEnfant};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageFondsSocial() -> impl IntoView {
    view! {
        <Title text="Fonds social"/>
        <GardePersonnel titre="Fonds social" sous_titre="Budget de l'exercice et décisions à appliquer.">
            <super::social::AidesAServir/>
            <ContenuFonds/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuFonds() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let budget = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_fonds_budget().await }
    });
    let a_appliquer = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_fonds_a_appliquer().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="fs-budget-titre">
            <h2 id="fs-budget-titre">"Budget"</h2>
            {move || match budget.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(_)) => view! { <EtatVide titre="Budget indisponible" message="Vous n'avez pas accès au budget du fonds."/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun exercice" message="Aucun exercice n'est ouvert."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|b| view! {
                        <li>{format!(
                            "{} : cantine {} sur {}, autres aides {} sur {}, appliqué {}",
                            b.annee,
                            montant_euros(b.engage_cantine_centimes), montant_euros(b.credit_cantine_centimes),
                            montant_euros(b.engage_general_centimes), montant_euros(b.credit_general_centimes),
                            montant_euros(b.applique_centimes))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
        <super::fonds_gestion::FondsGestion version=version ecriture=ecriture/>
        <section aria-labelledby="fs-appliquer-titre">
            <h2 id="fs-appliquer-titre">"Décisions à appliquer"</h2>
            {move || match a_appliquer.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <p class="texte-attenue">"L'application des aides revient à une autre personne."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_appliquer.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à appliquer" message="Aucune décision n'attend d'être appliquée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|d| {
                        let id = d.decision_id;
                        let facture = RwSignal::new(String::new());
                        let options: Vec<(String, String)> = std::iter::once((String::new(), "Hors facture".to_string()))
                            .chain(d.factures.iter()
                                .filter(|f| f.restant_centimes >= d.montant_accorde_centimes)
                                .map(|f| (f.facture_id.to_string(), format!(
                                    "{} · {} · reste {}", f.numero, f.foyer, montant_euros(f.restant_centimes)))))
                            .collect();
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("{} (dossier {}) : {} ({})", d.eleve_nom, d.numero_anonyme, montant_euros(d.montant_accorde_centimes), libelle_nature_aide(&d.nature_code))}</p>
                                <Selection id=format!("fs-fac-{id}") libelle="Facture à créditer" valeur=facture options=options/>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    let f = uuid::Uuid::parse_str(&facture.get_untracked()).ok();
                                    ecriture.lancer(async move {
                                        session::client().suivi_fonds_appliquer(id, f).await
                                            .map(|()| match f {
                                                Some(_) => "Aide appliquée : un avoir au libellé neutre attend son émission.",
                                                None => "Aide notée comme appliquée, sans facture.",
                                            }.to_string())
                                    });
                                })>"Appliquer"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Les demandes d'aide de la famille connectée.
#[component]
pub fn PageMesAides() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_fonds_mes_aides().await }
    });
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        <Title text="Mes demandes d'aide"/>
        <EnTetePage titre="Mes demandes d'aide".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match enfants.get() {
            Some(Ok(l)) if !l.is_empty() => view! { <Demander enfants=l ecriture=ecriture/> }.into_any(),
            _ => ().into_any(),
        }}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Vous n'avez fait aucune demande d'aide."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|a| view! {
                    <li class="jvs-ligne">
                        <p>{format!("{} · {} · demandé le {}", a.numero_anonyme, libelle_nature_aide(&a.nature_code), date_heure_paris(a.deposee_le))}</p>
                        <p>{format!("{}{}", etat_aide_libelle(&a.etat),
                            a.montant_accorde_centimes.map(|m| format!(" : {}", montant_euros(m))).unwrap_or_default())}</p>
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

/// Demande d'aide d'un responsable pour son enfant ; le serveur vérifie l'autorité parentale et l'exercice ouvert.
#[component]
fn Demander(enfants: Vec<ent_web_api::Enfant>, ecriture: Ecriture) -> impl IntoView {
    let choisi = RwSignal::new(
        enfant_choisi(&enfants, None)
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let nature = RwSignal::new("cantine".to_string());
    let montant = RwSignal::new(String::new());
    let envoyer = move |_| {
        let Ok(eleve) = uuid::Uuid::parse_str(&choisi.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez l'enfant.".into()));
            return;
        };
        match centimes(&montant.get_untracked()) {
            Ok(m) if m > 0 => {
                let n = nature.get_untracked();
                ecriture.lancer(async move {
                    let numero = session::client().suivi_fonds_deposer(eleve, &n, m).await?;
                    montant.try_set(String::new());
                    Ok(format!("Demande {numero} envoyée à l'assistante sociale."))
                });
            }
            Ok(_) => ecriture
                .erreur
                .set(Some("Le montant doit être positif.".into())),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <section aria-labelledby="aide-demander-titre">
            <h2 id="aide-demander-titre">"Demander une aide"</h2>
            <ChoixEnfant enfants=enfants choisi=choisi/>
            <Selection id="aide-nature" libelle="Pour" valeur=nature
                options={NATURES.iter().map(|c| (c.to_string(), libelle_nature_aide(c).to_string())).collect::<Vec<_>>()}/>
            <ChampTexte id="aide-montant" libelle="Montant demandé (euros)" valeur=montant requis=true/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer la demande"</Bouton>
        </section>
    }
}
