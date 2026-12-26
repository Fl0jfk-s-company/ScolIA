//! Réglages de la reprographie par site (direction) : seuil, délai, couleur, finitions, lieux, réceptionnaires ;
//! et les compteurs du mois.

use chrono::{Datelike, NaiveDate};
use ent_types::demandes::{
    AgentCopiesDto, CompteursCopiesDto, OptionsCopiesDto, ReglageSiteCopiesDto, SiteCopiesDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Reglages(options: OptionsCopiesDto, ecriture: Ecriture) -> impl IntoView {
    let agents: LocalResource<Result<Vec<AgentCopiesDto>, ApiError>> =
        LocalResource::new(|| async { session::client().copies_agents().await });
    view! {
        <details class="classe-section">
            <summary>"Réglages de la reprographie"</summary>
            {options.sites.iter().map(|s| {
                let lieux: Vec<String> = options.lieux.iter().filter(|l| l.site_id == s.site_id).map(|l| l.libelle.clone()).collect();
                view! { <ReglageSite site=s.clone() lieux=lieux agents=agents ecriture=ecriture/> }
            }).collect_view()}
        </details>
    }
}

#[component]
fn ReglageSite(
    site: SiteCopiesDto,
    lieux: Vec<String>,
    agents: LocalResource<Result<Vec<AgentCopiesDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = site.site_id;
    let seuil = RwSignal::new(site.seuil_copies.to_string());
    let delai = RwSignal::new(site.delai_jours.to_string());
    let rappel = RwSignal::new(site.rappel_retrait_jours.to_string());
    let conservation = RwSignal::new(site.conservation_jours.to_string());
    let couleur = RwSignal::new(site.couleur_a_valider);
    let perfo = RwSignal::new(site.perforation);
    let plast = RwSignal::new(site.plastification);
    let reliure = RwSignal::new(site.reliure);
    let a3 = RwSignal::new(site.a3);
    let nouveau_lieu = RwSignal::new(String::new());
    let agent = RwSignal::new(String::new());
    let enregistrer = move |_| {
        let n = |s: RwSignal<String>| s.get_untracked().trim().parse::<i32>().ok();
        let (Some(seuil), Some(delai), Some(rappel), Some(conservation)) =
            (n(seuil), n(delai), n(rappel), n(conservation))
        else {
            ecriture.lancer(async {
                Err::<String, _>(ApiError::Invalide("saisissez des nombres".into()))
            });
            return;
        };
        let petit = |v: i32| i16::try_from(v).unwrap_or(i16::MAX);
        let r = ReglageSiteCopiesDto {
            seuil_copies: seuil,
            delai_jours: petit(delai),
            couleur_a_valider: couleur.get_untracked(),
            perforation: perfo.get_untracked(),
            plastification: plast.get_untracked(),
            reliure: reliure.get_untracked(),
            a3: a3.get_untracked(),
            rappel_retrait_jours: petit(rappel),
            conservation_jours: petit(conservation),
        };
        ecriture.lancer(async move {
            session::client().copies_regler_site(id, &r).await?;
            Ok("Réglages du site enregistrés.".to_string())
        });
    };
    view! {
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">{site.libelle.clone()}</legend>
            <ChampTexte id=format!("cop-seuil-{id}") libelle="Copies noir et blanc acceptées sans validation" valeur=seuil inputmode="numeric"/>
            <Case id=format!("cop-coul-{id}") libelle="La couleur est validée par la direction" coche=couleur/>
            <ChampTexte id=format!("cop-delai-{id}") libelle="Délai conseillé (jours ouvrés)" valeur=delai inputmode="numeric"/>
            <ChampTexte id=format!("cop-rappel-{id}") libelle="Rappel si non retirées après (jours)" valeur=rappel inputmode="numeric"/>
            <ChampTexte id=format!("cop-conserv-{id}") libelle="Fichier effacé après le retrait (jours)" valeur=conservation inputmode="numeric"/>
            <Case id=format!("cop-perfo-{id}") libelle="Perforation proposée" coche=perfo/>
            <Case id=format!("cop-plast-{id}") libelle="Plastification proposée" coche=plast/>
            <Case id=format!("cop-reliure-{id}") libelle="Reliure proposée" coche=reliure/>
            <Case id=format!("cop-a3-{id}") libelle="Format A3 proposé" coche=a3/>
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>

            <p>{format!("Lieux de retrait : {}", if lieux.is_empty() { "aucun".to_string() } else { lieux.join(", ") })}</p>
            <ChampTexte id=format!("cop-lieu-nouveau-{id}") libelle="Ajouter un lieu de retrait" valeur=nouveau_lieu/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                let l = nouveau_lieu.get_untracked();
                ecriture.lancer(async move {
                    session::client().copies_ajouter_lieu(id, &l).await?;
                    nouveau_lieu.set(String::new());
                    Ok("Lieu ajouté.".to_string())
                });
            })>"Ajouter ce lieu"</Bouton>

            {move || match agents.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du personnel…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let designes: Vec<AgentCopiesDto> = l.iter().filter(|a| a.sites.contains(&id)).cloned().collect();
                    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une personne".to_string()))
                        .chain(l.iter().filter(|a| !a.sites.contains(&id)).map(|a| (a.agent_id.to_string(), a.nom.clone())))
                        .collect();
                    view! {
                        {designes.is_empty().then(|| view! { <p role="status">"Personne n'imprime encore pour ce site : désignez quelqu'un."</p> })}
                        <ul class="ui-liste" aria-label="Personnes qui impriment">
                            {designes.into_iter().map(|a| {
                                let aid = a.agent_id;
                                let libelle = format!("Retirer {}", a.nom);
                                view! {
                                    <li class="ui-liste__element">
                                        <span class="ui-liste__titre">{a.nom.clone()}</span>
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=libelle on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().copies_designer(id, aid, false).await?;
                                                agents.refetch();
                                                Ok("Désignation retirée.".to_string())
                                            });
                                        })>"Retirer"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <Selection id=format!("cop-agent-{id}") libelle="Désigner qui imprime" valeur=agent options=choix/>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                            let Ok(a) = Uuid::parse_str(&agent.get_untracked()) else { return };
                            ecriture.lancer(async move {
                                session::client().copies_designer(id, a, true).await?;
                                agents.refetch();
                                Ok("Personne désignée.".to_string())
                            });
                        })>"Désigner"</Bouton>
                    }.into_any()
                }
            }}
        </fieldset>
    }
}

/// Copies imprimées par mois, par site et par personne, avec l'export.
#[component]
pub fn Compteurs(sites: Vec<SiteCopiesDto>) -> impl IntoView {
    let mois = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| {
        let j = aujourdhui();
        if mois.get_untracked().is_empty() {
            mois.set(format!("{:04}-{:02}", j.year(), j.month()));
        }
    });
    let lecture: LocalResource<Result<Option<CompteursCopiesDto>, ApiError>> =
        LocalResource::new(move || {
            let m = choisi.get();
            async move {
                match m {
                    None => Ok(None),
                    Some(m) => session::client().copies_compteurs(m).await.map(Some),
                }
            }
        });
    let erreur = RwSignal::new(None::<String>);
    let nom_site = StoredValue::new(sites);
    view! {
        <details class="classe-section">
            <summary>"Compteurs du mois"</summary>
            <ChampTexte id="cop-mois" libelle="Mois" genre="month" valeur=mois/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                match NaiveDate::parse_from_str(&format!("{}-01", mois.get_untracked()), "%Y-%m-%d") {
                    Ok(d) => { erreur.set(None); choisi.set(Some(d)); }
                    Err(_) => erreur.set(Some("Choisissez un mois.".to_string())),
                }
            })>"Voir"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            {move || match lecture.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des compteurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lecture.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(c))) if c.lignes.is_empty() => view! { <p>"Aucune copie ce mois-là."</p> }.into_any(),
                Some(Ok(Some(c))) => {
                    let csv = c.csv.clone();
                    let nom_de = move |id: Uuid| nom_site.with_value(|s| s.iter().find(|x| x.site_id == id).map(|x| x.libelle.clone()).unwrap_or_default());
                    view! {
                        <table class="ui-tableau">
                            <caption>"Copies imprimées"</caption>
                            <thead><tr><th scope="col">"Site"</th><th scope="col">"Demandeur"</th><th scope="col">"Couleur"</th><th scope="col">"Demandes"</th><th scope="col">"Copies"</th></tr></thead>
                            <tbody>
                                {c.lignes.into_iter().map(|l| view! {
                                    <tr>
                                        <td>{nom_de(l.site_id)}</td>
                                        <td>{l.demandeur_nom}</td>
                                        <td>{if l.couleur { "oui" } else { "non" }}</td>
                                        <td>{l.demandes}</td>
                                        <td>{l.copies}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                            let _ = enregistrer_telechargement("compteurs-copies.csv", "text/csv", csv.as_bytes());
                        })>"Télécharger (CSV)"</Bouton>
                    }.into_any()
                }
            }}
        </details>
    }
}
