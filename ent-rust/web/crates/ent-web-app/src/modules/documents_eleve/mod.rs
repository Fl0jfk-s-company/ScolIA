//! Documents d'un élève (socle 7, lot D12e) : `/web/eleves/:id/documents`. Le personnel qui émet des documents
//! (`documents.emettre`) y retrouve les documents émis pour l'élève, les met à disposition d'un responsable ou de l'élève
//! et suit les accusés d'ouverture. Le serveur décide de tout : droit du domaine (titre neutre servi hors droit),
//! destinataires valables à la date du jour (autorité parentale, majorité, sensibilité), état du document. La liste des
//! destinataires est une aide ; l'envoi relit les droits et refuse ce qui ne convient pas.

pub mod modele;

use ent_types::documents_coffre::{DestinatairePossibleDto, FiltreRegistreDto, LigneRegistreDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Dialogue, EnTetePage, EtatVide, LienBouton, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::coffre_documents::modele::{libelle_nature, valider_motif};
use crate::modules::coffre_documents::{Geste, ListeAccuses};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use modele::{
    choisir, libelle_etat, options_destinataires, peut_mettre_a_disposition, phrase_compte,
    phrase_mise_a_disposition, titre, ton_etat, trier,
};

#[component]
pub fn PageDocumentsEleve() -> AnyView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let moteur = use_droits_moteur();
    // Le libellé suffit pour titrer l'écran : la fiche complète ne s'ouvre pas ici (elle journalise la consultation).
    let fiche = LocalResource::new(move || async move {
        match id() {
            Some(i) => {
                let l = session::client().messagerie_libelles_eleves(&[i]).await?;
                l.into_iter()
                    .find(|x| x.id == i)
                    .map(|x| (i, x.label))
                    .ok_or_else(|| ApiError::Introuvable("élève".into()))
            }
            None => Err(ApiError::Introuvable("identifiant invalide".into())),
        }
    });
    view! {
        <Title text="Documents d'un élève"/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'élève…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) | Some(Err(ApiError::Interdit(_))) => view! {
                <EtatVide titre="Élève introuvable" message="Il n'existe pas, ou sa fiche ne vous est pas ouverte.">
                    <LienBouton href=navigation::ELEVES variante=Variante::Secondaire>"Liste des élèves"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok((eleve, libelle))) => {
                if moteur.get().peut_emettre_documents() || moteur.get().a("documents.registre.lire") {
                    view! {
                        <Documents eleve=eleve libelle=libelle/>
                        <crate::modules::pieces_demandees::PiecesEleve eleve=eleve/>
                    }.into_any()
                } else {
                    view! { <AccesRefuse message="Les documents d'un élève sont réservés au personnel qui les émet ou lit le registre."/> }.into_any()
                }
            }
        }}
    }
    .into_any()
}

#[component]
fn Documents(eleve: Uuid, libelle: String) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let registre = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .coffre_registre(&FiltreRegistreDto {
                    eleve_id: Some(eleve),
                    ..FiltreRegistreDto::default()
                })
                .await
        }
    });
    // Mise à disposition : le document visé, ses destinataires possibles, le choix.
    let cible = RwSignal::new(None::<Uuid>);
    let ouvert_mad = RwSignal::new(false);
    let choix = RwSignal::new(String::new());
    let erreur_choix = RwSignal::new(None::<String>);
    let destinataires = LocalResource::new(move || {
        let c = cible.get();
        async move {
            match c {
                Some(id) => session::client().coffre_destinataires(id).await,
                None => Ok(Vec::<DestinatairePossibleDto>::new()),
            }
        }
    });
    // Accusés d'ouverture du document visé.
    let doc_accuses = RwSignal::new(None::<Uuid>);
    let ouvert_accuses = RwSignal::new(false);
    let accuses = LocalResource::new(move || {
        let _ = version.get();
        let d = doc_accuses.get();
        async move {
            match d {
                Some(id) => session::client().coffre_accuses(id).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let ouvrir_mad = Callback::new(move |id: Uuid| {
        cible.set(Some(id));
        choix.set(String::new());
        erreur_choix.set(None);
        ouvert_mad.set(true);
    });
    let ouvrir_accuses = Callback::new(move |id: Uuid| {
        doc_accuses.set(Some(id));
        ouvert_accuses.set(true);
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(doc), Some(Ok(liste))) = (cible.get_untracked(), destinataires.get_untracked())
        else {
            return;
        };
        match choisir(&choix.get_untracked(), &liste) {
            Err(m) => erreur_choix.set(Some(m)),
            Ok(d) => {
                erreur_choix.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .coffre_mettre_a_disposition(doc, d.destinataire)
                        .await?;
                    Ok(phrase_mise_a_disposition(&d))
                });
                ouvert_mad.set(false);
            }
        }
    };
    // Retirer ou rendre depuis les accusés : motif obligatoire, comme sur « Mes documents ».
    let motif = RwSignal::new(String::new());
    let erreur_motif = RwSignal::new(None::<String>);
    let geste_cible = RwSignal::new(None::<(Uuid, Geste)>);
    let ouvert_motif = RwSignal::new(false);
    let demander = Callback::new(move |(id, g): (Uuid, Geste)| {
        geste_cible.set(Some((id, g)));
        motif.set(String::new());
        erreur_motif.set(None);
        ouvert_accuses.set(false);
        ouvert_motif.set(true);
    });
    let confirmer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((id, g)) = geste_cible.get_untracked() else {
            return;
        };
        match valider_motif(&motif.get_untracked()) {
            Err(m) => erreur_motif.set(Some(m)),
            Ok(m) => {
                erreur_motif.set(None);
                ecriture.lancer(async move {
                    match g {
                        Geste::Retirer => {
                            let r = session::client().coffre_retirer(id, &m).await?;
                            Ok(crate::modules::coffre_documents::modele::phrase_retrait(
                                r.ouvert_avant,
                            ))
                        }
                        Geste::Rendre => {
                            session::client().coffre_rendre(id, &m).await?;
                            Ok("Document rendu de nouveau disponible.".to_string())
                        }
                    }
                });
                ouvert_motif.set(false);
            }
        }
    };
    let titre_page = format!("Documents de {libelle}");
    view! {
        <Title text=titre_page.clone()/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre=titre_page
            sous_titre="Les documents émis pour cet élève, leur mise à disposition et leurs accusés d'ouverture.".to_string()
        />
        <p>
            <LienBouton href=format!("{}/{eleve}", navigation::ELEVES) variante=Variante::Secondaire>"Retour à la fiche"</LienBouton>
        </p>
        <RetourEcriture ecriture=ecriture/>
        {move || match registre.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des documents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun document" message="Aucun document n'a encore été émis pour cet élève. Le certificat de scolarité s'émet depuis la scolarité de sa fiche.">
                    <LienBouton href=format!("{}/{eleve}?onglet=scolarite", navigation::ELEVES) variante=Variante::Secondaire>"Ouvrir la scolarité"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Ok(l)) => view! {
                <p class="texte-attenue" role="status">{phrase_compte(l.len())}</p>
                <ListeDocuments lignes=trier(l) mettre=moteur.get().peut_emettre_documents() ouvrir_mad=ouvrir_mad ouvrir_accuses=ouvrir_accuses/>
            }.into_any(),
        }}
        <Dialogue ouvert=ouvert_mad titre="Mettre à disposition" id="dlg-mad-eleve">
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                {move || match destinataires.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des destinataires…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| destinataires.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! {
                        <EtatVide titre="Aucun destinataire" message="Aucun responsable n'a de lien valable avec cet élève à ce jour."/>
                    }.into_any(),
                    Some(Ok(l)) => view! {
                        <Selection id="mad-destinataire" libelle="Destinataire" valeur=choix options=options_destinataires(&l) requis=true
                            erreur=Signal::derive(move || erreur_choix.get())/>
                        <p class="texte-attenue">"Le serveur relit les droits du destinataire : un élève mineur ne reçoit pas tous les documents."</p>
                    }.into_any(),
                }}
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Mettre à disposition"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert_mad.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
        <Dialogue ouvert=ouvert_accuses titre="Accusés d'ouverture" id="dlg-accuses-eleve">
            {move || match accuses.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des accusés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accuses.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune mise à disposition" message="Ce document n'a été mis à disposition de personne."/> }.into_any(),
                Some(Ok(l)) => view! { <ListeAccuses accuses=l classer=moteur.get().a("documents.classer") geste=demander/> }.into_any(),
            }}
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert_accuses.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=ouvert_motif titre="Motif obligatoire" id="dlg-motif-eleve">
            <form class="ra-formulaire" on:submit=confirmer novalidate>
                <ent_web_ui::ChampTexte id="de-motif" libelle="Motif (3 à 500 caractères, conservé dans le journal)" valeur=motif requis=true
                    erreur=Signal::derive(move || erreur_motif.get())/>
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Confirmer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert_motif.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn ListeDocuments(
    lignes: Vec<LigneRegistreDto>,
    mettre: bool,
    ouvrir_mad: Callback<Uuid>,
    ouvrir_accuses: Callback<Uuid>,
) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {lignes.into_iter().map(|l| {
                let id = l.document_id;
                let t = titre(&l);
                let meta = format!("{} — émis le {}", libelle_nature(&l.nature_code), l.cree_le.format("%d/%m/%Y"));
                let peut = mettre && peut_mettre_a_disposition(&l);
                let (acc, mad) = (format!("Voir les accusés : {t}"), format!("Mettre à disposition : {t}"));
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{t}</span>
                            <span class="texte-attenue">{meta}</span>
                        </div>
                        <Badge libelle=libelle_etat(&l.etat) ton=ton_etat(&l.etat)/>
                        <Bouton variante=Variante::Discret libelle_accessible=acc on_click=Callback::new(move |_| ouvrir_accuses.run(id))>"Accusés"</Bouton>
                        {peut.then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible=mad on_click=Callback::new(move |_| ouvrir_mad.run(id))>"Mettre à disposition"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
