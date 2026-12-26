//! Désaccord des responsables (décision de la direction) et guichet papier (saisie par le secrétariat
//! d'une autorisation papier). Aucune règle ici : le serveur décide des droits, de la qualité du
//! signataire, de la date du coupon et de l'état de la campagne ; un refus est affiché tel quel.

use ent_types::voyages::DesaccordAttenteDto;
use ent_web_api::{depot_fichier, ApiError};
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_guichet::{
    a_recueillir, autorisation_demandee, libelle_decision_guichet, libelle_desaccord,
    libelle_eleve, libelle_signataire, lire_date, motif_renseigne, resume_matrice,
};
use crate::modules::absences_personnels::fichiers::{lire_piece_choisie, Lecture, PieceChoisie};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Direction : désaccords en attente. Sans décision, l'élève reste bloqué (en suspens).
#[component]
pub fn PanneauDesaccords(id: Uuid) -> impl IntoView {
    let l = LocalResource::new(move || async move {
        session::client().voyage_desaccords_en_attente(id).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    view! {
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des désaccords…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => ().into_any(),
            Some(Ok(v)) => view! {
                <section aria-labelledby="voy-desaccords">
                    <h2 id="voy-desaccords" class="vs-section-titre">{format!("Désaccords à trancher ({})", v.len())}</h2>
                    <p class="voy-note">"Les responsables ne sont pas d'accord. L'élève reste bloqué (en suspens) tant que vous n'avez pas décidé : levez le blocage avec un motif, ou retirez-le de la sortie."</p>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="voy-liste">
                        {v.into_iter().map(|d| view! { <CarteDesaccord id=id d=d ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteDesaccord(id: Uuid, d: DesaccordAttenteDto, ecriture: Ecriture) -> impl IntoView {
    let pid = d.participant_id;
    let motif = RwSignal::new(String::new());
    let manque = RwSignal::new(None::<String>);
    let nom = format!("{} {}", d.prenom, d.nom);
    let (n1, n2) = (nom.clone(), nom.clone());
    view! {
        <li class="voy-carte">
            <p class="voy-carte__titre">{libelle_desaccord(&d)}</p>
            <ZoneTexte id=format!("voy-desaccord-motif-{pid}") libelle="Motif de votre décision (conservé au dossier)" valeur=motif requis=true
                erreur=Signal::derive(move || manque.get())/>
            <div class="voy-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    libelle_accessible=format!("Lever le blocage pour {n1}")
                    on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        if !motif_renseigne(&m) {
                            manque.set(Some("Le motif est obligatoire.".to_string()));
                            return;
                        }
                        manque.set(None);
                        ecriture.lancer(async move {
                            session::client().voyage_desaccord_decider(id, pid, m.trim()).await?;
                            Ok("Décision enregistrée : le blocage est levé.".to_string())
                        })
                    })>"Lever le blocage (maintenir inscrit)"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    libelle_accessible=format!("Retirer {n2} de la sortie")
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().voyage_sortir_participant(id, pid, true, "autre", None).await?;
                        Ok("Élève retiré de la sortie.".to_string())
                    }))>"Retirer de la sortie"</Bouton>
            </div>
            <p class="texte-attenue">"Laisser en suspens : ne rien faire, l'élève reste bloqué."</p>
        </li>
    }
}

/// Secrétariat : saisie d'une autorisation papier (coupon), avec la date portée par le coupon.
#[component]
pub fn PanneauGuichet(id: Uuid) -> impl IntoView {
    let matrice =
        LocalResource::new(move || async move { session::client().voyage_exigences(id).await });
    let signataires =
        LocalResource::new(move || async move { session::client().voyage_signataires(id).await });
    let recharger = Callback::new(move |_| {
        matrice.refetch();
        signataires.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    view! {
        <section aria-labelledby="voy-guichet">
            <h2 id="voy-guichet" class="vs-section-titre">"Guichet papier"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match (matrice.get(), signataires.get()) {
                (Some(Err(ApiError::Interdit(_))), _) | (Some(Err(ApiError::Introuvable(_))), _) => ().into_any(),
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                (Some(Ok(m)), Some(Ok(s))) => {
                    if m.campagne.is_none() {
                        view! {
                            <p>"Aucune campagne d'autorisations n'est ouverte pour cette sortie : ouvrez-la pour enregistrer des coupons papier."</p>
                            <div class="voy-actions">
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().voyage_campagne_ouvrir(id).await?;
                                        Ok("Campagne d'autorisations ouverte.".to_string())
                                    }))>"Ouvrir la campagne d'autorisations"</Bouton>
                            </div>
                        }.into_any()
                    } else if !autorisation_demandee(&m) {
                        view! { <EtatVide titre="Aucune autorisation demandée" message="Cette sortie est obligatoire : aucune autorisation parentale n'est à recueillir."/> }.into_any()
                    } else {
                        let restants = a_recueillir(&m, &s).into_iter().cloned().collect::<Vec<_>>();
                        view! {
                            <p class="texte-attenue">{resume_matrice(&m)}</p>
                            {if restants.is_empty() {
                                view! { <EtatVide titre="Rien à recueillir" message="Aucun coupon papier à saisir pour cette sortie."/> }.into_any()
                            } else {
                                view! { <FormulaireCoupon id=id restants=restants ecriture=ecriture/> }.into_any()
                            }}
                        }.into_any()
                    }
                }
                _ => view! { <Squelette lignes=3 libelle="Chargement du guichet…"/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireCoupon(
    id: Uuid,
    restants: Vec<ent_types::voyages::SignatairesParticipantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let signataire = RwSignal::new(String::new());
    let decision = RwSignal::new("accepte".to_string());
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let scan = RwSignal::new(None::<PieceChoisie>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let options_eleve: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir l'élève…".to_string()))
            .chain(
                restants
                    .iter()
                    .map(|s| (s.participant_id.to_string(), libelle_eleve(s))),
            )
            .collect();
    let options_decision = vec![
        (
            "accepte".to_string(),
            libelle_decision_guichet("accepte").to_string(),
        ),
        (
            "refuse".to_string(),
            libelle_decision_guichet("refuse").to_string(),
        ),
    ];
    let pour_signataires = restants.clone();
    // Changer d'élève efface le signataire choisi : il n'est pas valable pour un autre élève.
    Effect::new(move |_| {
        eleve.track();
        signataire.set(String::new());
    });
    view! {
        <form class="voy-formulaire" on:submit=move |e| e.prevent_default()>
            <Selection id="voy-guichet-eleve" libelle="Élève" valeur=eleve options=options_eleve requis=true/>
            {move || {
                let choisi = eleve.get();
                let liste = pour_signataires.iter().find(|s| s.participant_id.to_string() == choisi);
                let mut options = vec![(String::new(), "Choisir le signataire…".to_string())];
                if let Some(s) = liste {
                    options.extend(s.signataires.iter().map(|x| (x.personne_id.to_string(), libelle_signataire(x))));
                }
                let vide = liste.is_some_and(|s| s.signataires.is_empty());
                view! {
                    <Selection id="voy-guichet-signataire" libelle="Signataire du coupon" valeur=signataire options=options requis=true
                        aide=if vide { "Aucun responsable légal enregistré pour cet élève : à régler dans son dossier.".to_string() } else { "Seules les personnes ayant qualité pour signer sont proposées.".to_string() }/>
                }
            }}
            <Selection id="voy-guichet-decision" libelle="Décision portée par le coupon" valeur=decision options=options_decision/>
            <ChampTexte id="voy-guichet-date" libelle="Date de signature du coupon" valeur=date genre="date" requis=true
                aide="La date écrite sur le coupon, pas celle d'aujourd'hui."/>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="voy-guichet-scan">"Scan du coupon (obligatoire après un refus en ligne)"</label>
                <input id="voy-guichet-scan" class="ui-champ__controle" type="file" accept="application/pdf,image/*"
                    node_ref=champ aria-describedby="voy-guichet-scan-aide"
                    on:change=move |_| {
                        let Some(input) = champ.get() else { return };
                        leptos::task::spawn_local(async move {
                            match lire_piece_choisie(&input).await {
                                Lecture::Aucun => scan.set(None),
                                Lecture::Fichier(f) => { erreur.set(None); scan.set(Some(f)); }
                                Lecture::Refuse(m) => { input.set_value(""); scan.set(None); erreur.set(Some(m)); }
                            }
                        });
                    }/>
                <p id="voy-guichet-scan-aide" class="ui-champ__aide">"PDF ou image, 10 Mo au maximum ; le contenu est contrôlé par le serveur."</p>
            </div>
            {move || erreur.get().map(|m| view! { <ent_web_ui::Alerte niveau=ent_web_ui::Niveau::Erreur titre=m/> })}
            <div class="voy-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        let (Ok(p), Ok(sg)) = (
                            Uuid::parse_str(&eleve.get_untracked()),
                            Uuid::parse_str(&signataire.get_untracked()),
                        ) else {
                            erreur.set(Some("Choisissez l'élève et le signataire du coupon.".to_string()));
                            return;
                        };
                        let Some(jour) = lire_date(&date.get_untracked()) else {
                            erreur.set(Some("Saisissez la date portée par le coupon.".to_string()));
                            return;
                        };
                        erreur.set(None);
                        let d = decision.get_untracked();
                        let piece = scan.get_untracked();
                        ecriture.lancer(async move {
                            let depot = piece.as_ref().map(|f| depot_fichier(&f.nom, &f.mime, &f.octets));
                            let scan_envoye = depot.as_ref().map(|x| (x.nom.as_str(), x.contenu_base64.as_str()));
                            session::client().voyage_autorisation_guichet(id, p, &d, sg, jour, scan_envoye).await?;
                            // La saisie n'est vidée qu'une fois acceptée : un refus se corrige sans tout ressaisir.
                            eleve.set(String::new());
                            date.set(String::new());
                            scan.set(None);
                            if let Some(input) = champ.get_untracked() {
                                input.set_value("");
                            }
                            Ok("Coupon papier enregistré.".to_string())
                        });
                    })>"Enregistrer le coupon"</Bouton>
            </div>
        </form>
    }
}
