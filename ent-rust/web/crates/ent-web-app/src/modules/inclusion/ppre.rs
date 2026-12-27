//! PPRE et tutorat (socle 35, IN7) : `/web/inclusion/ppre` (on choisit un élève : ses objectifs et ses tuteurs),
//! `/web/inclusion/mes-tutores` (tuteur adulte). Le serveur juge qui ouvre, écrit et lit.

use ent_web_api::inclusion_dispositifs::{ObjectifPpre, Tutorat};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::choix_agent::ChoixAgent;
use super::dispositifs_modele::{libelle_bilan_objectif, options_bilans_objectif};
use super::reunions_modele::{date_facultative, date_requise};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub fn PagePpreTutorat() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="PPRE et tutorat"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="PPRE et tutorat".to_string()
            sous_titre="Les objectifs de réussite d'un élève et les personnes qui l'accompagnent.".to_string()
        />
        <ChoixEleve id="inc-ppre-eleve".to_string() choisi=eleve/>
        {move || eleve.get().map(|(e, _)| view! { <PpreEleve eleve=e/> <TutoratsEleve eleve=e/> })}
    }
}

#[component]
fn PpreEleve(eleve: Uuid) -> impl IntoView {
    // Les PPRE ouverts se lisent dans la liste des dossiers (gestion) ; sans ce droit, le serveur refuse.
    // Un seul élève demandé : le serveur ne trace pas la lecture des dossiers des autres.
    let dossiers = LocalResource::new(move || async move {
        session::client().inclusion_dossiers_eleve(eleve).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| dossiers.refetch()));
    let echeance = RwSignal::new(String::new());
    let ouvrir = move |(): ()| match date_facultative(&echeance.get_untracked()) {
        Ok(d) => ecriture.lancer(async move {
            session::client().inclusion_ppre_ouvrir(eleve, d).await?;
            Ok("PPRE ouvert.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <h2 class="vs-section-titre">"PPRE"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let ids: Vec<Uuid> = l.iter().filter(|d| d.eleve_id == eleve && d.piste == "ppre").map(|d| d.id).collect();
                if ids.is_empty() {
                    view! {
                        <p class="texte-attenue">"Aucun PPRE pour cet élève."</p>
                        <ChampTexte id="inc-ppre-ech" libelle="Échéance (facultative)" genre="date" valeur=echeance/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ouvrir)>"Ouvrir un PPRE"</Bouton>
                    }.into_any()
                } else {
                    ids.into_iter().map(|d| view! { <Objectifs dossier=d/> }).collect_view().into_any()
                }
            }
        }}
    }
}

#[component]
fn Objectifs(dossier: Uuid) -> impl IntoView {
    let ppre =
        LocalResource::new(move || async move { session::client().inclusion_ppre(dossier).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ppre.refetch()));
    let competence = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let action = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let ajouter = move |(): ()| {
        let jour = match date_requise(&echeance.get_untracked()) {
            Ok(j) => j,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture.erreur.set(Some("Écrivez l'objectif.".to_string()));
            return;
        }
        let non_vide = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        let (c, a) = (
            non_vide(competence.get_untracked()),
            non_vide(action.get_untracked()),
        );
        ecriture.lancer(async move {
            session::client()
                .inclusion_ppre_ajouter(dossier, c.as_deref(), &t, a.as_deref(), jour)
                .await?;
            Ok("Objectif ajouté.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match ppre.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des objectifs…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ppre.refetch())/> }.into_any(),
            Some(Ok(p)) => {
                let clos = p.clos;
                view! {
                    <p class="texte-attenue">
                        {if clos { "PPRE clos".to_string() } else {
                            p.echeance.map_or_else(|| "PPRE en cours".to_string(), |d| format!("PPRE jusqu'au {}", date_longue(d)))
                        }}
                    </p>
                    {p.objectifs.is_empty().then(|| view! { <p class="texte-attenue">"Aucun objectif."</p> })}
                    <ul class="jvs-liste">
                        {p.objectifs.into_iter().filter(|o| !o.retire).map(|o| view! { <Objectif o=o clos=clos ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <details>
            <summary>"Ajouter un objectif"</summary>
            <ChampTexte id=format!("inc-ob-comp-{dossier}") libelle="Compétence (facultative)" valeur=competence/>
            <ChampTexte id=format!("inc-ob-texte-{dossier}") libelle="Objectif" valeur=texte requis=true/>
            <ChampTexte id=format!("inc-ob-action-{dossier}") libelle="Action prévue (facultative)" valeur=action/>
            <ChampTexte id=format!("inc-ob-ech-{dossier}") libelle="Échéance" genre="date" valeur=echeance requis=true/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
        </details>
    }
}

#[component]
fn Objectif(o: ObjectifPpre, clos: bool, ecriture: Ecriture) -> impl IntoView {
    let id = o.id;
    let bilan = RwSignal::new(o.bilan.clone().unwrap_or_else(|| "en_progres".to_string()));
    let noter = move |(): ()| {
        let b = bilan.get_untracked();
        ecriture.lancer(async move {
            session::client().inclusion_ppre_bilan(id, &b).await?;
            Ok("Bilan de l'objectif enregistré.".to_string())
        });
    };
    let retirer = move |(): ()| {
        ecriture.lancer(async move {
            session::client().inclusion_ppre_retirer(id).await?;
            Ok("Objectif retiré.".to_string())
        });
    };
    view! {
        <li class="jvs-ligne">
            <p>
                <strong>{o.texte.clone()}</strong> " "
                {o.bilan.as_deref().map(|b| view! { <Badge libelle=libelle_bilan_objectif(b) ton=TonEtat::Info/> })}
            </p>
            <p class="texte-attenue">
                {format!("{}{} avant le {}",
                    o.competence.as_deref().map(|c| format!("{c}. ")).unwrap_or_default(),
                    o.action.as_deref().map(|a| format!("{a}, ")).unwrap_or_default(),
                    date_longue(o.echeance))}
            </p>
            {(!clos).then(|| view! {
                <Selection id=format!("inc-ob-bil-{id}") libelle="Bilan" valeur=bilan options=options_bilans_objectif()/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(noter)>"Noter le bilan"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(retirer)>"Retirer l'objectif"</Bouton>
            })}
        </li>
    }
}

#[component]
fn TutoratsEleve(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().inclusion_tutorats(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let agent = RwSignal::new(None::<(Uuid, String)>);
    let pair = RwSignal::new(None::<(Uuid, String)>);
    let accord_eleve = RwSignal::new(false);
    let accord_pair = RwSignal::new(false);
    let objectif = RwSignal::new(String::new());
    let designer = move |(): ()| {
        let a = agent.get_untracked().map(|x| x.0);
        let p = pair.get_untracked().map(|x| x.0);
        if a.is_some() == p.is_some() {
            ecriture.erreur.set(Some(
                "Choisissez un adulte ou un élève tuteur, pas les deux.".to_string(),
            ));
            return;
        }
        let o = objectif.get_untracked().trim().to_string();
        if o.is_empty() {
            ecriture
                .erreur
                .set(Some("Écrivez l'objectif du tutorat.".to_string()));
            return;
        }
        let accords = (accord_eleve.get_untracked(), accord_pair.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .inclusion_tutorat_designer(eleve, a, p, accords, &o)
                .await?;
            Ok("Tuteur désigné.".to_string())
        });
    };
    view! {
        <h2 class="vs-section-titre">"Tutorat"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun tutorat."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|t| view! { <UnTutorat t=t ecriture=ecriture/> }).collect_view().into_any(),
        }}
        <details>
            <summary>"Désigner un tuteur"</summary>
            <h3 class="vs-sous-titre">"Un adulte"</h3>
            <ChoixAgent id="inc-tut-agent".to_string() choisi=agent/>
            <h3 class="vs-sous-titre">"Ou un élève"</h3>
            <ChoixEleve id="inc-tut-pair".to_string() choisi=pair/>
            <Case id="inc-tut-acc1" libelle="La famille de l'élève suivi est d'accord" coche=accord_eleve/>
            <Case id="inc-tut-acc2" libelle="La famille de l'élève tuteur est d'accord" coche=accord_pair/>
            <ChampTexte id="inc-tut-obj" libelle="Objectif du tutorat" valeur=objectif/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(designer)>"Désigner"</Bouton>
        </details>
    }
}

#[component]
fn UnTutorat(t: Tutorat, ecriture: Ecriture) -> impl IntoView {
    let id = t.id;
    let clore = move |(): ()| {
        ecriture.lancer(async move {
            session::client().inclusion_tutorat_clore(id).await?;
            Ok("Tutorat terminé.".to_string())
        });
    };
    let en_cours = t.au.is_none();
    view! {
        <details>
            <summary>
                <strong>{t.objectif.clone()}</strong>
                {format!(" : {}, depuis le {}", if t.nature == "pair" { "élève tuteur" } else { "adulte tuteur" }, date_longue(t.du))}
                " "
                {t.au.map(|_| view! { <Badge libelle="Terminé" ton=TonEtat::Neutre/> })}
            </summary>
            <p class="texte-attenue">
                {format!("{} rencontre(s){}", t.rencontres,
                    t.derniere_rencontre.map(|d| format!(", la dernière le {}", date_longue(d))).unwrap_or_default())}
            </p>
            <Rencontres tutorat=id en_cours=en_cours/>
            {en_cours.then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(clore)>"Terminer le tutorat"</Bouton>
            })}
        </details>
    }
}

#[component]
fn Rencontres(tutorat: Uuid, en_cours: bool) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .inclusion_rencontres(tutorat)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let le = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let noter = move |(): ()| match date_requise(&le.get_untracked()) {
        Ok(j) => {
            let n = Some(note.get_untracked().trim().to_string()).filter(|n| !n.is_empty());
            ecriture.lancer(async move {
                session::client()
                    .inclusion_rencontre_noter(tutorat, j, n.as_deref())
                    .await?;
                Ok("Rencontre notée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Voir les rencontres"</Bouton>
        {move || match liste.get() {
            Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune rencontre."</p> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul>{l.into_iter().map(|r| view! {
                    <li>{format!("{}{}", date_longue(r.le), r.note.map(|n| format!(" : {n}")).unwrap_or_default())}</li>
                }).collect_view()}</ul>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
        {en_cours.then(|| view! {
            <ChampTexte id=format!("inc-ren-le-{tutorat}") libelle="Jour de la rencontre" genre="date" valeur=le/>
            <ChampTexte id=format!("inc-ren-note-{tutorat}") libelle="Note (facultative)" valeur=note/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(noter)>"Noter la rencontre"</Bouton>
        })}
    }
}

/// Tuteur adulte : les élèves que je suis.
#[component]
pub fn PageMesTutores() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_mes_tutores().await });
    view! {
        <Title text="Mes tutorés"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Mes tutorés".to_string()
            sous_titre="Les élèves que vous accompagnez, et vos rencontres.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Vous n'êtes le tuteur d'aucun élève."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|t| view! {
                <details>
                    <summary>
                        <strong>{format!("{} {}", t.prenom, t.nom)}</strong> " : " {t.objectif.clone()}
                    </summary>
                    <p class="texte-attenue">
                        {format!("Depuis le {}{}", date_longue(t.du),
                            t.derniere_rencontre.map(|d| format!(", dernière rencontre le {}", date_longue(d))).unwrap_or_default())}
                    </p>
                    <Rencontres tutorat=t.tutorat_id en_cours=true/>
                </details>
            }).collect_view().into_any(),
        }}
    }
}
