//! Listes de demandes de copies (les miennes, à valider, la file de mon site) et le détail d'une demande, avec les
//! gestes que le serveur permet au lecteur.

use ent_types::demandes::{DetailCopiesDto, LigneCopiesDto, OptionsCopiesDto, ValidationCopiesDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Bouton, Confirmation, EtatVide, Selection, Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{echeance, libelle_etat, options_en_clair};
use crate::modules::cahier::fichiers::ouvrir_adresse;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn ListeCopies(
    lignes: Vec<LigneCopiesDto>,
    ouverte: RwSignal<Option<Uuid>>,
    options: OptionsCopiesDto,
    ecriture: Ecriture,
    #[prop(optional)] vide: &'static str,
) -> impl IntoView {
    if lignes.is_empty() {
        let titre = if vide.is_empty() {
            "Aucune demande de copies"
        } else {
            vide
        };
        return view! { <EtatVide titre=titre.to_string()/> }.into_any();
    }
    let options = StoredValue::new(options);
    view! {
        <ul class="ui-liste">
            {lignes.into_iter().map(|c| {
                let id = c.demande_id;
                let numero = c.numero.clone();
                let libelle = format!("Ouvrir la demande {numero}");
                let detail = format!(
                    "{} · {} copies {} ({}) · pour le {}{}{}",
                    libelle_etat(&c.etat),
                    c.copies_total,
                    if c.couleur { "en couleur" } else { "en noir et blanc" },
                    c.format.to_uppercase(),
                    c.pour_le.format("%d/%m/%Y"),
                    c.retrait_lieu.map(|l| format!(" · retrait : {l}")).unwrap_or_default(),
                    c.demandeur_nom.map(|n| format!(" · {n}")).unwrap_or_default(),
                );
                let repere = echeance(c.pour_le, aujourdhui())
                    .filter(|_| matches!(c.etat.as_str(), "a_valider" | "a_imprimer" | "en_impression"));
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{numero}</span>
                            <span class="ui-liste__detail">{detail}</span>
                            {repere.map(|r| view! { <strong>{r}</strong> })}
                        </div>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=libelle
                            on_click=Callback::new(move |_| ouverte.update(|o| *o = (*o != Some(id)).then_some(id)))>
                            {move || if ouverte.get() == Some(id) { "Fermer" } else { "Ouvrir" }}
                        </Bouton>
                        {move || (ouverte.get() == Some(id)).then(|| view! {
                            <Detail id=id options=options.get_value() ecriture=ecriture/>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn Detail(id: Uuid, options: OptionsCopiesDto, ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let detail: LocalResource<Result<DetailCopiesDto, ApiError>> = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().copies_detail(id).await }
    });
    view! {
        <div class="classe-section">
            {move || match detail.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la demande…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Contenu d=d options=options.clone() ecriture=ecriture version=version/> }.into_any(),
            }}
        </div>
    }
}

#[component]
fn Contenu(
    d: DetailCopiesDto,
    options: OptionsCopiesDto,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = d.demande_id;
    let a = |g: &str| d.gestes.iter().any(|x| x == g);
    let note = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let site_cible = RwSignal::new(String::new());
    let probleme = RwSignal::new("pdf_illisible".to_string());
    let annulation = RwSignal::new(false);
    let ouvrable = a("ouvrir");
    let lancer = move |message: &'static str,
                       futur: std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), ApiError>>>,
    >| {
        ecriture.lancer(async move {
            futur.await?;
            version.update(|v| *v += 1);
            Ok(message.to_string())
        });
    };
    let lieux: Vec<(String, String)> =
        std::iter::once((String::new(), "Lieu habituel".to_string()))
            .chain(
                options
                    .lieux
                    .iter()
                    .filter(|l| l.site_id == d.site_id)
                    .map(|l| (l.id.to_string(), l.libelle.clone())),
            )
            .collect();
    let autres_sites: Vec<(String, String)> = options
        .sites
        .iter()
        .filter(|s| s.site_id != d.site_id)
        .map(|s| (s.site_id.to_string(), s.libelle.clone()))
        .collect();
    let premier_autre = autres_sites
        .first()
        .map(|s| s.0.clone())
        .unwrap_or_default();
    site_cible.set(premier_autre);
    let cibles = d
        .cibles
        .iter()
        .map(|c| format!("{} : {}", c.libelle, c.effectif))
        .collect::<Vec<_>>()
        .join(" · ");
    let resume = format!(
        "{} exemplaire(s) · {} page(s) · {} copie(s)",
        d.exemplaires_total, d.pages_total, d.copies_total
    );
    let impression = options_en_clair(
        d.couleur,
        &d.format,
        d.recto_verso,
        d.agrafage,
        &d.finitions,
    );
    let gestes_reception = a("impression") || a("prete");
    let (
        peut_valider,
        peut_probleme,
        peut_transferer,
        peut_retiree,
        peut_annuler,
        peut_imprimer,
        peut_prete,
    ) = (
        a("valider"),
        a("probleme"),
        a("transferer") && !autres_sites.is_empty(),
        a("retiree"),
        a("annuler"),
        a("impression"),
        a("prete"),
    );
    view! {
        <p><strong>{d.objet.clone().unwrap_or_default()}</strong></p>
        <p><strong>{impression}</strong></p>
        <p>{resume}</p>
        {(!cibles.is_empty()).then(|| view! { <p>{cibles}</p> })}
        {d.consigne.clone().map(|c| view! { <p>{format!("Consigne : {c}")}</p> })}
        {d.validation_note.clone().map(|n| view! { <p>{format!("Note de la direction : {n}")}</p> })}
        <ul class="ui-liste" aria-label="Fichiers">
            {d.documents.iter().map(|f| {
                let fid = f.id;
                let libelle = format!("Ouvrir {}", f.nom);
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__titre">{f.nom.clone()}</span>
                        <span class="ui-liste__detail">{format!("{} page(s){}", f.pages, if f.efface { " · effacé" } else { "" })}</span>
                        {(ouvrable && !f.efface).then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=libelle
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    let l = session::client().copies_lien(id, fid).await?;
                                    ouvrir_adresse(&session::client().adresse_signee(&l.url)).map_err(ApiError::Conflit)?;
                                    Ok("Fichier ouvert.".to_string())
                                }))>"Ouvrir le fichier"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {peut_valider.then(|| view! {
            <ZoneTexte id=format!("cop-note-{id}") libelle="Note (obligatoire pour un refus)" valeur=note/>
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let n = note.get_untracked();
                    lancer("Demande validée.", Box::pin(async move {
                        session::client().copies_valider(id, &ValidationCopiesDto { accepter: true, note: Some(n).filter(|x| !x.trim().is_empty()) }).await.map(|_| ())
                    }));
                })>"Valider"</Bouton>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let n = note.get_untracked();
                    lancer("Demande refusée.", Box::pin(async move {
                        if n.trim().is_empty() {
                            return Err(ApiError::Invalide("un refus s'accompagne d'une note".to_string()));
                        }
                        session::client().copies_valider(id, &ValidationCopiesDto { accepter: false, note: Some(n) }).await.map(|_| ())
                    }));
                })>"Refuser"</Bouton>
        })}
        {peut_imprimer.then(|| view! {
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                on_click=Callback::new(move |_| lancer("En impression.", Box::pin(async move {
                    session::client().copies_impression(id).await.map(|_| ())
                })))>"Imprimer"</Bouton>
        })}
        {(gestes_reception && lieux.len() > 1).then(|| view! {
            <Selection id=format!("cop-lieu-{id}") libelle="Déposées à" valeur=lieu options=lieux/>
        })}
        {peut_prete.then(|| view! {
            <Bouton variante=Variante::Primaire taille=Taille::Compacte
                on_click=Callback::new(move |_| {
                    let l = Uuid::parse_str(&lieu.get_untracked()).ok();
                    lancer("Copies prêtes : le demandeur est prévenu.", Box::pin(async move {
                        session::client().copies_prete(id, l).await.map(|_| ())
                    }));
                })>"Prête"</Bouton>
        })}
        {peut_probleme.then(|| view! {
            <Selection id=format!("cop-probleme-{id}") libelle="Problème à signaler" valeur=probleme options=vec![
                ("pdf_illisible".into(), "Fichier illisible".into()),
                ("quantite_douteuse".into(), "Quantité à confirmer".into()),
                ("format_impossible".into(), "Format ou finition impossible ici".into()),
            ]/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                on_click=Callback::new(move |_| {
                    let p = probleme.get_untracked();
                    lancer("Problème signalé au demandeur.", Box::pin(async move { session::client().copies_probleme(id, &p).await }));
                })>"Signaler"</Bouton>
        })}
        {peut_transferer.then(|| view! {
            <Selection id=format!("cop-transfert-{id}") libelle="Envoyer à un autre site" valeur=site_cible options=autres_sites/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                on_click=Callback::new(move |_| {
                    let Ok(s) = Uuid::parse_str(&site_cible.get_untracked()) else { return };
                    lancer("Demande transférée.", Box::pin(async move { session::client().copies_transferer(id, s).await }));
                })>"Transférer"</Bouton>
        })}
        {peut_retiree.then(|| view! {
            <Bouton variante=Variante::Primaire taille=Taille::Compacte
                on_click=Callback::new(move |_| lancer("Retrait noté.", Box::pin(async move { session::client().copies_retiree(id).await })))>
                "J'ai retiré mes copies"
            </Bouton>
        })}
        {peut_annuler.then(|| view! {
            <Bouton variante=Variante::Danger taille=Taille::Compacte on_click=Callback::new(move |_| annulation.set(true))>
                "Annuler la demande"
            </Bouton>
            <Confirmation ouvert=annulation id=format!("cop-annulation-{id}") titre="Annuler cette demande de copies ?"
                message="Elle sort de la file d'impression et le fichier sera effacé plus tard." libelle_confirmer="Annuler la demande"
                libelle_annuler="La garder" danger=true
                on_confirmer=Callback::new(move |_| lancer("Demande annulée.", Box::pin(async move { session::client().copies_annuler(id).await })))/>
        })}
    }
}
