//! « Mes documents » (socle 7, lot D12c) : `/web/mes-documents`. Le coffre de la famille, de l'élève et de l'agent :
//! les documents qui leur sont mis à disposition (certificats, notifications de décision…), ouverts en PDF ou
//! exportés en ZIP. Le personnel qui lit le registre des documents suit en plus les documents jamais ouverts et les
//! accusés ; retirer ou rendre une mise à disposition exige `documents.classer`, avec un motif.
//! Le serveur reste l'autorité : lien avec autorité parentale relu au jour, sensibilité, parents séparés, document
//! annulé ou remplacé. Rien de ce que l'écran affiche ne dépend d'un droit lu côté client.

mod acces;
mod envois;
pub mod modele;
mod reglages;

use ent_types::documents_coffre::{AccuseDto, FiltreCoffreDto, LigneCoffreDto, NonOuvertDto};
use ent_types::documents_signature::DemandeLibreServiceDto;
use ent_web_api::{lien_export_coffre, lien_fichier_coffre};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::documents::{CasierRecu, PortfolioEleve};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    analyser_annee, composer_filtre, etat_accuse, etat_ouverture, libelle_nature,
    libelle_titulaire, nb_non_ouverts, peut_rendre, peut_retirer, phrase_compte, phrase_retrait,
    titre_ligne, trier, trier_non_ouverts, valider_motif, FAMILLES,
};

fn options_familles(premier: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), premier.to_string()))
        .chain(FAMILLES.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect()
}

#[component]
pub fn PageMesDocuments() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Mes documents"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Mes documents".to_string()
            sous_titre="Les documents que l'établissement a mis à votre disposition : ouvrez-les ou téléchargez-les tous.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) => {
                let d = droits.get();
                if d.personnel || d.portail_famille || d.mes_absences {
                    view! {
                        <crate::modules::pieces_demandees::MesPieces/>
                        <CasiersRecus famille=d.portail_famille eleve={d.mes_absences && !d.portail_famille && !d.personnel}/>
                        <Coffre famille=d.portail_famille demandeur={d.portail_famille || d.mes_absences}/>
                    }.into_any()
                } else {
                    view! { <AccesRefuse message="Cette page est réservée aux familles, aux élèves et au personnel."/> }.into_any()
                }
            }
        }}
    }
}

/// Les documents remis par les professeurs : le mien (élève) ou celui de chaque enfant.
#[component]
fn CasiersRecus(famille: bool, eleve: bool) -> impl IntoView {
    let enfants = LocalResource::new(move || async move {
        if famille {
            session::client().enfants_famille().await
        } else {
            Ok(Vec::new())
        }
    });
    view! {
        {eleve.then(|| view! {
            <CasierRecu enfant=None titre="Mon casier".to_string()/>
            <PortfolioEleve enfant=None titre="Mon portfolio".to_string()/>
        })}
        {move || enfants.get().and_then(Result::ok).map(|l| l.into_iter().map(|e| view! {
            <CasierRecu enfant=Some(e.id) titre=format!("Remis à {}", e.prenom)/>
            <PortfolioEleve enfant=Some(e.id) titre=format!("Portfolio de {}", e.prenom)/>
        }).collect_view())}
    }
}

#[component]
fn Coffre(famille: bool, demandeur: bool) -> impl IntoView {
    let moteur = use_droits_moteur();
    let (eleve, annee, fam) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let pour_moi = RwSignal::new(false);
    let erreur_filtre = RwSignal::new(None::<String>);
    // Le filtre n'est lu qu'au clic sur « Filtrer » : pas de requête à chaque frappe.
    let applique = RwSignal::new(FiltreCoffreDto::default());
    let enfants = LocalResource::new(move || async move {
        if famille {
            session::client().enfants_famille().await
        } else {
            Ok(Vec::new())
        }
    });
    let liste = LocalResource::new(move || {
        let f = applique.get();
        async move { session::client().coffre_liste(&f).await }
    });
    view! {
        {demandeur.then(|| view! { <Demander apres=Callback::new(move |_| liste.refetch())/> })}
        <section aria-labelledby="cf-coffre">
            <h2 id="cf-coffre" class="vs-section-titre">"Mon coffre"</h2>
            <form class="ra-formulaire" novalidate on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match composer_filtre(&eleve.get_untracked(), pour_moi.get_untracked(), &annee.get_untracked(), &fam.get_untracked()) {
                    Ok(f) => {
                        erreur_filtre.set(None);
                        applique.set(f);
                    }
                    Err(m) => erreur_filtre.set(Some(m)),
                }
            }>
                {move || famille.then(|| match enfants.get() {
                    Some(Ok(e)) if !e.is_empty() => {
                        let mut opts = vec![(String::new(), "Tous mes enfants".to_string())];
                        opts.extend(e.iter().map(|x| (x.id.to_string(), format!("{} {}", x.prenom, x.nom))));
                        view! { <Selection id="cf-eleve" libelle="Enfant" valeur=eleve options=opts/> }.into_any()
                    }
                    _ => ().into_any(),
                })}
                <Selection id="cf-famille" libelle="Type de document" valeur=fam options=options_familles("Tous les types")/>
                <ChampTexte id="cf-annee" libelle="Année" valeur=annee inputmode="numeric" placeholder="2026"
                    erreur=Signal::derive(move || analyser_annee(&annee.get()).err())/>
                {famille.then(|| view! { <Case id="cf-pour-moi" libelle="Seulement mes documents personnels (qui ne concernent aucun enfant)" coche=pour_moi/> })}
                {move || erreur_filtre.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <div class="ra-actions">
                    <Bouton soumettre=true>"Filtrer"</Bouton>
                </div>
            </form>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de vos documents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun document" message="Aucun document ne vous a encore été mis à disposition avec ces critères."/>
                }.into_any(),
                Some(Ok(l)) => {
                    let phrase = phrase_compte(l.len(), nb_non_ouverts(&l));
                    let export = lien_export_coffre(&applique.get_untracked());
                    view! {
                        <p class="texte-attenue" role="status">{phrase}</p>
                        <p>
                            <a class="ui-btn ui-btn--secondaire" href=export download="mes-documents.zip">"Tout télécharger (ZIP)"</a>
                        </p>
                        <ListeCoffre lignes=trier(l)/>
                    }.into_any()
                }
            }}
        </section>
        {move || moteur.get().a("documents.registre.lire").then(|| view! { <Suivi/> })}
        {move || moteur.get().a("documents.emettre").then(|| view! { <envois::Envois/> })}
        {move || moteur.get().a("documents.modeles.parametrer").then(|| view! { <reglages::ReglagesLibreService/> })}
        <acces::AccesTemporaires/>
    }
}

#[component]
fn ListeCoffre(lignes: Vec<LigneCoffreDto>) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {lignes.into_iter().map(|l| {
                let titre = titre_ligne(&l);
                let (etat, ton) = etat_ouverture(&l);
                let lien = lien_fichier_coffre(l.mise_a_disposition_id);
                let meta = format!(
                    "{} — depuis le {}{}",
                    libelle_nature(&l.nature_code),
                    l.depuis.format("%d/%m/%Y"),
                    if l.numero_version > 1 { format!(" — version {}", l.numero_version) } else { String::new() },
                );
                let accessible = format!("Ouvrir le document : {titre} (nouvel onglet)");
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{titre}</span>
                            <span class="texte-attenue">{meta}</span>
                        </div>
                        <Badge libelle=etat ton=ton/>
                        {(l.sensibilite == "C3").then(|| view! { <Badge libelle="Confidentiel" ton=ent_web_ui::TonEtat::Mal/> })}
                        <a class="ui-btn ui-btn--primaire" href=lien target="_blank" rel="noopener noreferrer" aria-label=accessible>"Ouvrir"</a>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Libre-service : la famille ou l'élève majeur obtient seul son attestation, qui arrive dans son coffre.
#[component]
fn Demander(apres: Callback<()>) -> impl IntoView {
    let offre =
        LocalResource::new(move || async move { session::client().libre_service_offre().await });
    let ecriture = Ecriture::nouveau(apres);
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match offre.get() {
            Some(Ok(o)) if !o.enfants.is_empty() && !o.natures.is_empty() => {
                let natures = StoredValue::new(o.natures);
                view! {
                    <section aria-labelledby="cf-demander">
                        <h2 id="cf-demander" class="vs-section-titre">"Obtenir une attestation"</h2>
                        <ul class="ui-liste">
                            {o.enfants.into_iter().map(|e| {
                                let eleve_id = e.eleve_id;
                                let nom = format!("{} {}", e.prenom, e.nom);
                                view! {
                                    <li class="ui-liste__element documents__demande">
                                        <span class="ui-liste__principal">{nom.clone()}</span>
                                        {natures.get_value().into_iter().map(|n| {
                                            let code = n.nature_code.clone();
                                            let accessible = format!("{} pour {nom}", n.libelle);
                                            view! {
                                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=accessible
                                                    on_click=Callback::new(move |_| {
                                                        let d = DemandeLibreServiceDto { nature_code: code.clone(), eleve_id };
                                                        ecriture.lancer(async move {
                                                            session::client().libre_service_demander(&d).await?;
                                                            Ok("Le document est dans « Mon coffre ».".to_string())
                                                        });
                                                    })>{n.libelle.clone()}</Bouton>
                                            }
                                        }).collect_view()}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

/// Geste du personnel sur une mise à disposition.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Geste {
    Retirer,
    Rendre,
}

#[component]
fn Suivi() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fam = RwSignal::new(String::new());
    let applique = RwSignal::new(String::new());
    let non_ouverts = LocalResource::new(move || {
        let _ = version.get();
        let f = applique.get();
        async move {
            if f.is_empty() {
                Ok(Vec::new())
            } else {
                session::client().coffre_non_ouverts(&f).await
            }
        }
    });
    let doc = RwSignal::new(None::<Uuid>);
    let ouvert_accuses = RwSignal::new(false);
    let accuses = LocalResource::new(move || {
        let _ = version.get();
        let d = doc.get();
        async move {
            match d {
                Some(id) => session::client().coffre_accuses(id).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let cible = RwSignal::new(None::<(Uuid, Geste)>);
    let ouvert_motif = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let erreur_motif = RwSignal::new(None::<String>);
    let demander = Callback::new(move |(id, g): (Uuid, Geste)| {
        cible.set(Some((id, g)));
        motif.set(String::new());
        erreur_motif.set(None);
        ouvert_accuses.set(false);
        ouvert_motif.set(true);
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((id, g)) = cible.get_untracked() else {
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
                            Ok(phrase_retrait(r.ouvert_avant))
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
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="cf-suivi">
            <h2 id="cf-suivi" class="vs-section-titre">"Suivi des documents envoyés"</h2>
            <p class="texte-attenue">"Les documents mis à disposition mais jamais ouverts : de quoi relancer une famille."</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                applique.set(fam.get_untracked());
            }>
                <Selection id="cf-suivi-famille" libelle="Type de document" valeur=fam options=options_familles("Choisir un type")/>
                <Bouton soumettre=true>"Voir les non ouverts"</Bouton>
            </form>
            {move || match non_ouverts.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| non_ouverts.refetch())/> }.into_any(),
                Some(Ok(l)) if applique.get().is_empty() && l.is_empty() => ().into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Tout a été ouvert" message="Aucun document de ce type n'attend d'être ouvert."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    {moteur.get().a("documents.classer").then(|| view! {
                        <p><Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let f = applique.get_untracked();
                            ecriture.lancer(async move {
                                let b = session::client().documents_relancer(&f).await?;
                                Ok(format!(
                                    "{} personne(s) relancée(s), {} déjà relancée(s) récemment, {} à joindre autrement.",
                                    b.relances, b.deja_relances, b.sans_adresse
                                ))
                            });
                        })>"Relancer par courriel ceux qui n'ont pas ouvert"</Bouton></p>
                    })}
                    <ListeNonOuverts lignes=trier_non_ouverts(l) doc=doc ouvert=ouvert_accuses/>
                }.into_any(),
            }}
        </section>
        <Dialogue ouvert=ouvert_accuses titre="Accusés d'ouverture" id="dlg-accuses">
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
        <Dialogue ouvert=ouvert_motif titre="Motif obligatoire" id="dlg-motif-coffre">
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                {move || match cible.get() {
                    Some((_, Geste::Retirer)) => view! {
                        <Alerte niveau=Niveau::Avertissement titre="Retirer la mise à disposition".to_string()>
                            <p>"Le titulaire ne verra plus ce document dans son coffre. S'il l'a déjà ouvert, il a pu l'enregistrer."</p>
                        </Alerte>
                    }.into_any(),
                    _ => view! { <p>"Le document redeviendra visible dans le coffre du titulaire."</p> }.into_any(),
                }}
                <ChampTexte id="cf-motif" libelle="Motif (3 à 500 caractères, conservé dans le journal)" valeur=motif requis=true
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
fn ListeNonOuverts(
    lignes: Vec<NonOuvertDto>,
    doc: RwSignal<Option<Uuid>>,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {lignes.into_iter().map(|n| {
                let id = n.document_id;
                let nature = libelle_nature(&n.nature_code);
                let accessible = format!("Voir les accusés : {nature}");
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{nature}</span>
                            <span class="texte-attenue">{format!("Mis à disposition le {}", n.depuis.format("%d/%m/%Y"))}</span>
                        </div>
                        <Bouton variante=Variante::Secondaire libelle_accessible=accessible
                            on_click=Callback::new(move |_| { doc.set(Some(id)); ouvert.set(true); })>"Accusés"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
pub fn ListeAccuses(
    accuses: Vec<AccuseDto>,
    classer: bool,
    geste: Callback<(Uuid, Geste)>,
) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {accuses.into_iter().map(|a| {
                let (etat, ton) = etat_accuse(&a);
                let id = a.mise_a_disposition_id;
                let retirer = classer && peut_retirer(&a);
                let rendre = classer && peut_rendre(&a);
                let qui = format!("{} — {}", libelle_titulaire(&a.titulaire), a.destinataire);
                let canal = format!("Depuis le {} — {}", a.depuis.format("%d/%m/%Y"), a.canal);
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{qui.clone()}</span>
                            <span class="texte-attenue">{canal}</span>
                        </div>
                        <Badge libelle=etat ton=ton/>
                        {retirer.then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Retirer pour {qui}")
                                on_click=Callback::new(move |_| geste.run((id, Geste::Retirer)))>"Retirer"</Bouton>
                        })}
                        {rendre.then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible="Rendre de nouveau disponible".to_string()
                                on_click=Callback::new(move |_| geste.run((id, Geste::Rendre)))>"Rendre"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
