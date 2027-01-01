//! `/web/edt/seances` : modifier **une** séance (socle 10, lot T3, EDT-160 à 168 et 173).
//! On choisit un jour et une classe ou un professeur, puis la séance. Le serveur contrôle les droits
//! (`edt.modifier`, `edt.modifier_lieu`, `edt.corriger_passe`, `edt.forcer_conflit`) et les conflits ;
//! « Vérifier » ne change rien.

pub mod modele;

use ent_types::edt_t3::{
    ChangementPasseDto, CorrectionPasseBody, ModifierSeanceBody, SeanceDuJourDto,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::edt_perturbations::modele::{date, refus, MOTIFS};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::*;

type Options = Vec<(String, String)>;

#[component]
pub fn PageSeancesEdt() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Modifier une séance"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Modifier une séance".to_string()
            sous_titre="Annuler, changer de salle ou d'heure, déplacer, ajouter. « Vérifier » montre les conflits sans rien changer.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Choix/> }.into_any(),
        }}
    }
}

/// Listes chargées une fois : classes, professeurs, salles.
#[derive(Clone)]
struct Listes {
    classes: Options,
    profs: Options,
    salles: Options,
}

async fn listes() -> Result<Listes, ent_web_api::ApiError> {
    let c = session::client();
    let choisir = || (String::new(), "Choisir…".to_string());
    let mut classes: Options = c
        .classes(aujourdhui())
        .await?
        .into_iter()
        .map(|x| (x.id.to_string(), x.code))
        .collect();
    classes.sort_by(|a, b| a.1.cmp(&b.1));
    classes.insert(0, choisir());
    let mut profs: Options = c
        .personnel("")
        .await?
        .into_iter()
        .map(|p| (p.user_id.to_string(), p.label))
        .collect();
    profs.sort_by(|a, b| a.1.cmp(&b.1));
    profs.insert(0, choisir());
    let mut salles: Options = c
        .salles()
        .await?
        .into_iter()
        .map(|s| (s.id.to_string(), s.libelle))
        .collect();
    salles.sort_by(|a, b| a.1.cmp(&b.1));
    salles.insert(
        0,
        (String::new(), "Sans changement / à préciser".to_string()),
    );
    Ok(Listes {
        classes,
        profs,
        salles,
    })
}

#[component]
fn Choix() -> impl IntoView {
    let donnees = LocalResource::new(listes);
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des listes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Journee listes=l/> }.into_any(),
        }}
    }
}

#[component]
fn Journee(listes: Listes) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let prof = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let tour = RwSignal::new(0u32);
    let seances = LocalResource::new(move || {
        tour.track();
        let j = date(&jour.get());
        let c = Uuid::parse_str(&classe.get()).ok();
        let p = Uuid::parse_str(&prof.get()).ok();
        async move {
            match j {
                Some(j) if c.is_some() || p.is_some() => {
                    session::client().seances_du_jour(j, c, p).await.map(Some)
                }
                _ => Ok(None),
            }
        }
    });
    let recharger = Callback::new(move |_| tour.update(|t| *t += 1));
    let salles = StoredValue::new(listes.salles);
    view! {
        <section class="classe-section" aria-label="Choix de la journée">
            <ChampTexte id="sea-jour" libelle="Jour" genre="date" valeur=jour/>
            <Selection id="sea-classe" libelle="Classe" valeur=classe options=listes.classes/>
            <Selection id="sea-prof" libelle="Ou professeur" valeur=prof options=listes.profs/>
        </section>
        {move || match seances.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des séances…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Faites un choix" message="Choisissez un jour, puis une classe ou un professeur."/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucune séance" message="Rien n'est prévu ce jour-là pour ce choix. Les séances apparaissent une fois l'emploi du temps publié."/> }.into_any(),
            Some(Ok(Some(l))) => {
                let toutes = StoredValue::new(l.clone());
                view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| view! {
                            <UneSeance seance=s toutes=toutes salles=salles recharger=recharger/>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

fn motifs() -> Options {
    MOTIFS
        .iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

fn options(l: &[(&str, &str)]) -> Options {
    let mut v: Options = vec![(String::new(), "Choisir…".to_string())];
    v.extend(l.iter().map(|(c, n)| (c.to_string(), n.to_string())));
    v
}

#[component]
fn UneSeance(
    seance: SeanceDuJourDto,
    toutes: StoredValue<Vec<SeanceDuJourDto>>,
    salles: StoredValue<Options>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let lever = Ecriture::nouveau(recharger);
    let s = StoredValue::new(seance.clone());
    let annulable = seance.modifications.clone();
    let passee = seance.passee;
    let etat = seance.etat.clone();
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{ligne(&seance)}</span>
                <Badge libelle=libelle_etat(&etat) ton=if etat == "prevue" { TonEtat::Info } else { TonEtat::Avertissement }/>
                {(!passee).then(|| annulable.into_iter().map(|m| view! {
                    <Bouton variante=Variante::Discret en_cours=lever.en_cours on_click=Callback::new(move |_| {
                        let id = m.id;
                        lever.lancer(async move {
                            session::client().lever_modification(id).await?;
                            Ok("Séance rétablie ; les personnes prévenues sont informées.".to_string())
                        });
                    })>{format!("Revenir sur « {} »", libelle_modification(&m.type_code))}</Bouton>
                }).collect_view())}
                <RetourEcriture ecriture=lever/>
                {move || ouvert.get().then(|| {
                    let s = s.get_value();
                    if s.passee {
                        view! { <Correction seance=s salles=salles recharger=recharger/> }.into_any()
                    } else {
                        view! { <Modification seance=s toutes=toutes salles=salles recharger=recharger/> }.into_any()
                    }
                })}
            </div>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                {move || match (ouvert.get(), passee) {
                    (true, _) => "Fermer",
                    (false, true) => "Corriger",
                    (false, false) => "Modifier",
                }}
            </Bouton>
        </li>
    }
}

/// Cours ouverts d'une classe (pour remplacer un cours ou en ajouter un).
async fn cours_de(classe: Option<Uuid>) -> Result<Options, ent_web_api::ApiError> {
    let c = session::client();
    let annees = c.annees_statut().await?;
    let annee = crate::modules::edt_atelier::modele::annee_par_defaut(&annees);
    let mut v: Options = c
        .cours_structure(Uuid::parse_str(&annee).ok(), false, false)
        .await?
        .into_iter()
        .filter(|x| classe.is_none() || x.classe_id == classe)
        .map(|x| {
            (
                x.id.to_string(),
                format!("{} ({})", x.libelle, x.cible_code),
            )
        })
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v.insert(0, (String::new(), "Choisir…".to_string()));
    Ok(v)
}

#[component]
fn Modification(
    seance: SeanceDuJourDto,
    toutes: StoredValue<Vec<SeanceDuJourDto>>,
    salles: StoredValue<Options>,
    recharger: Callback<()>,
) -> impl IntoView {
    let id = seance.id;
    let prefixe = StoredValue::new(format!("sea-{id}"));
    let action = RwSignal::new(String::new());
    let [jour, debut, fin, salle, cours, avec] = [(); 6].map(|()| RwSignal::new(String::new()));
    jour.set(seance.jour.to_string());
    debut.set(seance.heure_debut.format("%H:%M").to_string());
    fin.set(seance.heure_fin.format("%H:%M").to_string());
    let motif = RwSignal::new("autre".to_string());
    let interne = RwSignal::new(String::new());
    let forcer = RwSignal::new(String::new());
    let verdict = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(recharger);
    // « Vérifier » n'écrit rien : il ne doit pas relire la liste, qui effacerait la saisie et le verdict.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    // Toute saisie change la demande : le verdict précédent ne vaut plus.
    Effect::new(move |_| {
        for s in [action, jour, debut, fin, salle, cours, avec, motif, forcer] {
            s.track();
        }
        verdict.set(None);
    });
    let classe = seance.classe_id;
    let liste_cours = LocalResource::new(move || async move { cours_de(classe).await });
    let autres: Options = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(toutes.with_value(|l| {
            l.iter()
                .filter(|x| x.id != id && !x.passee && x.etat != "annulee")
                .map(|x| (x.id.to_string(), ligne(x)))
                .collect::<Vec<_>>()
        }))
        .collect();
    let autres = StoredValue::new(autres);
    let lancer = move |apercu: bool| {
        let saisie = Saisie {
            action: action.get_untracked(),
            jour: jour.get_untracked(),
            debut: debut.get_untracked(),
            fin: fin.get_untracked(),
            salle: salle.get_untracked(),
            cours: cours.get_untracked(),
            avec: avec.get_untracked(),
        };
        let demande = changement(&saisie).map(|c| ModifierSeanceBody {
            seance_id: (saisie.action != "ajout").then_some(id),
            changement: c,
            motif_public_code: motif.get_untracked(),
            motif_interne: Some(interne.get_untracked()).filter(|m| !m.trim().is_empty()),
            forcer: Some(forcer.get_untracked()).filter(|m| !m.trim().is_empty()),
            apercu,
        });
        let envoi = if apercu { lecture } else { ecr };
        envoi.lancer(async move {
            let b = match demande {
                Ok(b) => b,
                Err(m) => return Ok(m),
            };
            let r = session::client().modifier_seance(&b).await?;
            if !r.applique {
                let t = format!("Impossible : {}.", refus(&r.conflits));
                verdict.set(Some(t.clone()));
                return Ok(t);
            }
            Ok(if apercu {
                let t = "Aucun conflit : vous pouvez appliquer.".to_string();
                verdict.set(Some(t.clone()));
                t
            } else {
                "Changement appliqué ; les personnes concernées sont prévenues.".to_string()
            })
        });
    };
    view! {
        <div class="classe-section">
            <Selection id=format!("{}-action", prefixe.get_value()) libelle="Changement" valeur=action options=options(&ACTIONS)/>
            {move || {
                let a = action.get();
                let p = prefixe.get_value();
                view! {
                    {matches!(a.as_str(), "deplacer" | "ajout").then(|| view! {
                        <ChampTexte id=format!("{p}-jour") libelle="Jour" genre="date" valeur=jour/>
                    })}
                    {matches!(a.as_str(), "horaire" | "deplacer" | "ajout").then(|| view! {
                        <ChampTexte id=format!("{p}-debut") libelle="Début" genre="time" valeur=debut/>
                        <ChampTexte id=format!("{p}-fin") libelle="Fin" genre="time" valeur=fin/>
                    })}
                    {matches!(a.as_str(), "salle" | "deplacer" | "ajout").then(|| view! {
                        <Selection id=format!("{p}-salle") libelle="Salle" valeur=salle options=salles.get_value()/>
                    })}
                    {(a == "fusion").then(|| view! {
                        <Selection id=format!("{p}-avec") libelle="Cours à réunir avec celui-ci" valeur=avec options=autres.get_value()/>
                    })}
                    {matches!(a.as_str(), "autre_cours" | "ajout").then(|| view! {
                        {move || match liste_cours.get() {
                            None => view! { <Squelette lignes=1 libelle="Chargement des cours…"/> }.into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste_cours.refetch())/> }.into_any(),
                            Some(Ok(o)) => view! { <Selection id=format!("{}-cours", prefixe.get_value()) libelle="Cours" valeur=cours options=o/> }.into_any(),
                        }}
                    })}
                }
            }}
            <Selection id=format!("{}-motif", prefixe.get_value()) libelle="Motif (vu par les familles)" valeur=motif options=motifs()/>
            <ChampTexte id=format!("{}-interne", prefixe.get_value()) libelle="Note interne (direction et secrétariat seulement)" valeur=interne/>
            <ChampTexte id=format!("{}-forcer", prefixe.get_value()) libelle="Passer outre un conflit : dire pourquoi (direction seulement)" valeur=forcer/>
            <Bouton variante=Variante::Secondaire en_cours=lecture.en_cours on_click=Callback::new(move |_| lancer(true))>"Vérifier"</Bouton>
            {move || verdict.get().map(|v| view! { <p role="status">{v}</p> })}
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| lancer(false))>"Appliquer et prévenir"</Bouton>
            <RetourEcriture ecriture=lecture/>
            <RetourEcriture ecriture=ecr/>
        </div>
    }
}

#[component]
fn Correction(
    seance: SeanceDuJourDto,
    salles: StoredValue<Options>,
    recharger: Callback<()>,
) -> impl IntoView {
    let id = seance.id;
    let prefixe = StoredValue::new(format!("cor-{id}"));
    let action = RwSignal::new(String::new());
    let [debut, fin, salle, interne] = [(); 4].map(|()| RwSignal::new(String::new()));
    debut.set(seance.heure_debut.format("%H:%M").to_string());
    fin.set(seance.heure_fin.format("%H:%M").to_string());
    let motif = RwSignal::new("autre".to_string());
    let ecr = Ecriture::nouveau(recharger);
    let appliquer = move |_| {
        let changement = match action.get_untracked().as_str() {
            "tenue" => Ok(ChangementPasseDto::Tenue),
            "non_tenue" => Ok(ChangementPasseDto::NonTenue),
            "salle" => Uuid::parse_str(&salle.get_untracked())
                .map(|lieu_id| ChangementPasseDto::Lieu { lieu_id })
                .map_err(|_| "Choisissez la salle.".to_string()),
            "horaire" => heure(&debut.get_untracked())
                .zip(heure(&fin.get_untracked()))
                .filter(|(d, f)| f > d)
                .map(|(heure_debut, heure_fin)| ChangementPasseDto::Horaire {
                    heure_debut,
                    heure_fin,
                })
                .ok_or_else(|| "Saisissez un début et une fin valables.".to_string()),
            _ => Err("Choisissez la correction.".to_string()),
        };
        let note = interne.get_untracked();
        let motif_public_code = motif.get_untracked();
        ecr.lancer(async move {
            let changement = match changement {
                Ok(c) => c,
                Err(m) => return Ok(m),
            };
            if note.trim().is_empty() {
                return Ok("Une correction du passé se justifie : remplissez la note.".to_string());
            }
            let r = session::client()
                .corriger_seance_passee(&CorrectionPasseBody {
                    seance_id: id,
                    changement,
                    motif_public_code,
                    motif_interne: note,
                })
                .await?;
            Ok(effets(&r.effets_aval))
        });
    };
    view! {
        <div class="classe-section">
            <Selection id=format!("{}-action", prefixe.get_value()) libelle="Correction" valeur=action options=options(&CORRECTIONS)/>
            {move || {
                let p = prefixe.get_value();
                match action.get().as_str() {
                    "salle" => view! { <Selection id=format!("{p}-salle") libelle="Salle réelle" valeur=salle options=salles.get_value()/> }.into_any(),
                    "horaire" => view! {
                        <ChampTexte id=format!("{p}-debut") libelle="Début réel" genre="time" valeur=debut/>
                        <ChampTexte id=format!("{p}-fin") libelle="Fin réelle" genre="time" valeur=fin/>
                    }.into_any(),
                    _ => ().into_any(),
                }
            }}
            <Selection id=format!("{}-motif", prefixe.get_value()) libelle="Motif" valeur=motif options=motifs()/>
            <ChampTexte id=format!("{}-interne", prefixe.get_value()) libelle="Pourquoi cette correction (obligatoire)" valeur=interne/>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(appliquer)>"Corriger"</Bouton>
            <RetourEcriture ecriture=ecr/>
        </div>
    }
}
