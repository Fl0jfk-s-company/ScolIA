//! Cellule de veille (SO7) : actions et référent d'une situation, information de la famille, réunions ;
//! agrégats et pastille (SO9). Aucun texte libre : rien de clinique.

use ent_web_api::{PastilleDto, ReunionVeilleDto, SituationVeilleDto};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::libelle_motif_veille;
use super::modele_social::{choix, effectif, libelle, ACTIONS_VEILLE, CLOTURES, DECISIONS};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

/// Tout ce qui se fait sur une situation : actions, référent, famille, clôture motivée.
#[component]
pub(super) fn SuiviSituation(situation: Uuid, ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let interne = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let actions = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().suivi_veille_actions(situation).await }
    });
    let titulaires = LocalResource::new(move || async move {
        session::client().suivi_veille_titulaires(situation).await
    });
    let action = RwSignal::new("tutorat".to_string());
    let echeance = RwSignal::new(String::new());
    let responsable = RwSignal::new(None::<(Uuid, String)>);
    let qui = RwSignal::new(String::new());
    let information = RwSignal::new(None::<Uuid>);
    let motif = RwSignal::new("objectifs_atteints".to_string());
    let confirmer_clore = RwSignal::new(false);
    let ajouter = move |_| {
        let (Some((r, _)), Ok(le)) = (
            responsable.get_untracked(),
            echeance.get_untracked().parse::<chrono::NaiveDate>(),
        ) else {
            interne
                .erreur
                .set(Some("Choisissez le responsable et l'échéance.".into()));
            return;
        };
        let a = action.get_untracked();
        interne.lancer(async move {
            session::client()
                .suivi_veille_ajouter_action(situation, &a, r, le)
                .await
                .map(|()| "Action ajoutée.".to_string())
        });
    };
    let designer = move |(u, _): (Uuid, String)| {
        interne.lancer(async move {
            session::client()
                .suivi_veille_referent(situation, u)
                .await
                .map(|()| "Référent désigné.".to_string())
        });
    };
    let informer = move |_| {
        let Ok(t) = Uuid::parse_str(&qui.get_untracked()) else {
            interne.erreur.set(Some("Choisissez le titulaire.".into()));
            return;
        };
        interne.lancer(async move {
            let i = session::client()
                .suivi_veille_informer_famille(situation, t)
                .await?;
            information.try_set(Some(i));
            Ok("Information de la famille consignée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=interne/>
        {move || match actions.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des actions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actions.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().map(|a| {
                    let id = a.id;
                    view! {
                        <li>
                            {format!("{} avant le {}", libelle(&ACTIONS_VEILLE, &a.action_code), date_longue(a.echeance))}
                            {match a.faite_le {
                                Some(d) => view! { <span class="texte-attenue">{format!(" · faite le {}", date_heure_paris(d))}</span> }.into_any(),
                                None => view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| interne.lancer(async move {
                                        session::client().suivi_veille_action_faite(id).await.map(|()| "Action faite.".to_string())
                                    }))>"Marquer faite"</Bouton>
                                }.into_any(),
                            }}
                        </li>
                    }
                }).collect_view()}</ul>
            }.into_any(),
        }}
        <h3>"Ajouter une action"</h3>
        <Selection id=format!("vei-action-{situation}") libelle="Action" valeur=action options=choix(&ACTIONS_VEILLE)/>
        <ChampTexte id=format!("vei-ech-{situation}") libelle="Échéance" valeur=echeance genre="date"/>
        <RecherchePersonnel id=format!("vei-resp-{situation}") libelle="Responsable (membre de la cellule)" on_choisir=Callback::new(move |v| responsable.set(Some(v)))/>
        {move || responsable.get().map(|(_, n)| view! { <p>{format!("Responsable : {n}")}</p> })}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter l'action"</Bouton>
        <h3>"Référent"</h3>
        <RecherchePersonnel id=format!("vei-ref-{situation}") libelle="Désigner un référent" action="Désigner" on_choisir=Callback::new(designer)/>
        <h3>"Famille"</h3>
        {move || match titulaires.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <Selection id=format!("vei-fam-{situation}") libelle="Titulaire informé" valeur=qui
                    options={std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.iter().map(|t| (t.user_id.to_string(), t.nom.clone())))
                        .collect::<Vec<_>>()}/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(informer)>"Consigner l'information"</Bouton>
            }.into_any(),
            Some(Ok(_)) => view! { <p class="texte-attenue">"Aucun titulaire avec un compte."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| titulaires.refetch())/> }.into_any(),
            None => ().into_any(),
        }}
        {move || information.get().map(|i| view! {
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| interne.lancer(async move {
                session::client().suivi_veille_opposition_famille(i).await.map(|()| "Opposition consignée.".to_string())
            }))>"Consigner l'opposition de ce titulaire"</Bouton>
        })}
        <h3>"Clore"</h3>
        <Selection id=format!("vei-clo-{situation}") libelle="Motif de clôture" valeur=motif options=choix(&CLOTURES)/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer_clore.set(true))>"Clore la situation"</Bouton>
        <Confirmation ouvert=confirmer_clore id=format!("vei-clore-{situation}") titre="Clore la situation"
            message="La situation quitte le tableau de la cellule. Une clôture ne s'annule pas."
            libelle_confirmer="Clore" on_confirmer=Callback::new(move |_| {
                let m = motif.get_untracked();
                ecriture.lancer(async move {
                    session::client().suivi_veille_clore(situation, &m).await.map(|()| "Situation close.".to_string())
                });
            })/>
    }
}

/// Réunions de la cellule : les préparer, y relever une décision par situation, les tenir.
#[component]
pub(super) fn Reunions(situations: Vec<SituationVeilleDto>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reunions = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_veille_reunions().await }
    });
    let date = RwSignal::new(String::new());
    let preparer = move |_| {
        let Ok(le) = date.get_untracked().parse::<chrono::NaiveDate>() else {
            ecriture.erreur.set(Some("Choisissez la date.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .suivi_veille_preparer_reunion(le)
                .await
                .map(|()| "Réunion préparée.".to_string())
        });
    };
    let situations = StoredValue::new(situations);
    view! {
        <section aria-labelledby="vei-reunions-titre">
            <h2 id="vei-reunions-titre">"Réunions"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="vei-reu-date" libelle="Date de la réunion" valeur=date genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(preparer)>"Préparer la réunion"</Bouton>
            {move || match reunions.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réunions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reunions.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|r| view! {
                        <Reunion r=r situations=situations.get_value() ecriture=ecriture/>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Reunion(
    r: ReunionVeilleDto,
    situations: Vec<SituationVeilleDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = r.id;
    let situation = RwSignal::new(String::new());
    let decision = RwSignal::new("maintenir".to_string());
    let confirmer = RwSignal::new(false);
    let relever = move |_| {
        let Ok(s) = Uuid::parse_str(&situation.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez la situation.".into()));
            return;
        };
        let d = decision.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .suivi_veille_point(id, s, &d)
                .await
                .map(|()| "Décision relevée.".to_string())
        });
    };
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(situations.iter().map(|s| {
            (
                s.id.to_string(),
                format!(
                    "{} · {} depuis le {}",
                    s.eleve_nom,
                    libelle_motif_veille(&s.motif_code),
                    date_heure_paris(s.ouverte_le)
                ),
            )
        }))
        .collect();
    view! {
        <li class="jvs-ligne">
            <p>{format!("Réunion du {} · {} décision(s){}", date_longue(r.prevue_le), r.points, if r.tenue_le.is_some() { " · tenue" } else { "" })}</p>
            {r.tenue_le.is_none().then(|| view! {
                <Selection id=format!("vei-reu-s-{id}") libelle="Situation" valeur=situation options=options/>
                <Selection id=format!("vei-reu-d-{id}") libelle="Décision" valeur=decision options=choix(&DECISIONS)/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(relever)>"Relever la décision"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Marquer la réunion tenue"</Bouton>
                <Confirmation ouvert=confirmer id=format!("vei-tenir-{id}") titre="Marquer la réunion tenue"
                    message="Le relevé des décisions est figé : plus rien ne s'y ajoute ensuite."
                    libelle_confirmer="Marquer tenue" on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().suivi_veille_tenir(id).await.map(|()| "Réunion marquée tenue.".to_string())
                    }))/>
            })}
        </li>
    }
}

/// Agrégats de l'année (petits effectifs masqués par le serveur). Rien pour qui n'y a pas droit.
#[component]
pub(super) fn Agregats() -> impl IntoView {
    let stats = LocalResource::new(|| async { session::client().suivi_statistiques().await });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        {move || match stats.get() {
            Some(Ok(s)) => view! {
                <Alerte niveau=Niveau::Info titre=format!("Activité {}", s.annee)>
                    {format!(
                        "Entretiens : {} · demandes d'élèves : {} · situations de veille : {} · aides demandées : {}",
                        effectif(s.entretiens), effectif(s.demandes_eleves), effectif(s.situations_veille), effectif(s.aides_demandees))}
                </Alerte>
            }.into_any(),
            _ => ().into_any(),
        }}
        <details>
            <summary>"Un élève est-il déjà suivi ?"</summary>
            <RechercheEleve id="vei-pastille" libelle="Élève" on_choisir=Callback::new(move |v| eleve.set(Some(v)))/>
            {move || eleve.get().map(|(id, nom)| view! { <Pastille eleve=id nom=nom/> })}
        </details>
    }
}

#[component]
fn Pastille(eleve: Uuid, nom: String) -> impl IntoView {
    let r =
        LocalResource::new(move || async move { session::client().suivi_pastille(eleve).await });
    view! {
        {move || match r.get() {
            Some(Ok(PastilleDto::Oui(f))) => view! { <p role="status">{format!("{nom} : un suivi existe ({f}).")}</p> }.into_any(),
            Some(Ok(PastilleDto::Inconnu)) => view! { <p role="status">{format!("{nom} : aucun suivi visible pour vous.")}</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            None => ().into_any(),
        }}
    }
}
