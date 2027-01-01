//! Règlement et liens utiles du CDI (CDI-109, 206), bilan de l'année (CDI-245), contrôle de conservation (CDI-268) et
//! fiche de registre (CDI-288).

use ent_types::cdi_vie::{
    BilanAnnuelCdiDto, NouvelleRessourceCdiDto, ReglementCdiDto, RessourceCdiDto,
};
use ent_web_ui::{Bouton, ChampTexte, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;

use super::modele::{adresse_fichier, libelle_nature, DroitsCdi};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

fn texte_bilan(b: &BilanAnnuelCdiDto) -> String {
    let mut s = format!(
        "CDI : bilan depuis le {}\r\n\r\nPrêts : {}\r\nRéservations : {}\r\nNotices ajoutées : {}\r\nExemplaires entrés : {}\r\nExemplaires sortis de l'inventaire : {}\r\nPertes constatées : {}\r\nPassages au CDI : {}\r\n",
        date_longue(b.depuis),
        b.prets,
        b.reservations,
        b.notices_ajoutees,
        b.exemplaires_entres,
        b.exemplaires_retires,
        b.pertes,
        b.passages
    );
    s.push_str(&format!(
        "Même période l'an dernier : {} prêts, {} passages\r\n",
        b.prets_n1, b.passages_n1
    ));
    if let Some(n) = b.eleves_accueillis {
        s.push_str(&format!("Élèves accueillis : {n}\r\n"));
    }
    if !b.prets_par_nature.is_empty() {
        s.push_str("\r\nPrêts par nature de document\r\n");
        for (nature, n) in &b.prets_par_nature {
            s.push_str(&format!("{} : {n}\r\n", libelle_nature(nature)));
        }
    }
    s
}

fn fiche_registre(delai_jours: i32) -> String {
    format!(
        "FICHE DE REGISTRE (article 30 du RGPD) : prêts et présences au CDI\r\n\r\n\
Finalité : gérer le fonds documentaire, les prêts, les réservations et l'accueil au CDI.\r\n\
Personnes concernées : élèves, personnels.\r\n\
Données : identité, carte d'emprunteur, documents prêtés ou réservés, dates, passages au CDI, constats de perte.\r\n\
Destinataires : professeur documentaliste et personnes habilitées au prêt ; vie scolaire pour les présences ; les familles voient des nombres et une échéance, jamais un titre.\r\n\
Durée : le lien entre une personne et un document rendu est effacé {delai_jours} jours après le retour.\r\n\
Sécurité : droits par rôle, cloisonnement par établissement, jetons de carte non lisibles.\r\n\
Base légale et responsable du traitement : à compléter par l'établissement.\r\n"
    )
}

/// Ce que chacun lit : le règlement et les liens.
#[component]
pub fn InfosCdi() -> impl IntoView {
    let infos = LocalResource::new(|| async { session::client().cdi_infos().await });
    view! {
        {move || match infos.get() {
            Some(Ok(i)) if !i.reglement.is_empty() || !i.ressources.is_empty() => view! {
                <section aria-labelledby="cdi-infos">
                    <h2 id="cdi-infos" class="vs-section-titre">"Le CDI : règlement et liens utiles"</h2>
                    {(!i.reglement.is_empty()).then(|| view! { <details><summary>"Règlement du CDI"</summary><p style="white-space: pre-line">{i.reglement.clone()}</p></details> })}
                    <ul class="voy-liste voy-liste--simple">
                        {i.ressources.into_iter().map(|r| view! { <Lien r=r/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Lien(r: RessourceCdiDto) -> impl IntoView {
    let rubrique = (!r.rubrique.is_empty()).then(|| format!(" · {}", r.rubrique));
    // Le serveur n'accepte que https ; on le revérifie avant de poser le lien.
    let adresse = r.adresse.starts_with("https://").then_some(r.adresse);
    view! {
        <li class="voy-ligne">
            <span>
                <a href=adresse rel="noopener noreferrer" target="_blank">{format!("{} (nouvel onglet)", r.titre)}</a>
                {rubrique}
            </span>
        </li>
    }
}

#[component]
pub fn Bilan(droits: DroitsCdi) -> impl IntoView {
    view! {
        {droits.cataloguer.then(|| view! {
            <BilanAnnuel/>
            <Informations/>
        })}
        {droits.parametrer.then(|| view! { <Conservation/> })}
    }
}

#[component]
fn BilanAnnuel() -> impl IntoView {
    let bilan = LocalResource::new(|| async { session::client().cdi_bilan_annuel().await });
    view! {
        <section aria-labelledby="cdi-bilan-annuel">
            <h2 id="cdi-bilan-annuel" class="vs-section-titre">"Bilan de l'année"</h2>
            {move || match bilan.get() {
                None => view! { <Squelette lignes=4 libelle="Calcul du bilan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
                Some(Ok(b)) => {
                    let texte = texte_bilan(&b);
                    let bilan_data = adresse_fichier("text/plain", &texte);
                    view! {
                        <p style="white-space: pre-line">{texte}</p>
                        <p><a href=bilan_data download="bilan-cdi.txt">"Télécharger le bilan"</a></p>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Le documentaliste tient le règlement et les liens.
#[component]
fn Informations() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let infos = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_infos().await }
    });
    let reglement = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let adresse = RwSignal::new(String::new());
    let rubrique = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(i)) = infos.get() {
            reglement.set(i.reglement);
        }
    });
    view! {
        <section aria-labelledby="cdi-informations">
            <h2 id="cdi-informations" class="vs-section-titre">"Règlement et liens montrés aux élèves"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ZoneTexte id="cdi-reglement" libelle="Règlement du CDI" valeur=reglement/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let d = ReglementCdiDto { texte: reglement.get_untracked() };
                ecriture.lancer(async move {
                    session::client().cdi_poser_reglement(&d).await?;
                    Ok("Règlement enregistré.".to_string())
                })
            })>"Enregistrer le règlement"</Bouton>
            <ul class="voy-liste voy-liste--simple">
                {move || infos.get().and_then(|r| r.ok()).map(|i| i.ressources.into_iter().map(|r| {
                    let id = r.id;
                    view! {
                        <li class="voy-ligne">
                            <span>{format!("{} · {}", r.titre, r.adresse)}</span>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().cdi_retirer_ressource(id).await?;
                                    Ok("Lien retiré.".to_string())
                                })
                            })>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view())}
            </ul>
            <ChampTexte id="cdi-lien-titre" libelle="Titre du lien" valeur=titre/>
            <ChampTexte id="cdi-lien-adresse" libelle="Adresse (https://…)" valeur=adresse/>
            <ChampTexte id="cdi-lien-rubrique" libelle="Rubrique (facultatif)" valeur=rubrique/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let n = NouvelleRessourceCdiDto { titre: titre.get_untracked(), adresse: adresse.get_untracked(), rubrique: rubrique.get_untracked() };
                ecriture.lancer(async move {
                    session::client().cdi_ajouter_ressource(&n).await?;
                    titre.set(String::new());
                    adresse.set(String::new());
                    Ok("Lien ajouté.".to_string())
                })
            })>"Ajouter le lien"</Bouton>
        </section>
    }
}

#[component]
fn Conservation() -> impl IntoView {
    let controle =
        LocalResource::new(|| async { session::client().cdi_controle_conservation().await });
    view! {
        <section aria-labelledby="cdi-conservation">
            <h2 id="cdi-conservation" class="vs-section-titre">"Protection des données"</h2>
            {move || match controle.get() {
                None => view! { <Squelette lignes=2 libelle="Contrôle en cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controle.refetch())/> }.into_any(),
                Some(Ok(c)) => {
                    let registre_data = adresse_fichier("text/plain", &fiche_registre(c.delai_jours));
                    view! {
                        <p>{format!("Lien effacé {} jours après le retour. Prêts déjà déliés : {}. En retard d'effacement : {}.", c.delai_jours, c.prets_delies, c.en_retard_de_deliement)}</p>
                        <p><a href=registre_data download="registre-cdi.txt">"Fiche de registre à compléter"</a></p>
                    }.into_any()
                }
            }}
        </section>
    }
}
