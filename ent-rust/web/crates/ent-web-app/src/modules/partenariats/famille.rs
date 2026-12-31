//! `/web/mes-partenariats` : offres ouvertes aux enfants du compte et suivi des inscriptions.

use ent_web_api::types_partenariats::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    use_notifications, AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection,
    Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::geste;
use super::modele::{libelle_paiement, libelle_statut_inscription};
use super::public::Fiche;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn options_creneaux(dates: &[PartDateDto]) -> Vec<(String, String)> {
    dates
        .iter()
        .filter(|d| {
            d.nature == "creneau"
                && !d.annule
                && !d.passe
                && d.places.is_none_or(|p| d.pris < i64::from(p))
        })
        .map(|d| {
            (
                d.id.to_string(),
                format!("{} {}", date_heure_paris(d.debut), d.titre),
            )
        })
        .collect()
}

#[component]
pub fn PageMesPartenariats() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().mes_partenariats().await });
    let recharger = Callback::new(move |_| donnees.refetch());
    view! {
        <Title text="Partenariats"/>
        <EnTetePage titre="Partenariats" sous_titre="Offres proposées à vos enfants".to_string()/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des offres…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé aux comptes des familles."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(d)) => {
                let offres = StoredValue::new(d.offres.clone());
                view! {
                    {(d.offres.is_empty() && d.inscriptions.is_empty()).then(|| view! {
                        <EtatVide titre="Aucune offre" message="Rien n'est proposé à vos enfants pour le moment."/>
                    })}
                    {(!d.inscriptions.is_empty()).then(|| view! {
                        <section aria-labelledby="part-miennes">
                            <h2 id="part-miennes">"Mes inscriptions"</h2>
                            {d.inscriptions.into_iter().map(|i| {
                                let offre = offres.with_value(|l| l.iter().find(|o| o.offre.id == i.offre_id).map(|o| o.offre.clone()));
                                view! { <Inscription inscription=i offre=offre recharger=recharger/> }
                            }).collect_view()}
                        </section>
                    })}
                    {d.offres.into_iter().map(|o| view! { <Offre offre=o recharger=recharger/> }).collect_view()}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Inscription(
    inscription: PartInscriptionDto,
    offre: Option<PartPubliqueDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let i = inscription;
    let id = i.id;
    let active = matches!(i.statut.as_str(), "soumise" | "validee");
    let creneaux = offre
        .as_ref()
        .filter(|o| o.ouverte && active)
        .map(|o| options_creneaux(&o.dates))
        .unwrap_or_default();
    let choisi = offre.as_ref().and_then(|o| {
        o.dates
            .iter()
            .find(|d| Some(d.id) == i.creneau_id)
            .map(|d| format!("Créneau : {} {}", date_heure_paris(d.debut), d.titre))
    });
    let nouveau = RwSignal::new(
        i.creneau_id
            .map(|c| c.to_string())
            .or_else(|| creneaux.first().map(|c| c.0.clone()))
            .unwrap_or_default(),
    );
    let changer = Callback::new(move |_| {
        let c = nouveau.get_untracked().parse::<Uuid>().ok();
        geste(
            notifications,
            recharger,
            "Créneau enregistré.",
            async move { session::client().changer_creneau_partenariat(id, c).await },
        );
    });
    let confirmer = RwSignal::new(false);
    let annuler = Callback::new(move |_| {
        geste(
            notifications,
            recharger,
            "Inscription annulée.",
            async move { session::client().annuler_partenariat(id).await },
        )
    });
    view! {
        <article>
            <h3>{format!("{} : {}", i.eleve, i.offre)}</h3>
            <p>{format!("{} · {}", libelle_statut_inscription(&i.statut), libelle_paiement(&i.paiement))}</p>
            {choisi.map(|c| view! { <p>{c}</p> })}
            {(!i.note.is_empty()).then(|| view! { <p>{format!("Message de l'établissement : {}", i.note)}</p> })}
            {(!creneaux.is_empty()).then(|| view! {
                <Selection id=format!("part-cr-{id}") libelle="Changer de créneau" valeur=nouveau options=creneaux.clone()/>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=changer>"Choisir ce créneau"</Bouton>
            })}
            {active.then(|| view! {
                {move || if confirmer.get() {
                    view! {
                        <p role="alert">"Annuler cette inscription ?"</p>
                        <Bouton taille=Taille::Compacte on_click=annuler>"Oui, annuler"</Bouton>
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(false))>"Non"</Bouton>
                    }.into_any()
                } else {
                    view! { <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| confirmer.set(true))>"Annuler l'inscription"</Bouton> }.into_any()
                }}
            })}
        </article>
    }
}

#[component]
fn Offre(offre: PartOffreFamilleDto, recharger: Callback<()>) -> impl IntoView {
    let o = offre.offre;
    let peut = o.ouverte && !offre.enfants.is_empty() && o.places_restantes != Some(0);
    let titre = o.titre.clone();
    view! {
        <section class="pile">
            <h2>{titre}</h2>
            <details>
                <summary>"Détails"</summary>
                <Fiche offre=o.clone()/>
            </details>
            {peut.then(|| view! { <Formulaire offre=o enfants=offre.enfants recharger=recharger/> })}
        </section>
    }
}

#[component]
fn Formulaire(
    offre: PartPubliqueDto,
    enfants: Vec<PartEnfantDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let id = offre.id;
    let choix: Vec<(String, String)> = enfants
        .iter()
        .map(|e| (e.eleve_id.to_string(), e.prenom.clone()))
        .collect();
    let enfant = RwSignal::new(choix.first().map(|c| c.0.clone()).unwrap_or_default());
    let creneaux = options_creneaux(&offre.dates);
    let creneau = RwSignal::new(creneaux.first().map(|c| c.0.clone()).unwrap_or_default());
    let questions: Vec<(String, RwSignal<String>)> = offre
        .questions
        .iter()
        .map(|q| (q.clone(), RwSignal::new(String::new())))
        .collect();
    let reponses = StoredValue::new(questions.clone());
    let accepte = RwSignal::new(false);
    let signature = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let Ok(eleve_id) = enfant.get_untracked().parse::<Uuid>() else {
            notifications.info("Choisissez votre enfant.");
            return;
        };
        let b = PartInscrireBody {
            eleve_id,
            creneau_id: creneau.get_untracked().parse().ok(),
            reponses: reponses
                .get_value()
                .iter()
                .map(|(_, r)| r.get_untracked())
                .collect(),
            engagement_accepte: accepte.get_untracked(),
            signature: signature.get_untracked(),
            contact_email: email.get_untracked(),
        };
        geste(
            notifications,
            recharger,
            "Demande d'inscription envoyée.",
            async move { session::client().inscrire_partenariat(id, &b).await },
        );
    });
    let engagement = offre.engagement.clone();
    let signer = offre.signature_requise;
    view! {
        <details>
            <summary>"Inscrire un enfant"</summary>
            <Selection id=format!("part-enfant-{id}") libelle="Enfant" valeur=enfant options=choix/>
            {(!creneaux.is_empty()).then(|| view! {
                <Selection id=format!("part-creneau-{id}") libelle="Créneau" valeur=creneau options=creneaux.clone()/>
            })}
            {questions.into_iter().enumerate().map(|(n, (q, r))| view! {
                <ZoneTexte id=format!("part-q-{id}-{n}") libelle=q valeur=r requis=true/>
            }).collect_view()}
            {(!engagement.is_empty()).then(|| view! {
                <p>{engagement.clone()}</p>
                <Case id=format!("part-eng-{id}") libelle="J'accepte cet engagement" coche=accepte/>
            })}
            {signer.then(|| view! {
                <ChampTexte id=format!("part-sig-{id}") libelle="Signature : vos prénom et nom" valeur=signature requis=true/>
            })}
            <ChampTexte id=format!("part-mail-{id}") libelle="Adresse e-mail pour le suivi" valeur=email genre="email" autocomplete="email" requis=true/>
            <Bouton on_click=envoyer>"Envoyer la demande"</Bouton>
        </details>
    }
}
