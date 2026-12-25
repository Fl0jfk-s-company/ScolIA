//! Côté équipe : ce que les familles verront (avec aperçu), pièces demandées, réponses reçues et parents à joindre
//! autrement.

use ent_types::voyages_familles::{
    GestionFamilleDto, InfoFamilleDto, PieceDemandeeSaisieDto, SuiviFamilleDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

use super::famille::InformationsPratiques;
use super::modele_famille::compte_paniers;

#[component]
pub fn EspaceFamille(id: Uuid) -> impl IntoView {
    let g = LocalResource::new(
        move || async move { session::client().voyage_espace_famille(id).await },
    );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| g.refetch()));
    view! {
        {move || match g.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de l'espace famille…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| g.refetch())/> }.into_any(),
            Some(Ok(g)) => view! { <Contenu id=id g=g ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(id: Uuid, g: GestionFamilleDto, ecriture: Ecriture) -> impl IntoView {
    let sans_compte: Vec<String> = g
        .suivi
        .iter()
        .filter(|s| s.sans_compte)
        .map(|s| format!("{} {}", s.nom, s.prenom))
        .collect();
    let pieces = StoredValue::new(g.pieces.clone());
    let panier_demande = g.info.demander_panier;
    let (etab, maison, sans) = compte_paniers(g.suivi.iter().map(|s| s.panier.as_deref()));
    view! {
        <section aria-labelledby="voy-famille">
            <h2 id="voy-famille" class="vs-section-titre">"Espace des familles"</h2>
            <RetourEcriture ecriture=ecriture/>
            {if g.peut_modifier {
                view! { <Formulaire id=id info=g.info.clone() ecriture=ecriture/> }.into_any()
            } else {
                view! { <InformationsPratiques info=g.info.clone()/> }.into_any()
            }}
            <h3>"Documents demandés aux familles"</h3>
            {g.pieces.is_empty().then(|| view! { <p class="texte-attenue">"Aucun document demandé."</p> })}
            <ul class="ui-liste">
                {g.pieces.iter().map(|p| {
                    let (piece, libelle, peut) = (p.id, p.libelle.clone(), g.peut_modifier);
                    let recus = g.suivi.iter().filter(|s| s.depots.iter().any(|d| d.piece_id == piece)).count();
                    let total = g.suivi.len();
                    view! {
                        <li class="ui-liste__element">
                            <span>{format!("{libelle} · {recus} reçu(s) sur {total}")}</span>
                            {peut.then(|| view! {
                                <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer la demande {libelle}")
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().voyage_piece_retirer(id, piece).await?;
                                        Ok("Demande retirée.".to_string())
                                    }))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {g.peut_modifier.then(|| view! { <DemandePiece id=id ecriture=ecriture/> })}
            {(!g.suivi.is_empty()).then(|| view! {
                <h3>"Réponses des familles"</h3>
                {panier_demande.then(|| view! {
                    <p>{format!("Paniers : {etab} de l'établissement, {maison} de la maison, {sans} sans réponse.")}</p>
                })}
                <ul class="ui-liste">
                    {g.suivi.iter().cloned().map(|s| view! { <Suivi id=id s=s pieces=pieces/> }).collect_view()}
                </ul>
            })}
            {(!sans_compte.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Info titre=format!("{} élève(s) sans parent ayant un compte", sans_compte.len())>
                    <p>"Ces familles ne reçoivent rien en ligne : les prévenir autrement (mot, téléphone, secrétariat)."</p>
                    <ul>{sans_compte.clone().into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul>
                </Alerte>
            })}
        </section>
    }
}

#[component]
fn Formulaire(id: Uuid, info: InfoFamilleDto, ecriture: Ecriture) -> impl IntoView {
    let programme = RwSignal::new(info.programme.unwrap_or_default());
    let valise = RwSignal::new(info.valise.unwrap_or_default());
    let argent = RwSignal::new(info.argent_prevoir.unwrap_or_default());
    let panier = RwSignal::new(info.demander_panier);
    let telephone = RwSignal::new(info.demander_telephone);
    let apercu = RwSignal::new(false);
    let saisie = move || {
        let t = |s: RwSignal<String>| Some(s.get()).filter(|v| !v.trim().is_empty());
        InfoFamilleDto {
            programme: t(programme),
            valise: t(valise),
            argent_prevoir: t(argent),
            demander_panier: panier.get(),
            demander_telephone: telephone.get(),
        }
    };
    view! {
        <ZoneTexte id="voy-fam-programme" libelle="Programme" valeur=programme/>
        <ZoneTexte id="voy-fam-valise" libelle="Dans la valise" valeur=valise/>
        <ZoneTexte id="voy-fam-argent" libelle="Argent à prévoir" valeur=argent/>
        <Case id="voy-fam-panier" libelle="Demander le choix du panier-repas" coche=panier/>
        <Case id="voy-fam-tel" libelle="Demander un téléphone joignable pendant la sortie" coche=telephone/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| apercu.update(|a| *a = !*a))>
            "Aperçu pour les familles"
        </Bouton>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let s = saisie();
            ecriture.lancer(async move {
                session::client().voyage_info_famille_ecrire(id, &s).await?;
                Ok("Informations enregistrées : les familles les voient sur la page de la sortie.".to_string())
            });
        })>"Enregistrer"</Bouton>
        {move || apercu.get().then(|| view! { <div aria-label="Aperçu"><InformationsPratiques info=saisie()/></div> })}
    }
}

#[component]
fn DemandePiece(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let consigne = RwSignal::new(String::new());
    let limite = RwSignal::new(String::new());
    view! {
        <ChampTexte id="voy-fam-piece" libelle="Document à demander" valeur=libelle aide="Par exemple : copie de la carte d'identité."/>
        <ChampTexte id="voy-fam-consigne" libelle="Consigne (facultative)" valeur=consigne/>
        <ChampTexte id="voy-fam-limite" libelle="À rendre pour le (facultatif)" genre="date" valeur=limite/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let p = PieceDemandeeSaisieDto {
                libelle: libelle.get_untracked(),
                consigne: Some(consigne.get_untracked()).filter(|c| !c.trim().is_empty()),
                date_limite: limite.get_untracked().parse().ok(),
            };
            if p.libelle.trim().is_empty() {
                ecriture.erreur.set(Some("Indiquez le document demandé.".into()));
                return;
            }
            ecriture.lancer(async move {
                session::client().voyage_piece_demander(id, &p).await?;
                Ok("Document demandé aux familles.".to_string())
            });
        })>"Demander ce document"</Bouton>
    }
}

#[component]
fn Suivi(
    id: Uuid,
    s: SuiviFamilleDto,
    pieces: StoredValue<Vec<ent_types::voyages_familles::PieceDemandeeDto>>,
) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let nom = format!("{} {}", s.nom, s.prenom);
    let tel =
        (!s.telephones.is_empty()).then(|| format!("Téléphone : {}", s.telephones.join(", ")));
    let panier = s.panier.as_deref().map(|p| {
        if p == "famille" {
            "Repas de la maison"
        } else {
            "Panier de l'établissement"
        }
    });
    let depots = s.depots;
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom.clone()}</span>
                {tel.map(|t| view! { <span class="ui-liste__detail">{t}</span> })}
                {panier.map(|t| view! { <span class="ui-liste__detail">{t}</span> })}
                {depots.into_iter().filter_map(|d| {
                    let libelle = pieces.with_value(|p| p.iter().find(|x| x.id == d.piece_id).map(|x| x.libelle.clone()))?;
                    let fichier = d.nom.clone().unwrap_or_else(|| "document".to_string());
                    let depot = d.id;
                    let accessible = format!("Télécharger {libelle} de {nom}");
                    Some(view! {
                        <Bouton variante=Variante::Discret libelle_accessible=accessible on_click=Callback::new(move |_| {
                            let fichier = fichier.clone();
                            erreur.set(None);
                            leptos::task::spawn_local(async move {
                                match session::client().voyage_piece_deposee(id, depot).await {
                                    Ok(o) => if let Err(m) = enregistrer_telechargement(&fichier, "application/octet-stream", &o) {
                                        erreur.set(Some(m));
                                    },
                                    Err(e) => erreur.set(Some(e.message_utilisateur())),
                                }
                            });
                        })>{libelle}</Bouton>
                    })
                }).collect_view()}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            </div>
        </li>
    }
}
