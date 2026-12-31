//! E9c — section « Scolarité » de la fiche hub : le parcours (entrées et sorties, inscriptions par
//! année) tel que le serveur le donne, et le changement de classe.
//!
//! Le statut est **dérivé** par le serveur (jamais saisi). La lecture est réservée au secrétariat et à la
//! direction : sans ce droit, la section le dit. Le changement de classe demande une date d'effet ; le
//! serveur contrôle le droit, la classe et la date, et son message est affiché tel quel.

use ent_types::scolarite::ScolariteDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, ChampTexte, Dialogue, EtatVide, Largeur, Niveau, Selection,
    Squelette, TonEtat, Tuile, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    libelle_etat_inscription, libelle_motif_entree, libelle_motif_sortie, libelle_statut_scolarite,
    periode_scolarisation, preparer_changement_classe, ton_etat_inscription,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn SectionScolarite(id: Uuid) -> impl IntoView {
    let scolarite =
        LocalResource::new(move || async move { session::client().scolarite_eleve(id).await });
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let droits = use_droits_moteur();
    let peut_gerer = Memo::new(move |_| droits.with(|d| d.a("eleves.scolarite.gerer")));
    let ouvert = RwSignal::new(false);
    let recharger = Callback::new(move |_| {
        ouvert.set(false);
        scolarite.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    let recharger_parcours = Callback::new(move |_| scolarite.refetch());
    view! {
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        {move || droits.with(|d| d.a("documents.emettre")).then(|| view! { <Certificat id=id/> })}
        <Tuile id="fiche-scolarite" titre="Parcours de scolarité" largeur=Largeur::Douze>
            {move || match scolarite.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la scolarité…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => {
                    view! { <p>"Le parcours de scolarité est réservé au secrétariat et à la direction."</p> }
                        .into_any()
                }
                Some(Err(e)) => {
                    view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| scolarite.refetch())/> }
                        .into_any()
                }
                Some(Ok(s)) => {
                    let libelles: Vec<(Uuid, String)> = annees
                        .get()
                        .and_then(Result::ok)
                        .map(|v| v.into_iter().map(|a| (a.id, a.libelle)).collect())
                        .unwrap_or_default();
                    let statut = s.statut.clone();
                    view! {
                        <Parcours s=s libelles=libelles/>
                        <super::situations::SituationsEleve eleve=id statut=statut recharger=recharger_parcours/>
                    }
                        .into_any()
                }
            }}
            <Show when=move || peut_gerer.get()>
                <div class="fiche-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>
                        "Changer de classe"
                    </Bouton>
                </div>
            </Show>
        </Tuile>
        <Dialogue ouvert=ouvert titre="Changer de classe" id="fiche-changer-classe">
            <FormulaireClasse eleve=id ouvert=ouvert ecriture=ecriture/>
        </Dialogue>
    }
}

/// Le certificat de scolarité du jour, à imprimer ; la famille le retrouve dans « Mes documents ».
#[component]
fn Certificat(id: Uuid) -> impl IntoView {
    let lien = RwSignal::new(None::<(String, String)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let produire = Callback::new(move |_| {
        lien.set(None);
        ecriture.lancer(async move {
            let a = session::client().certificat_scolarite(id).await?;
            lien.set(Some((
                format!("data:application/pdf;base64,{}", a.pdf_base64),
                a.nom,
            )));
            Ok(if a.depose {
                "Certificat émis et déposé dans l'espace de la famille.".to_string()
            } else {
                "Certificat émis. Aucun compte famille pour le recevoir : imprimez-le ou envoyez-le.".to_string()
            })
        });
    });
    view! {
        <Tuile id="fiche-certificat" titre="Certificat de scolarité" largeur=Largeur::Douze>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=produire>"Émettre le certificat de scolarité"</Bouton>
            {move || lien.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a></p> })}
        </Tuile>
    }
}

#[component]
fn Parcours(s: ScolariteDto, libelles: Vec<(Uuid, String)>) -> impl IntoView {
    let statut = s.statut.clone();
    view! {
        <p>
            <Badge libelle=libelle_statut_scolarite(&statut).to_string() ton=if statut == "scolarise" { TonEtat::Ok } else { TonEtat::Neutre }/>
        </p>
        <h3>"Scolarisations"</h3>
        {if s.scolarisations.is_empty() {
            view! { <EtatVide titre="Aucune scolarisation enregistrée"/> }.into_any()
        } else {
            view! {
                <ol class="fiche-frise">
                    {s
                        .scolarisations
                        .iter()
                        .map(|x| {
                            let periode = periode_scolarisation(x.date_entree, x.date_sortie);
                            let sortie = x.motif_sortie.as_deref().map(libelle_motif_sortie);
                            view! {
                                <li class="fiche-frise__etape">
                                    <p class="fiche-frise__titre">
                                        <span>{libelle_motif_entree(&x.motif_entree)}</span>
                                        <span>{periode}</span>
                                    </p>
                                    {sortie.map(|m| view! { <p>{format!("Sortie : {m}")}</p> })}
                                    {x.exeat_document_id.map(|_| view! { <p class="fiche-frise__meta">"Certificat de radiation joint"</p> })}
                                </li>
                            }
                        })
                        .collect_view()}
                </ol>
            }
                .into_any()
        }}
        <h3>"Inscriptions par année"</h3>
        {if s.inscriptions.is_empty() {
            view! { <EtatVide titre="Aucune inscription annuelle"/> }.into_any()
        } else {
            view! {
                <ul class="fiche-identifiants">
                    {s
                        .inscriptions
                        .iter()
                        .map(|i| {
                            let annee = i
                                .annee_libelle
                                .clone()
                                .or_else(|| libelles.iter().find(|(a, _)| *a == i.annee_id).map(|(_, l)| l.clone()))
                                .unwrap_or_else(|| "Année non listée".to_string());
                            view! {
                                <li>
                                    <span class="fiche-identifiants__systeme">{annee}</span>
                                    <Badge libelle=libelle_etat_inscription(&i.etat).to_string() ton=ton_etat_inscription(&i.etat)/>
                                    {(i.redoublement == Some(true)).then(|| view! { <span>"Redoublement"</span> })}
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
                .into_any()
        }}
    }
}

#[component]
fn FormulaireClasse(eleve: Uuid, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    // Les classes de l'année en cours, puis celles d'une année en préparation : un élève inscrit
    // pour la rentrée doit pouvoir y être placé avant qu'elle commence.
    let classes = LocalResource::new(|| async {
        let client = session::client();
        let mut liste: Vec<(Uuid, String)> = client
            .classes(aujourdhui())
            .await?
            .into_iter()
            .map(|c| (c.id, c.libelle))
            .collect();
        // Sans le droit de lire l'état des années, seule l'année en cours est proposée.
        for a in client.annees_statut().await.unwrap_or_default() {
            if a.statut != "preparation" {
                continue;
            }
            for c in client.classes_annee(a.id, a.date_debut).await? {
                liste.push((c.id, format!("{} ({})", c.libelle, a.libelle)));
            }
        }
        Ok::<_, ent_web_api::ApiError>(liste)
    });
    let classe = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    // La date du jour est posée après l'hydratation (jamais dans le HTML du serveur).
    Effect::new(move |_| {
        if date.get_untracked().is_empty() {
            date.set(aujourdhui().format("%Y-%m-%d").to_string());
        }
    });
    let envoyer =
        move || match preparer_changement_classe(&classe.get_untracked(), &date.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok((c, d)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .changer_classe_eleve(eleve, c, d)
                        .await
                        .map(|()| "Classe modifiée.".to_string())
                });
            }
        };
    view! {
        <form
            class="qualite-formulaire"
            on:submit=move |ev| {
                ev.prevent_default();
                envoyer();
            }
        >
            {move || match classes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir la classe".to_string())];
                    options.extend(l.into_iter().map(|(id, l)| (id.to_string(), l)));
                    view! { <Selection id="fiche-classe" libelle="Nouvelle classe" valeur=classe options=options requis=true desactive=occupe/> }
                        .into_any()
                }
            }}
            <ChampTexte id="fiche-classe-date" libelle="Date d'effet" genre="date" valeur=date requis=true desactive=occupe/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}
