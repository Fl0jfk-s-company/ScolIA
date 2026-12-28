//! `/web/rgpd/requisitions` : enregistrer une demande d'une autorité, noter ce qui est remis, clore.

use ent_web_api::conservation_types::{
    ConservationMotifReq, PieceJointeReq, RemiseRequisitionReq, RequisitionDto, RequisitionReq,
};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::{ChampPiece, GesteAvecMotif};
use super::modele::{date_saisie, le_jour, libelle_nature_remise, texte_recevable, NATURES_REMISE};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageRequisitions() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rgpd_requisitions().await }
    });
    let moteur = use_droits_moteur();
    let gerer =
        Memo::new(move |_| moteur.with(|m| m.a_etablissement("conservation.requisition.gerer")));
    view! {
        <Title text="Réquisitions"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Réquisitions".to_string()
            sous_titre="Quand une autorité demande un dossier, il est gardé jusqu'à la clôture.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        <Show when=move || gerer.get()>
            <Enregistrer ecriture=ecriture/>
        </Show>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réquisitions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune réquisition enregistrée"/> }.into_any(),
            Some(Ok(l)) => {
                let peut = gerer.get();
                view! {
                    <section class="classe-section" aria-labelledby="req-liste">
                        <h2 id="req-liste">"Réquisitions enregistrées"</h2>
                        {l.into_iter().map(|r| view! { <Requisition r=r peut=peut ecriture=ecriture/> }).collect_view()}
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Enregistrer(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let autorite = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let piece = RwSignal::new(None::<PieceJointeReq>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((eleve_id, _)) = eleve.get_untracked() else {
            return ecriture.erreur.set(Some("Choisissez un élève.".into()));
        };
        let (Some(autorite), Some(reference)) = (
            texte_recevable(&autorite.get_untracked(), 2, 200),
            texte_recevable(&reference.get_untracked(), 2, 120),
        ) else {
            return ecriture
                .erreur
                .set(Some("Donnez l'autorité et la référence.".into()));
        };
        let Some(recue_le) = date_saisie(&date.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Donnez la date de réception.".into()));
        };
        let Some(piece) = piece.get_untracked() else {
            return ecriture.erreur.set(Some("Joignez la réquisition.".into()));
        };
        let b = RequisitionReq {
            reference,
            autorite,
            recue_le,
            eleve_id,
            piece,
        };
        ecriture.lancer(async move {
            session::client().rgpd_requisition_enregistrer(&b).await?;
            Ok("Réquisition enregistrée. Le dossier est gardé.".to_string())
        });
    };
    view! {
        <details class="rgpd-carte">
            <summary>"Enregistrer une réquisition"</summary>
            <RechercheEleve id="req-eleve" libelle="Chercher l'élève"
                on_choisir=Callback::new(move |c| eleve.set(Some(c)))/>
            <p role="status">{move || eleve.get().map(|(_, n)| format!("Élève choisi : {n}"))}</p>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <ChampTexte id="req-autorite" libelle="Autorité qui demande" valeur=autorite requis=true/>
                <ChampTexte id="req-reference" libelle="Référence" valeur=reference requis=true/>
                <ChampTexte id="req-date" libelle="Reçue le" valeur=date genre="date" requis=true/>
                <ChampPiece id="req-piece" libelle="La réquisition (PDF ou image)" piece=piece/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Requisition(r: RequisitionDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let ouverte = r.etat != "close";
    let nature = RwSignal::new("extrait".to_string());
    let description = RwSignal::new(String::new());
    let noter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(description) = texte_recevable(&description.get_untracked(), 3, 500) else {
            return ecriture.erreur.set(Some(
                "Décrivez ce qui est remis, en 3 à 500 caractères.".into(),
            ));
        };
        let b = RemiseRequisitionReq {
            nature: nature.get_untracked(),
            description,
        };
        ecriture.lancer(async move {
            session::client().rgpd_requisition_remise(id, &b).await?;
            Ok("Remise notée.".to_string())
        });
    };
    let clore = Callback::new(move |motif: String| {
        ecriture.lancer(async move {
            session::client()
                .rgpd_requisition_clore(id, &ConservationMotifReq { motif })
                .await?;
            Ok("Réquisition close.".to_string())
        })
    });
    let natures = NATURES_REMISE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect::<Vec<_>>();
    let titre = format!("{} · {}", r.reference, r.libelle);
    let (etat, ton) = if ouverte {
        ("En cours", TonEtat::Info)
    } else {
        ("Close", TonEtat::Neutre)
    };
    let titre_remise = format!("Noter une remise : {}", r.reference);
    let titre_clore = format!("Clore : {}", r.reference);
    view! {
        <article class="rgpd-carte">
            <h3>{titre}" "<Badge libelle=etat ton=ton/></h3>
            <p>{format!("{}, reçue le {}.", r.autorite, le_jour(r.recue_le))}</p>
            {(!r.remises.is_empty()).then(|| view! {
                <ul>
                    {r.remises.iter().map(|x| view! {
                        <li>{format!("{} : {} ({})", date_heure_paris(x.remis_le), x.description,
                            libelle_nature_remise(&x.nature))}</li>
                    }).collect_view()}
                </ul>
            })}
            {(ouverte && peut).then(|| view! {
                <details>
                    <summary>{titre_remise}</summary>
                    <form class="rgpd-formulaire" novalidate on:submit=noter>
                        <Selection id=format!("req-nature-{id}") libelle="Ce qui est remis" valeur=nature options=natures/>
                        <ZoneTexte id=format!("req-description-{id}") libelle="Description" valeur=description requis=true/>
                        <div class="rgpd-carte__actions">
                            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                                "Noter la remise"
                            </Bouton>
                        </div>
                    </form>
                </details>
                <GesteAvecMotif id=format!("req-cloture-{id}") titre=titre_clore ecriture=ecriture on_valider=clore/>
            })}
        </article>
    }
}
