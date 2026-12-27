//! `/web/evenements-invitations` : réglages, réponses, import, saisie, pointage et export.
//! Droit : `agenda.evenements.publier` ou `inscriptions.gerer`.

use ent_web_api::types_evenements_invitations::*;
use ent_web_api::{adresse_export_invites, ApiError};
use ent_web_ui::{
    use_notifications, AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::{geste, libelle_reponse};
use crate::modules::inscriptions::modele_decisions::lire_publication;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, date_heure_paris, paris_vers_utc};

#[component]
pub fn PageEvenementsInvitations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().evenements_invitables().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let choisie = RwSignal::new(String::new());
    view! {
        <Title text="Invitations aux événements"/>
        <EnTetePage titre="Invitations aux événements de l'agenda" sous_titre="Familles, personnels et invités extérieurs".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des événements…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé à l'équipe qui publie les événements."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun événement à venir" message="Publiez d'abord un événement dans l'agenda."/>
            }.into_any(),
            Some(Ok(l)) => {
                let choix: Vec<(String, String)> = l.iter().map(|e| (
                    e.evenement_id.to_string(),
                    format!("{} — {}", e.titre, date_heure_paris(e.debut)),
                )).collect();
                if !choix.iter().any(|c| c.0 == choisie.get_untracked()) {
                    choisie.set(choix[0].0.clone());
                }
                view! {
                    <Selection id="evt-inv-evenement" libelle="Événement" valeur=choisie options=choix/>
                    {move || choisie.get().parse::<Uuid>().ok().map(|id| view! { <Tableau id=id/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Tableau(id: Uuid) -> impl IntoView {
    let tableau =
        LocalResource::new(move || async move { session::client().tableau_invitation(id).await });
    let recharger = Callback::new(move |_| tableau.refetch());
    view! {
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réponses…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(t)) => view! { <Contenu tableau=t recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(tableau: TableauInvitationDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = tableau.evenement_id;
    let r = tableau.reglage.clone();
    let places = RwSignal::new(r.places.map(|p| p.to_string()).unwrap_or_default());
    let accompagnants = RwSignal::new(r.accompagnants_max.to_string());
    let avant = RwSignal::new(
        r.reponse_avant
            .map(|t| a_paris(t).format("%Y-%m-%dT%H:%M").to_string())
            .unwrap_or_default(),
    );
    let message = RwSignal::new(r.message.clone());
    let enregistrer = Callback::new(move |_| {
        let b = ReglageInvitationBody {
            places: places.get_untracked().trim().parse().ok(),
            accompagnants_max: accompagnants.get_untracked().trim().parse().unwrap_or(0),
            reponse_avant: lire_publication(&avant.get_untracked()).map(paris_vers_utc),
            message: message.get_untracked(),
        };
        geste(
            notifications,
            recharger,
            "Invitation enregistrée.",
            async move { session::client().regler_invitation(id, &b).await },
        );
    });
    let action = move |nom: &'static str, retour: &'static str| {
        Callback::new(move |_| {
            geste(notifications, recharger, retour, async move {
                session::client()
                    .geste_invitation(id, nom)
                    .await
                    .map(|_| ())
            });
        })
    };
    let texte = RwSignal::new(String::new());
    let importer = Callback::new(move |_| {
        let t = texte.get_untracked();
        spawn_local(async move {
            match session::client().importer_invites_evenement(id, t).await {
                Ok(b) => {
                    notifications.succes(format!(
                        "{} ajouté(s), {} doublon(s), {} ligne(s) refusée(s).",
                        b.ajoutes, b.doublons, b.rejetes
                    ));
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(e.message_utilisateur());
                }
            }
        });
    });
    let existe = tableau.etat != "aucune";
    let ouverte = tableau.etat == "ouverte";
    let bilan = format!(
        "{} personne(s) attendue(s){}, {} sur liste d'attente, {} refus, {} sans réponse, {} entrée(s).",
        tableau.places_prises,
        tableau
            .reglage
            .places
            .map(|p| format!(" sur {p} places"))
            .unwrap_or_default(),
        tableau.en_attente,
        tableau.refus,
        tableau.sans_reponse,
        tableau.presents,
    );
    view! {
        <section class="pile">
            <h2>{tableau.titre.clone()}</h2>
            <details open=!existe>
                <summary>"Réglages de l'invitation"</summary>
                <ChampTexte id="evt-inv-places" libelle="Nombre de places (vide : sans limite)" valeur=places genre="number"/>
                <ChampTexte id="evt-inv-acc" libelle="Accompagnants au plus par invité" valeur=accompagnants genre="number"/>
                <ChampTexte id="evt-inv-avant" libelle="Réponse attendue avant (facultatif)" valeur=avant genre="datetime-local"/>
                <ZoneTexte id="evt-inv-message" libelle="Message aux invités" valeur=message/>
                <Bouton on_click=enregistrer>"Enregistrer"</Bouton>
            </details>
            {existe.then(|| view! {
                <p>{bilan}</p>
                <p>
                    <Bouton taille=Taille::Compacte on_click=action("ouvrir", "Participants de l'événement invités.")>
                        {if ouverte { "Inviter les nouveaux participants" } else { "Ouvrir les réponses" }}
                    </Bouton>
                    {ouverte.then(|| view! {
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=action("relancer", "Relance envoyée.")>"Relancer les sans-réponse"</Bouton>
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=action("clore", "Réponses closes.")>"Clore"</Bouton>
                    })}
                    <a href=adresse_export_invites(id)>"Liste d'émargement (tableur)"</a>
                </p>
                <details>
                    <summary>"Ajouter des invités extérieurs"</summary>
                    <p>"Sans compte, ils ne reçoivent aucun avis : leur réponse se saisit ici. Effacés 60 jours après l'événement."</p>
                    <ZoneTexte id="evt-inv-import" libelle="Une personne par ligne : Nom ; courriel (facultatif)" valeur=texte/>
                    <Bouton on_click=importer>"Ajouter"</Bouton>
                </details>
                {(tableau.masques > 0).then(|| view! { <p>{format!("{} personne(s) non affichée(s).", tableau.masques)}</p> })}
                <ul class="jvs-liste">
                    {tableau.invites.into_iter().map(|i| view! { <li><Ligne evenement=id ligne=i recharger=recharger/></li> }).collect_view()}
                </ul>
            })}
        </section>
    }
}

#[component]
fn Ligne(evenement: Uuid, ligne: LigneInviteDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = ligne.id;
    let accompagnants = RwSignal::new(ligne.accompagnants.to_string());
    let saisir = move |vient: bool| {
        Callback::new(move |_| {
            let b = ReponseInvitationBody {
                vient,
                accompagnants: accompagnants.get_untracked().trim().parse().unwrap_or(0),
            };
            geste(
                notifications,
                recharger,
                "Réponse enregistrée.",
                async move {
                    session::client()
                        .saisir_invite_evenement(evenement, id, &b)
                        .await
                },
            );
        })
    };
    let pointer = move |presents: Option<i16>| {
        Callback::new(move |_| {
            geste(
                notifications,
                recharger,
                "Pointage enregistré.",
                async move {
                    session::client()
                        .pointer_invite_evenement(evenement, id, presents)
                        .await
                },
            );
        })
    };
    let resume = format!(
        "{}{} : {}{}{}",
        ligne.nom,
        if ligne.externe { " (extérieur)" } else { "" },
        libelle_reponse(&ligne.etat),
        if ligne.accompagnants > 0 {
            format!(", {} accompagnant(s)", ligne.accompagnants)
        } else {
            String::new()
        },
        ligne
            .presents
            .map(|p| format!(", {p} entré(s)"))
            .unwrap_or_default(),
    );
    let attendus = 1 + ligne.accompagnants;
    view! {
        <span>{resume}</span>
        {match ligne.presents {
            None => view! { <Bouton taille=Taille::Compacte on_click=pointer(Some(attendus))>"Pointer l'entrée"</Bouton> }.into_any(),
            Some(_) => view! { <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=pointer(None)>"Annuler l'entrée"</Bouton> }.into_any(),
        }}
        <details>
            <summary>"Saisir la réponse"</summary>
            <ChampTexte id=format!("evt-acc-{id}") libelle="Accompagnants" valeur=accompagnants genre="number"/>
            <Bouton taille=Taille::Compacte on_click=saisir(true)>"Vient"</Bouton>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=saisir(false)>"Ne vient pas"</Bouton>
        </details>
    }
}
