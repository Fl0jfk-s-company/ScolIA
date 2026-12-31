//! Personne de confiance (socle 35, IN9) : un titulaire désigne qui peut lire les convocations et les mesures de son
//! enfant ; la personne désignée les lit ici. Lecture seule : ni signature, ni accusé, ni relevé. Le serveur juge.

use chrono::NaiveDate;
use ent_web_api::inclusion_confiance::EleveDelegue;
use ent_web_ui::{Bouton, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

/// Chez le titulaire, pour l'enfant choisi. Rien ne s'affiche à qui n'a pas l'autorité (le serveur refuse).
#[component]
pub fn MaPersonneDeConfiance(eleve: Uuid) -> impl IntoView {
    let lu =
        LocalResource::new(
            move || async move { session::client().inclusion_delegations(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || lu.get().and_then(Result::ok).filter(|d| !d.delegations.is_empty() || !d.candidats.is_empty()).map(|d| {
            let fin_proposee = d.fin_proposee;
            view! {
                <h2 class="vs-section-titre">"Personne de confiance"</h2>
                <p class="texte-attenue">
                    "Elle lit les convocations et les mesures de votre enfant jusqu'à la date choisie. Elle ne signe rien et vous pouvez retirer cet accès à tout moment."
                </p>
                <ul class="jvs-liste">
                    {d.delegations.into_iter().map(|g| view! {
                        <li class="jvs-ligne">
                            <p>{format!("{} a accès jusqu'au {}", g.nom, date_longue(g.fin))}</p>
                            <Acces cle=g.id.to_string() nom=g.nom.clone() fin=g.fin nature=g.nature_visible
                                bouton="Enregistrer" en_cours=ecriture.en_cours
                                valider=Callback::new(move |(fin, nature)| ecriture.lancer(async move {
                                    session::client().inclusion_delegation_modifier(g.id, fin, nature).await?;
                                    Ok("Accès mis à jour.".to_string())
                                }))/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                libelle_accessible=format!("Retirer l'accès de {}", g.nom)
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().inclusion_delegation_revoquer(g.id).await?;
                                    Ok("Accès retiré.".to_string())
                                }))>"Retirer l'accès"</Bouton>
                        </li>
                    }).collect_view()}
                    {d.candidats.into_iter().map(|c| {
                        let personne = c.user_id;
                        view! {
                            <li class="jvs-ligne">
                                <p>{c.nom.clone()}</p>
                                <Acces cle=personne.to_string() nom=c.nom fin=fin_proposee nature=false
                                    bouton="Lui ouvrir la lecture" en_cours=ecriture.en_cours
                                    valider=Callback::new(move |(fin, nature)| ecriture.lancer(async move {
                                        session::client().inclusion_deleguer(eleve, personne, fin, nature).await?;
                                        Ok("Accès en lecture ouvert.".to_string())
                                    }))/>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }
        })}
    }
}

/// Date de fin et accord sur la nature exacte des réunions, décoché par défaut.
#[component]
fn Acces(
    cle: String,
    nom: String,
    fin: NaiveDate,
    nature: bool,
    bouton: &'static str,
    en_cours: RwSignal<bool>,
    valider: Callback<(NaiveDate, bool)>,
) -> impl IntoView {
    let jour = RwSignal::new(fin.to_string());
    let visible = RwSignal::new(nature);
    let (id_jour, id_nature) = (format!("conf-fin-{cle}"), format!("conf-nat-{cle}"));
    view! {
        <p>
            <label for=id_jour.clone()>"Jusqu'au "</label>
            <input id=id_jour type="date" prop:value=move || jour.get()
                on:input=move |e| jour.set(event_target_value(&e))/>
        </p>
        <p>
            <input id=id_nature.clone() type="checkbox" prop:checked=move || visible.get()
                on:change=move |e| visible.set(event_target_checked(&e))/>
            <label for=id_nature>
                " Lui montrer aussi le type exact des réunions (il peut révéler un accompagnement lié au handicap)"
            </label>
        </p>
        <Bouton variante=Variante::Discret en_cours=en_cours
            libelle_accessible=format!("{bouton} : {nom}")
            on_click=Callback::new(move |_| {
                if let Ok(j) = jour.get_untracked().parse::<NaiveDate>() {
                    valider.run((j, visible.get_untracked()));
                }
            })>{bouton}</Bouton>
    }
}

/// Chez la personne désignée : les enfants confiés. Rien ne s'affiche quand il n'y en a pas.
#[component]
pub fn ConfieAMoi() -> impl IntoView {
    let lu =
        LocalResource::new(|| async { session::client().inclusion_delegations_recues().await });
    view! {
        {move || match lu.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! { <Confie eleve=e/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Confie(eleve: EleveDelegue) -> impl IntoView {
    let id = eleve.eleve_id;
    let ouvert = RwSignal::new(false);
    let mesures = LocalResource::new(move || {
        let demande = ouvert.get();
        async move {
            if demande {
                Some(session::client().inclusion_mes_mesures(id).await)
            } else {
                None
            }
        }
    });
    view! {
        <h2 class="vs-section-titre">{format!("Confié à votre lecture : {} {}", eleve.prenom, eleve.nom)}</h2>
        {eleve.convocations.is_empty().then(|| view! { <p class="texte-attenue">"Aucune réunion."</p> })}
        <ul class="jvs-liste">
            {eleve.convocations.into_iter().map(|c| view! {
                <li class="jvs-ligne">
                    {format!("{} du {}{}{}{}", c.nature, date_longue(c.jour),
                        c.heure.map(|h| format!(" à {}", h.format("%H h %M"))).unwrap_or_default(),
                        c.lieu.map(|l| format!(", {l}")).unwrap_or_default(),
                        if c.statut == "annulee" { " (annulée)" } else { "" })}
                </li>
            }).collect_view()}
        </ul>
        {move || (!ouvert.get()).then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Voir les mesures en place"</Bouton>
        })}
        {move || mesures.get().flatten().map(|r| match r {
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mesures.refetch())/> }.into_any(),
            Ok(l) if l.is_empty() => view! { <p class="texte-attenue">"Aucune mesure en place."</p> }.into_any(),
            Ok(l) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|m| view! {
                        <li class="jvs-ligne"><strong>{m.libelle}</strong><p>{m.explication}</p></li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        })}
    }
}

/// Réglage de l'établissement, sur la page des réglages de l'inclusion.
#[component]
pub fn ReglagePersonneDeConfiance() -> impl IntoView {
    let lu =
        LocalResource::new(|| async { session::client().inclusion_delegation_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    view! {
        <h2 class="vs-section-titre">"Personne de confiance"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match lu.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
            Some(Ok(r)) => {
                let active = r.active;
                view! {
                    <p>{if active {
                        "Les familles peuvent désigner une personne de confiance, en lecture seule."
                    } else {
                        "La personne de confiance n'est pas proposée : les accès déjà donnés sont suspendus."
                    }}</p>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().inclusion_delegation_regler(!active).await?;
                            Ok("Réglage enregistré.".to_string())
                        }))>
                        {if active { "Ne plus proposer" } else { "Proposer aux familles" }}
                    </Bouton>
                }.into_any()
            }
        }}
    }
}
