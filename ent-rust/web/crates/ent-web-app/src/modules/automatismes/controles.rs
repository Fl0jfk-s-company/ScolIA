//! Contrôles de cohérence et vigilance précoce (socle 31) : `/web/automatismes/controles`. Tout est éteint tant que
//! l'établissement ne l'a pas coché.

use ent_types::regles::*;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageControles() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Contrôles"/>
        <EnTetePage
            surtitre="Automatismes".to_string()
            titre="Contrôles de cohérence et vigilance".to_string()
            sous_titre="Les contrôles montrent les fiches à corriger ; ils ne corrigent rien eux-mêmes.".to_string()
        />
        <p><a href="/web/automatismes/regles">"Les règles de l'établissement"</a></p>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel || !moteur.get().a("automatismes.lire") => {
                view! { <AccesRefuse message="Cette page est réservée à l'administration et à la direction."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Corps/> }.into_any(),
        }}
    }
}

#[component]
fn Corps() -> impl IntoView {
    let page = LocalResource::new(|| async { session::client().controles().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| page.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match page.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des contrôles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Contenu p=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(p: PageControlesDto, ecriture: Ecriture) -> impl IntoView {
    let regler = p.peut_regler;
    view! {
        <ul class="per-liste">
            {p.controles.clone().into_iter().map(|c| view! { <Controle c=c regler=regler ecriture=ecriture/> }).collect_view()}
        </ul>
        <Vigilance p=p ecriture=ecriture/>
    }
}

#[component]
fn Controle(c: ControleDto, regler: bool, ecriture: Ecriture) -> impl IntoView {
    let (actif, code) = (c.actif, c.code.clone());
    let a_corriger = c
        .anomalies
        .iter()
        .filter(|a| a.ignoree_jusqu_au.is_none())
        .count();
    let titre = c.titre.clone();
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{c.titre.clone()}</strong>
                {if !actif {
                    view! { <Badge libelle="Non suivi".to_string() ton=TonEtat::Neutre/> }.into_any()
                } else if a_corriger == 0 {
                    view! { <Badge libelle="Rien à corriger".to_string() ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! { <Badge libelle=format!("{a_corriger} à corriger") ton=TonEtat::Avertissement/> }.into_any()
                }}
            </div>
            {regler.then(|| view! {
                <Bouton variante=Variante::Discret libelle_accessible=format!("{} : {titre}", if actif { "Ne plus suivre" } else { "Suivre" }) en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let code = code.clone();
                    ecriture.lancer(async move {
                        session::client().controle_activer(&code, !actif).await?;
                        Ok(if actif { "Contrôle arrêté." } else { "Contrôle suivi." }.to_string())
                    });
                })>{if actif { "Ne plus suivre" } else { "Suivre ce contrôle" }}</Bouton>
            })}
            {(!c.anomalies.is_empty()).then(|| view! {
                <ul>
                    {c.anomalies.into_iter().map(|a| view! { <Anomalie a=a regler=regler ecriture=ecriture/> }).collect_view()}
                </ul>
            })}
        </li>
    }
}

#[component]
fn Anomalie(a: AnomalieDto, regler: bool, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let mis_de_cote = a.ignoree_jusqu_au;
    let (l1, l2) = (a.libelle.clone(), a.libelle.clone());
    view! {
        <li>
            {format!("{} (depuis le {}) ", a.libelle, a.depuis.format("%d/%m/%Y"))}
            {a.prise.then(|| view! { <Badge libelle="Prise en charge".to_string() ton=TonEtat::Info/> })}
            {mis_de_cote.map(|d| view! { <span class="texte-attenue">{format!("Mise de côté jusqu'au {} ", d.format("%d/%m/%Y"))}</span> })}
            {(!a.prise && mis_de_cote.is_none()).then(|| view! {
                <Bouton variante=Variante::Discret libelle_accessible=format!("Je m'en occupe : {l1}") en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().anomalie_prendre(id).await?;
                    Ok("Prise en charge.".to_string())
                }))>"Je m'en occupe"</Bouton>
            })}
            {(regler && mis_de_cote.is_none()).then(|| view! {
                <Bouton variante=Variante::Discret libelle_accessible=format!("Normal ici, ne plus signaler pendant un an : {l2}") en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().anomalie_ignorer(id, "normal_ici", 365).await?;
                    Ok("Mise de côté pour un an.".to_string())
                }))>"Normal ici"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Vigilance(p: PageControlesDto, ecriture: Ecriture) -> impl IntoView {
    let actif = p.vigilance_active;
    let retards = RwSignal::new(p.seuil_retards.to_string());
    let absences = RwSignal::new(p.seuil_absences.to_string());
    let impact = RwSignal::new(false);
    let informees = RwSignal::new(false);
    let enregistrer = move |nouveau: bool| {
        let b = ReglerVigilanceBody {
            actif: nouveau,
            seuil_retards: retards.get_untracked().trim().parse().unwrap_or(0),
            seuil_absences: absences.get_untracked().trim().parse().unwrap_or(0),
            analyse_impact_faite: impact.get_untracked(),
            familles_informees: informees.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().suivi_vigilance_regler(&b).await?;
            Ok(if nouveau {
                "Vigilance active."
            } else {
                "Vigilance arrêtée."
            }
            .to_string())
        });
    };
    view! {
        <h2>"Élèves à rencontrer (vigilance)"</h2>
        <p class="texte-attenue">"Signale un élève qui réunit au moins deux indices sur quatre semaines : retards, absences, motifs d'absence refusés. Aucun score, rien n'est visible de l'élève ni de sa famille, et aucune décision n'est prise."</p>
        {actif.then(|| view! {
            {p.vigilance.is_empty().then(|| view! { <p>"Aucun élève à signaler."</p> })}
            <ul class="per-liste">
                {p.vigilance.into_iter().map(|e| {
                    let eleve = e.eleve_id;
                    view! {
                        <li class="per-carte">
                            <strong>{e.nom.clone()}</strong>
                            <span>{format!(" : {}", e.faits.join(", "))}</span>
                            <Bouton variante=Variante::Discret libelle_accessible=format!("Vu avec l'élève : {}", e.nom) en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().suivi_vigilance_vu(eleve).await?;
                                Ok("Retiré de la liste pour quatre semaines.".to_string())
                            }))>"Vu avec l'élève"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        })}
        {p.peut_regler_vigilance.then(|| view! {
            <details class="per-carte">
                <summary>{if actif { "Régler ou arrêter la vigilance" } else { "Activer la vigilance" }}</summary>
                <ChampTexte id="vig-retards" libelle="Retards à partir de" valeur=retards genre="number"/>
                <ChampTexte id="vig-absences" libelle="Absences à partir de" valeur=absences genre="number"/>
                {(!actif).then(|| view! {
                    <Case id="vig-impact" libelle="L'analyse d'impact (RGPD) a été faite." coche=impact/>
                    <Case id="vig-familles" libelle="Les familles en sont informées." coche=informees/>
                })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(true))>{if actif { "Enregistrer les seuils" } else { "Activer" }}</Bouton>
                {actif.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(false))>"Arrêter la vigilance"</Bouton>
                })}
            </details>
        })}
    }
}
