//! Liste des participants envoyée à un transporteur ou un hébergeur : l'organisateur la demande avec les
//! champs strictement utiles et un motif, la direction décide, l'envoi part alors à l'adresse de l'annuaire.

use ent_web_api::{ApiError, TransmissionDto};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::internat::confirme::BoutonConfirme;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const CHAMPS: [(&str, &str); 5] = [
    ("nom", "Nom"),
    ("prenom", "Prénom"),
    ("classe", "Classe"),
    ("date_naissance", "Date de naissance"),
    ("sexe", "Sexe"),
];

fn libelle_statut(s: &str) -> &'static str {
    match s {
        "a_valider" => "à décider par la direction",
        "validee" => "envoyée",
        "refusee" => "refusée",
        _ => "à suivre",
    }
}

#[component]
pub(super) fn Transmissions(id: Uuid, direction: bool) -> impl IntoView {
    let l =
        LocalResource::new(move || async move { session::client().voyage_transmissions(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des listes transmises…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) => view! {
                <section aria-labelledby="voy-transm">
                    <h2 id="voy-transm" class="vs-section-titre">"Liste des participants aux prestataires"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="voy-liste voy-liste--simple">
                        {v.into_iter().map(|t| view! { <Ligne id=id t=t direction=direction ecriture=ecriture/> }).collect_view()}
                    </ul>
                    <Demande id=id ecriture=ecriture/>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Ligne(id: Uuid, t: TransmissionDto, direction: bool, ecriture: Ecriture) -> impl IntoView {
    let tid = t.id;
    let motif_refus = RwSignal::new(String::new());
    let proteges = RwSignal::new(false);
    let champs = t
        .champs
        .iter()
        .filter_map(|c| CHAMPS.iter().find(|x| x.0 == c).map(|x| x.1))
        .collect::<Vec<_>>()
        .join(", ");
    let a_decider = direction && t.statut == "a_valider";
    let message_envoi = format!(
        "La liste de {} élève(s) ({champs}) part par courriel à {}. Un envoi parti ne se reprend pas.",
        t.nb_lignes, t.raison_sociale
    );
    let decider = move |accepter: bool| {
        let motif = (!accepter).then(|| motif_refus.get_untracked());
        let confirme = proteges.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .voyage_transmission_decider(id, tid, accepter, motif, confirme)
                .await?;
            Ok(if accepter {
                "Liste validée et mise en envoi.".to_string()
            } else {
                "Demande refusée.".to_string()
            })
        });
    };
    view! {
        <li>
            <p><strong>{t.raison_sociale.clone()}</strong>{format!(" · {} · {} élève(s) · {}", libelle_statut(&t.statut), t.nb_lignes, t.pays_destinataire)}</p>
            <p class="texte-attenue">{format!("Champs : {champs}. Motif : {}", t.motif)}</p>
            {a_decider.then(|| view! {
                <Case id=format!("voy-transm-proteges-{tid}") libelle="S'il y a des élèves sous protection renforcée, j'ai vérifié qu'ils peuvent figurer dans la liste" coche=proteges/>
                <ChampTexte id=format!("voy-transm-refus-{tid}") libelle="Motif si refus" valeur=motif_refus/>
                <BoutonConfirme id=format!("voy-transm-valider-{tid}") libelle="Valider et envoyer"
                    titre="Envoyer la liste au prestataire ?" message=message_envoi.clone()
                    desactive=ecriture.en_cours on_confirmer=Callback::new(move |_| decider(true))/>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Demande(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let choix =
        LocalResource::new(
            move || async move { session::client().voyage_prestataires_choix(id).await },
        );
    let prestataire = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let pays = RwSignal::new("France".to_string());
    let hors_ue = RwSignal::new(false);
    let coches: Vec<(&'static str, &'static str, RwSignal<bool>)> = CHAMPS
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(matches!(*c, "nom" | "prenom"))))
        .collect();
    let coches = StoredValue::new(coches);
    view! {
        {move || choix.get().and_then(Result::ok).map(|v| {
            let mut options = vec![(String::new(), "Choisir…".to_string())];
            options.extend(v.into_iter().filter(|p| p.joignable).map(|p| (p.id.to_string(), p.raison_sociale)));
            view! { <Selection id="voy-transm-presta" libelle="Prestataire" valeur=prestataire options=options/> }
        })}
        <fieldset>
            <legend>"Informations strictement nécessaires"</legend>
            {coches.get_value().into_iter().map(|(c, l, s)| view! { <Case id=format!("voy-transm-{c}") libelle=l coche=s/> }).collect_view()}
        </fieldset>
        <ChampTexte id="voy-transm-motif" libelle="Pourquoi ce prestataire en a besoin" valeur=motif/>
        <ChampTexte id="voy-transm-pays" libelle="Pays du destinataire" valeur=pays/>
        <Case id="voy-transm-hors" libelle="Le destinataire est hors de l'Union européenne et je confirme ce transfert" coche=hors_ue/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let Ok(p) = Uuid::parse_str(&prestataire.get_untracked()) else {
                ecriture.erreur.set(Some("Choisissez le prestataire.".into()));
                return;
            };
            let champs: Vec<String> = coches.get_value().into_iter().filter(|x| x.2.get_untracked()).map(|x| x.0.to_string()).collect();
            let (m, pa, h) = (motif.get_untracked(), pays.get_untracked(), hors_ue.get_untracked());
            ecriture.lancer(async move {
                session::client().voyage_transmission_demander(id, p, champs, &m, &pa, h).await?;
                motif.set(String::new());
                Ok("Demande transmise à la direction.".to_string())
            });
        })>"Demander l'envoi à la direction"</Bouton>
    }
}
