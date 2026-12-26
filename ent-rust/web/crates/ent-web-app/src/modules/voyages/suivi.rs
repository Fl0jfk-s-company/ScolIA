//! Suivi des signatures côté équipe : compteurs, filtre, export, relance avec aperçu et dispense. Les
//! états viennent du serveur ; une relance ne part qu'après confirmation.

use ent_web_api::{ApiError, SuiviRelanceDto, SuiviSignaturesDto};
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_equipe::{
    dispensable, garder, libelle_etat_exigence, libelle_exigence, FILTRES_SUIVI,
};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SuiviSignatures(id: Uuid, direction: bool) -> impl IntoView {
    let donnees =
        LocalResource::new(
            move || async move { session::client().voyage_suivi_signatures(id).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let filtre = RwSignal::new("tous".to_string());
    view! {
        <section aria-labelledby="voy-suivi">
            <h2 id="voy-suivi" class="vs-section-titre">"Suivi des signatures"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(s)) => view! { <Contenu id=id s=s direction=direction filtre=filtre ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Contenu(
    id: Uuid,
    s: SuiviSignaturesDto,
    direction: bool,
    filtre: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    if s.campagne.is_none() {
        return view! { <p class="texte-attenue">"Le suivi commence avec la campagne d'autorisations."</p> }.into_any();
    }
    let ouverte = s.campagne.as_ref().is_some_and(|c| c.statut == "ouverte");
    let total = s.lignes.len();
    let incomplets = s.lignes.iter().filter(|l| l.manque).count();
    let refus = s.lignes.iter().filter(|l| garder(l, "refus")).count();
    let lignes = StoredValue::new(s.lignes);
    let apercu = RwSignal::new(None::<SuiviRelanceDto>);
    let export_erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = FILTRES_SUIVI
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let voir = Callback::new(move |_| {
        ecriture.erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().voyage_relance_apercu(id).await {
                Ok(a) => {
                    let _ = apercu.try_set(Some(a));
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <p>{format!("{total} élève(s), {incomplets} dossier(s) incomplet(s), {refus} refus.")}</p>
        <Selection id="voy-suivi-filtre" libelle="Afficher" valeur=filtre options=options/>
        <div class="voy-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                export_erreur.set(None);
                leptos::task::spawn_local(async move {
                    match session::client().voyage_suivi_signatures_csv(id).await {
                        Ok(o) => {
                            if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement("suivi-signatures.csv", "text/csv", &o) {
                                export_erreur.set(Some(m));
                            }
                        }
                        Err(e) => export_erreur.set(Some(e.message_utilisateur())),
                    }
                });
            })>"Exporter le suivi (CSV)"</Bouton>
            {ouverte.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=voir>"Préparer une relance"</Bouton>
            })}
        </div>
        {move || export_erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || apercu.get().map(|a| view! {
            <div class="voy-motif">
                <p>{format!("{} élève(s) sans autorisation : {} compte(s) recevront la relance.", a.participants_concernes, a.destinataires_comptes)}</p>
                {(a.destinataires_sans_compte > 0).then(|| view! {
                    <p class="voy-note">{format!("{} responsable(s) sans compte : à relancer par courrier.", a.destinataires_sans_compte)}</p>
                })}
                {(a.destinataires_comptes > 0).then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        apercu.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().voyage_relance_envoyer(id).await?;
                            Ok(format!("Relance envoyée à {} compte(s).", r.destinataires_comptes))
                        });
                    })>"Confirmer la relance"</Bouton>
                })}
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| apercu.set(None))>"Fermer"</Bouton>
            </div>
        })}
        <ul class="voy-liste voy-liste--simple">
            {move || {
                let f = filtre.get();
                let visibles: Vec<_> = lignes.with_value(|l| l.iter().filter(|x| garder(x, &f)).cloned().collect());
                if visibles.is_empty() {
                    return view! { <li class="texte-attenue">"Aucun élève dans ce cas."</li> }.into_any();
                }
                visibles.into_iter().map(|l| {
                    let pid = l.participant_id;
                    let nom = format!("{} {}", l.prenom, l.nom);
                    let cellules = l.cellules.iter()
                        .map(|c| format!("{} {}", libelle_exigence(&c.code), libelle_etat_exigence(&c.etat)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let dispenses: Vec<String> = l.cellules.iter()
                        .filter(|c| direction && dispensable(&c.code, &c.etat))
                        .map(|c| c.code.clone())
                        .collect();
                    view! {
                        <li class="voy-ligne">
                            <span>{nom.clone()}{l.classe.clone().map(|c| format!(" · {c}"))}" · "{cellules}{(l.etat == "bloque").then_some(" · bloqué")}</span>
                            {dispenses.into_iter().map(|code| view! { <Dispense id=id pid=pid code=code nom=nom.clone() ecriture=ecriture/> }).collect_view()}
                        </li>
                    }
                }).collect_view().into_any()
            }}
        </ul>
    }
    .into_any()
}

#[component]
fn Dispense(id: Uuid, pid: Uuid, code: String, nom: String, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let libelle = libelle_exigence(&code);
    let code = StoredValue::new(code);
    view! {
        <Bouton variante=Variante::Discret libelle_accessible=format!("Dispenser {nom} : {libelle}")
            on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>{format!("Dispenser : {libelle}")}</Bouton>
        {move || ouvert.get().then(|| view! {
            <div class="voy-motif">
                <ZoneTexte id=format!("voy-dispense-{pid}-{}", code.get_value()) libelle="Motif de la dispense (conservé au dossier)" valeur=motif requis=true/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = motif.get_untracked();
                    if m.trim().is_empty() {
                        ecriture.erreur.set(Some("Indiquez le motif de la dispense.".into()));
                        return;
                    }
                    let c = code.get_value();
                    ecriture.lancer(async move {
                        session::client().voyage_dispenser(id, pid, &c, m.trim()).await?;
                        Ok("Dispense enregistrée.".to_string())
                    });
                })>"Confirmer la dispense"</Bouton>
            </div>
        })}
    }
}
