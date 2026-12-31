//! `/web/direction/invitations` : inviter en une fois les comptes en attente. Aperçu d'abord, confirmation avant tout
//! envoi, compte rendu ligne par ligne. Les agents sans compte passent par les invitations du personnel (profil à
//! choisir).

pub mod modele;
mod personnel;

use std::collections::BTreeSet;

use ent_types::comptes_invitations::{CompteEnAttenteDto, ResultatInvitationDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, Dialogue, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use self::modele::{
    bilan, dans_le_filtre, envoyable, libelle_etat, libelle_profil, paquets, selection,
};
use self::personnel::SectionPersonnel;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::reconnexion;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

/// Lignes affichées au plus ; l'envoi porte sur toute la sélection.
const AFFICHEES: usize = 300;

/// Message d'un envoi impossible (messagerie non configurée : 503).
fn message_envoi(e: &ApiError) -> String {
    match e {
        ApiError::Serveur(503, _) => {
            "La messagerie de l'établissement n'est pas prête : aucun envoi possible.".into()
        }
        autre => autre.message_utilisateur(),
    }
}

#[component]
pub fn PageComptesAInviter() -> impl IntoView {
    view! {
        <Title text="Comptes à inviter"/>
        <EnTetePage
            surtitre="Administration".to_string()
            titre="Comptes à inviter".to_string()
            sous_titre="Envoyer en une fois le lien d'activation à ceux qui n'ont pas encore accès.".to_string()
        />
        <SectionFamilles/>
        <SectionPersonnel/>
    }
}

#[component]
fn SectionFamilles() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().invitations_en_attente().await }
    });
    let filtre = RwSignal::new("tous".to_string());
    let exclues = RwSignal::new(BTreeSet::<Uuid>::new());
    let confirmation = RwSignal::new(false);
    let en_cours = RwSignal::new(false);
    let avancement = RwSignal::new(String::new());
    let compte_rendu = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let annonce = RwSignal::new(String::new());

    let lignes = Signal::derive(move || {
        donnees
            .get()
            .and_then(Result::ok)
            .map(|a| a.lignes)
            .unwrap_or_default()
    });
    let nombre = Signal::derive(move || {
        let l = lignes.get();
        exclues.with(|x| selection(&l, &filtre.get(), x).len())
    });

    let envoyer = move |_| {
        if en_cours.get_untracked() {
            return;
        }
        confirmation.set(false);
        let l = lignes.get_untracked();
        let envois =
            exclues.with_untracked(|x| paquets(&selection(&l, &filtre.get_untracked(), x)));
        if envois.is_empty() {
            erreur.set(Some("Aucun destinataire sélectionné.".into()));
            return;
        }
        en_cours.set(true);
        erreur.set(None);
        compte_rendu.set(None);
        spawn_local(async move {
            let total: usize = envois
                .iter()
                .map(|d| d.comptes.len() + d.eleves.len() + d.responsables.len())
                .sum();
            let mut resultats: Vec<ResultatInvitationDto> = Vec::new();
            for d in envois {
                avancement.set(format!("Envoi en cours : {} sur {total}…", resultats.len()));
                // Une erreur arrête les paquets suivants : ce qui reste est dit, jamais perdu en silence.
                match session::client().envoyer_invitations(&d).await {
                    Ok(r) => resultats.extend(r),
                    Err(ApiError::NonConnecte) => {
                        reconnexion::signaler_session_perdue();
                        break;
                    }
                    Err(e) => {
                        erreur.set(Some(message_envoi(&e)));
                        break;
                    }
                }
            }
            let message = bilan(&resultats, total - resultats.len().min(total));
            avancement.set(String::new());
            annonce.set(message.clone());
            compte_rendu.set(Some(message));
            // Les personnes décochées le restent : un second envoi ne doit pas les inviter.
            en_cours.set(false);
            version.update(|v| *v += 1);
        });
    };

    view! {
        <section class="invitations__bloc" aria-labelledby="inv-familles">
            <h2 id="inv-familles">"Familles, élèves et comptes jamais activés"</h2>
            {move || compte_rendu.get().map(|m| view! { <Alerte niveau=Niveau::Succes titre=m/> })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match donnees.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement des comptes en attente…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(a)) if a.lignes.is_empty() => view! {
                    <EtatVide titre="Aucun compte en attente" message="Toutes les familles et tous les élèves ont un compte activé."/>
                }.into_any(),
                Some(Ok(a)) => view! {
                    {a.tronquee.then(|| view! {
                        <Alerte niveau=Niveau::Info titre="La liste est longue : envoyez, puis actualisez pour voir la suite."/>
                    })}
                    <div class="invitations__outils">
                        <Selection id="inv-filtre" libelle="Afficher" valeur=filtre options=vec![
                            ("tous".to_string(), "Tout le monde".to_string()),
                            ("parent".to_string(), "Responsables".to_string()),
                            ("eleve".to_string(), "Élèves".to_string()),
                            ("personnel".to_string(), "Personnel".to_string()),
                        ]/>
                        <Bouton variante=Variante::Primaire
                            en_cours=Signal::derive(move || en_cours.get())
                            desactive=Signal::derive(move || nombre.get() == 0)
                            on_click=Callback::new(move |_| confirmation.set(true))>
                            {move || format!("Envoyer les invitations ({})", nombre.get())}
                        </Bouton>
                    </div>
                    <p role="status">{move || avancement.get()}</p>
                    <Tableau lignes=lignes filtre=filtre exclues=exclues/>
                }.into_any(),
            }}
            <Dialogue ouvert=confirmation titre="Envoyer les invitations ?" id="inv-confirmer">
                <p>{move || format!("{} personne(s) vont recevoir un e-mail avec un lien personnel pour choisir leur mot de passe, valable 7 jours.", nombre.get())}</p>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer"</Bouton>
                </div>
            </Dialogue>
            <Annonce message=Signal::derive(move || annonce.get())/>
        </section>
    }
}

#[component]
fn Tableau(
    lignes: Signal<Vec<CompteEnAttenteDto>>,
    filtre: RwSignal<String>,
    exclues: RwSignal<BTreeSet<Uuid>>,
) -> impl IntoView {
    let affichees = Memo::new(move |_| {
        let f = filtre.get();
        lignes
            .get()
            .into_iter()
            .filter(|l| dans_le_filtre(l, &f))
            .collect::<Vec<_>>()
    });
    view! {
        <p>{move || {
            let n = affichees.with(Vec::len);
            if n > AFFICHEES {
                format!("{AFFICHEES} lignes affichées sur {n} ; l'envoi porte sur toute la sélection.")
            } else {
                format!("{n} ligne(s).")
            }
        }}</p>
        <div class="invitations__defilement">
            <table class="invitations__tableau">
                <caption class="ui-sr">"Comptes en attente d'activation"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Choisir"</th>
                        <th scope="col">"Personne"</th>
                        <th scope="col">"Profil"</th>
                        <th scope="col">"Adresse"</th>
                        <th scope="col">"Situation"</th>
                    </tr>
                </thead>
                <tbody>
                    <For
                        each=move || affichees.get().into_iter().take(AFFICHEES)
                        key=|l| (l.id, l.etat.clone(), l.dernier_envoi)
                        children=move |l| {
                            let id = l.id;
                            let actif = envoyable(&l);
                            let etiquette = format!("Inviter {}", l.nom);
                            let ton = match l.etat.as_str() {
                                "a_envoyer" => TonEtat::Info,
                                "recent" => TonEtat::Ok,
                                _ => TonEtat::Avertissement,
                            };
                            let envoi = l.dernier_envoi.map(|d| format!("Dernier envoi le {}", date_heure_paris(d)));
                            view! {
                                <tr>
                                    <td>
                                        <input type="checkbox" aria-label=etiquette disabled=!actif
                                            prop:checked=move || actif && !exclues.with(|x| x.contains(&id))
                                            on:change=move |ev| exclues.update(|x| {
                                                if event_target_checked(&ev) { x.remove(&id); } else { x.insert(id); }
                                            })/>
                                    </td>
                                    <th scope="row">{l.nom.clone()}</th>
                                    <td>{libelle_profil(&l.profil)}</td>
                                    <td>{l.courriel.clone().unwrap_or_else(|| "—".to_string())}</td>
                                    <td>
                                        <Badge libelle=libelle_etat(&l).to_string() ton=ton/>
                                        {envoi.map(|e| view! { <span class="invitations__note">{e}</span> })}
                                    </td>
                                </tr>
                            }
                        }
                    />
                </tbody>
            </table>
        </div>
    }
}
