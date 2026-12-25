//! Gestion des variables de paie du mois (`/web/paie/variables`) : ouvrir la période, collecter, poser et valider les
//! variables, décider une prime (direction), répondre aux contestations, motiver les anomalies, arrêter ou rouvrir.
//! Chaque geste d'écriture est proposé selon les droits du moteur ; le serveur revérifie tout.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::paie_rh::{
    AnomaliePeriodeDto, ContestationDto, EmployeurDto, PeriodeDto, SalarieDto, VariableDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::calcul::CalculDuMois;
use super::modele::{
    bloquantes_a_motiver, euros, libelle_anomalie, libelle_etat_periode, libelle_etat_variable,
    libelle_mois_annee, libelle_rubrique, libelle_salarie, libelle_source, montant_en_centimes,
    motif_valide, peut_annuler, peut_decider_prime, peut_proposer_arret, phrase_collecte,
    phrase_quantite, ton_anomalie, ton_periode, ton_variable,
};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageVariablesPaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Variables de paie"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Variables de paie du mois".to_string()
            sous_titre="Collecter les éléments du mois, les contrôler, répondre aux contestations, puis arrêter.".to_string()
        />
        {move || if droits.get().personnel && (moteur.get().peut_gerer_variables_paie() || moteur.get().peut_arreter_paie()) {
            view! { <Gestion/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui prépare ou arrête les variables de paie."/> }.into_any()
        }}
    }
}

/// Le geste en attente de confirmation (certains demandent un texte).
#[derive(Clone, PartialEq)]
enum Geste {
    Annuler(Uuid),
    Repondre(Uuid),
    Motiver(String, Uuid),
    Arreter,
    Rouvrir,
}

impl Geste {
    fn titre(&self) -> &'static str {
        match self {
            Geste::Annuler(_) => "Annuler cette variable ?",
            Geste::Repondre(_) => "Répondre à la contestation",
            Geste::Motiver(..) => "Motiver cette anomalie",
            Geste::Arreter => "Arrêter les variables du mois ?",
            Geste::Rouvrir => "Rouvrir la période ?",
        }
    }
    fn texte(&self) -> &'static str {
        match self {
            Geste::Annuler(_) => "La variable est annulée, jamais supprimée : elle reste dans l'historique. Indiquez le motif (3 à 300 caractères).",
            Geste::Repondre(_) => "Expliquez votre décision au salarié (3 à 300 caractères).",
            Geste::Motiver(..) => "Dites pourquoi cette anomalie ne bloque pas l'arrêté (3 à 300 caractères).",
            Geste::Arreter => "Les variables brouillon sont validées puis figées : plus aucune ne peut être posée, annulée ni contestée sans rouvrir la période.",
            Geste::Rouvrir => "Possible seulement si aucun calcul de paie n'existe pour ce mois. Indiquez le motif (3 à 300 caractères).",
        }
    }
    fn demande_texte(&self) -> bool {
        !matches!(self, Geste::Arreter)
    }
}

fn nom_salarie(noms: &HashMap<Uuid, String>, id: Uuid) -> String {
    noms.get(&id)
        .cloned()
        .unwrap_or_else(|| "Salarié inconnu".to_string())
}

#[component]
fn Gestion() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let periodes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_periodes().await }
    });
    let employeurs = LocalResource::new(|| async { session::client().rh_employeurs().await });
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    let choisie = RwSignal::new(None::<Uuid>);
    let employeur = RwSignal::new(String::new());
    let mois = RwSignal::new(String::new());
    let moteur = use_droits_moteur();

    let ouvrir = Callback::new(move |_| {
        let (e, m) = (employeur.get_untracked(), mois.get_untracked());
        ecriture.lancer(async move {
            let e: Uuid = e
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un employeur.".into()))?;
            let m = NaiveDate::parse_from_str(&format!("{}-01", m.trim()), "%Y-%m-%d")
                .map_err(|_| ApiError::Invalide("Choisissez un mois.".into()))?;
            let p = session::client().paie_ouvrir_periode(e, m).await?;
            Ok(format!(
                "Période de {} ouverte.",
                libelle_mois_annee(p.mois)
            ))
        });
    });

    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_gerer_variables_paie().then(|| view! {
            <section class="rh-section" aria-label="Ouvrir une période">
                {move || match employeurs.get() {
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| employeurs.refetch())/> }.into_any(),
                    Some(Ok(l)) if !l.is_empty() => {
                        let options: Vec<(String, String)> = l.iter().map(|e: &EmployeurDto| (e.id.to_string(), e.raison_sociale.clone())).collect();
                        if employeur.get_untracked().is_empty() {
                            if let Some((id, _)) = options.first() { employeur.set(id.clone()); }
                        }
                        view! {
                            <Selection id="pv-employeur" libelle="Employeur" valeur=employeur options=options requis=true/>
                            <ChampTexte id="pv-mois" libelle="Mois à ouvrir" valeur=mois genre="month" requis=true/>
                            <div class="rh-actions">
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ouvrir>"Ouvrir la période"</Bouton>
                            </div>
                        }.into_any()
                    }
                    Some(Ok(_)) => view! { <p class="texte-attenue">"Aucun employeur n'est déclaré : la période ne peut pas être ouverte."</p> }.into_any(),
                    None => view! { <Squelette lignes=1 libelle="Chargement des employeurs…"/> }.into_any(),
                }}
            </section>
        })}
        {move || match salaries.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
        <section class="rh-section" aria-labelledby="pv-periodes">
            <h2 id="pv-periodes" class="vs-section-titre">"Périodes"</h2>
            {move || match periodes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des périodes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune période" message="Ouvrez la période du mois pour collecter les variables."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            view! {
                                <li class="rh-carte">
                                    <strong>{libelle_mois_annee(p.mois)}</strong>
                                    <Badge libelle=libelle_etat_periode(&p.etat).to_string() ton=ton_periode(&p.etat)/>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir le détail"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || {
            let p: Option<PeriodeDto> = match (choisie.get(), periodes.get()) {
                (Some(id), Some(Ok(l))) => l.into_iter().find(|p| p.id == id),
                _ => None,
            };
            let noms: HashMap<Uuid, String> = match salaries.get() {
                Some(Ok(l)) => l.iter().map(|s: &SalarieDto| (s.id, libelle_salarie(s))).collect(),
                _ => HashMap::new(),
            };
            p.map(|p| view! { <Detail periode=p noms=noms ecriture=ecriture/> })
        }}
    }
}

#[component]
fn Detail(periode: PeriodeDto, noms: HashMap<Uuid, String>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = periode.id;
    let ouverte = periode.etat == "ouverte";
    let etat = StoredValue::new(periode.etat.clone());
    let noms = StoredValue::new(noms);
    let version = RwSignal::new(0u32);
    // Le rechargement de la page parente (après une écriture) recrée ce composant : les ressources se relisent alors.
    let variables = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_variables(id).await }
    });
    let contestations = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_contestations(id).await }
    });
    let controles = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_controles(id).await }
    });
    let geste = RwSignal::new(None::<Geste>);
    let texte = RwSignal::new(String::new());

    let confirmer = Callback::new(move |_| {
        let Some(g) = geste.get_untracked() else {
            return;
        };
        let t = texte.get_untracked();
        if g.demande_texte() && !motif_valide(&t) {
            ecriture
                .erreur
                .set(Some("Indiquez un texte de 3 à 300 caractères.".into()));
            return;
        }
        geste.set(None);
        texte.set(String::new());
        ecriture.lancer(async move {
            let c = session::client();
            match g {
                Geste::Annuler(v) => {
                    c.paie_annuler_variable(v, t.trim()).await?;
                    Ok("Variable annulée.".to_string())
                }
                Geste::Repondre(k) => {
                    c.paie_repondre_contestation(k, t.trim()).await?;
                    Ok("Réponse envoyée au salarié.".to_string())
                }
                Geste::Motiver(code, s) => {
                    c.paie_motiver_anomalie(id, &code, s, t.trim()).await?;
                    Ok("Anomalie motivée.".to_string())
                }
                Geste::Arreter => {
                    let p = c.paie_arreter_periode(id).await?;
                    Ok(format!(
                        "Variables de {} arrêtées.",
                        libelle_mois_annee(p.mois)
                    ))
                }
                Geste::Rouvrir => {
                    let p = c.paie_rouvrir_periode(id, t.trim()).await?;
                    Ok(format!(
                        "Période de {} rouverte.",
                        libelle_mois_annee(p.mois)
                    ))
                }
            }
        });
    });
    let collecter = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().paie_collecter(id).await?;
            version.update(|v| *v += 1);
            Ok(phrase_collecte(r.creees, r.annulees))
        });
    });
    let valider = Callback::new(move |_| {
        ecriture.lancer(async move {
            let n = session::client().paie_valider_variables(id).await?;
            version.update(|v| *v += 1);
            Ok(format!("{n} variable(s) validée(s)."))
        });
    });

    view! {
        <section class="rh-section" aria-labelledby="pv-detail">
            <h2 id="pv-detail" class="vs-section-titre">{format!("Variables de {}", libelle_mois_annee(periode.mois))}</h2>
            <p>
                <Badge libelle=libelle_etat_periode(&periode.etat).to_string() ton=ton_periode(&periode.etat)/>
            </p>
            {move || (ouverte && moteur.get().peut_gerer_variables_paie()).then(|| view! {
                <div class="rh-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=collecter>"Collecter les variables"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Valider les brouillons"</Bouton>
                </div>
            })}
        </section>
        {move || geste.get().map(|g| {
            let titre = g.titre();
            let texte_aide = g.texte();
            let avec_texte = g.demande_texte();
            view! {
                <section class="rh-section rh-confirmation" aria-label=titre>
                    <strong>{titre}</strong>
                    <p>{texte_aide}</p>
                    {avec_texte.then(|| view! { <ChampTexte id="pv-texte" libelle="Texte" valeur=texte requis=true/> })}
                    <div class="rh-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=confirmer>"Confirmer"</Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Renoncer"</Bouton>
                    </div>
                </section>
            }
        })}
        <section class="rh-section" aria-labelledby="pv-variables">
            <h3 id="pv-variables" class="vs-section-titre">"Variables"</h3>
            {move || match variables.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des variables…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| variables.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune variable" message="Collectez les variables du mois ou posez-en une à la main."/> }.into_any(),
                Some(Ok(l)) => vue_variables(l, etat.get_value(), noms, geste, moteur.get().peut_gerer_variables_paie()).into_any(),
            }}
        </section>
        {move || (ouverte && moteur.get().peut_gerer_variables_paie()).then(|| view! { <PoserVariable periode=id noms=noms.get_value() ecriture=ecriture version=version/> })}
        {move || (ouverte && peut_decider_prime(moteur.get().peut_gerer_variables_paie(), moteur.get().peut_decider_variables_paie())).then(|| view! { <Decision periode=id noms=noms.get_value() ecriture=ecriture version=version/> })}
        <section class="rh-section" aria-labelledby="pv-contestations">
            <h3 id="pv-contestations" class="vs-section-titre">"Contestations"</h3>
            {move || match contestations.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des contestations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contestations.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune contestation" message="Aucun salarié n'a contesté de variable ce mois-ci."/> }.into_any(),
                Some(Ok(l)) => vue_contestations(l, noms, geste, moteur.get().peut_gerer_variables_paie()).into_any(),
            }}
        </section>
        <section class="rh-section" aria-labelledby="pv-controles">
            <h3 id="pv-controles" class="vs-section-titre">"Contrôles avant l'arrêté"</h3>
            {move || match controles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des contrôles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controles.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <Controles liste=l noms=noms etat=etat.get_value() geste=geste peut_arreter=moteur.get().peut_arreter_paie()/> }.into_any(),
            }}
        </section>
        {move || (!ouverte && moteur.get().peut_calculer_paie()).then(|| view! { <CalculDuMois periode=id ecriture=ecriture/> })}
        {move || (!ouverte && moteur.get().peut_arreter_paie()).then(|| view! {
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::Rouvrir)))>"Rouvrir la période"</Bouton>
            </div>
        })}
    }
}

fn vue_variables(
    liste: Vec<VariableDto>,
    etat_periode: String,
    noms: StoredValue<HashMap<Uuid, String>>,
    geste: RwSignal<Option<Geste>>,
    peut_gerer: bool,
) -> impl IntoView {
    view! {
        <ul class="rh-liste">
            {liste.into_iter().map(|v| {
                let nom = nom_salarie(&noms.get_value(), v.salarie_id);
                let quantite = phrase_quantite(&v.unite, v.quantite);
                let annulable = peut_gerer && peut_annuler(&etat_periode, &v);
                let vid = v.id;
                let titre = if v.regularisation {
                    format!("{nom} · {} (régularisation)", v.rubrique_libelle)
                } else {
                    format!("{nom} · {}", v.rubrique_libelle)
                };
                view! {
                    <li class="rh-carte">
                        <strong>{titre}</strong>
                        <span>{quantite}</span>
                        <span class="texte-attenue">{libelle_source(&v.source_type)}</span>
                        <Badge libelle=libelle_etat_variable(&v.etat).to_string() ton=ton_variable(&v.etat)/>
                        {annulable.then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(Some(Geste::Annuler(vid))))>"Annuler cette variable"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

fn vue_contestations(
    liste: Vec<ContestationDto>,
    noms: StoredValue<HashMap<Uuid, String>>,
    geste: RwSignal<Option<Geste>>,
    peut_gerer: bool,
) -> impl IntoView {
    view! {
        <ul class="rh-liste">
            {liste.into_iter().map(|c| {
                let nom = nom_salarie(&noms.get_value(), c.salarie_id);
                let ouverte = c.etat == "ouverte";
                let cid = c.id;
                view! {
                    <li class="rh-carte">
                        <strong>{nom}</strong>
                        <span>{format!("« {} »", c.motif)}</span>
                        {c.reponse.clone().map(|r| view! { <span class="texte-attenue">{format!("Réponse : {r}")}</span> })}
                        <Badge libelle=(if ouverte { "À traiter" } else { "Répondue" }).to_string() ton=if ouverte { TonEtat::Avertissement } else { TonEtat::Ok }/>
                        {(ouverte && peut_gerer).then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(Some(Geste::Repondre(cid))))>"Répondre"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Controles(
    liste: Vec<AnomaliePeriodeDto>,
    noms: StoredValue<HashMap<Uuid, String>>,
    etat: String,
    geste: RwSignal<Option<Geste>>,
    peut_arreter: bool,
) -> impl IntoView {
    let a_motiver = bloquantes_a_motiver(&liste);
    let proposer = peut_arreter && peut_proposer_arret(&etat, &liste);
    let ouverte = etat == "ouverte";
    view! {
        {if liste.is_empty() {
            view! { <p role="status" class="rh-etat rh-etat-ok">"Aucune anomalie : la période peut être arrêtée."</p> }.into_any()
        } else {
            view! {
                <ul class="rh-liste">
                    {liste.into_iter().map(|a| {
                        let nom = nom_salarie(&noms.get_value(), a.salarie_id);
                        let ton = ton_anomalie(&a);
                        let gravite = if a.gravite == "bloquante" { "Bloquante" } else { "Avertissement" };
                        let motivable = peut_arreter && ouverte && a.gravite == "bloquante" && !a.motivee;
                        let (code, sid) = (a.code.clone(), a.salarie_id);
                        view! {
                            <li class="rh-carte">
                                <strong>{format!("{nom} · {}", libelle_anomalie(&a.code))}</strong>
                                <span>{a.message.clone()}</span>
                                <Badge libelle=if a.motivee { "Motivée".to_string() } else { gravite.to_string() } ton=ton/>
                                {motivable.then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(Some(Geste::Motiver(code.clone(), sid))))>"Motiver"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(peut_arreter && ouverte && a_motiver > 0).then(|| view! {
            <p role="status" class="rh-etat rh-etat-attention">{format!("{a_motiver} anomalie(s) bloquante(s) à motiver avant d'arrêter.")}</p>
        })}
        {proposer.then(|| view! {
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| geste.set(Some(Geste::Arreter)))>"Arrêter les variables du mois"</Bouton>
            </div>
        })}
    }
}

fn options_salaries(noms: &HashMap<Uuid, String>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = noms
        .iter()
        .map(|(k, n)| (k.to_string(), n.clone()))
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v.insert(0, (String::new(), "Choisir…".to_string()));
    v
}

/// Retenue, acompte, avance ou indemnité de transport posés à la main : montant et motif obligatoires.
#[component]
fn PoserVariable(
    periode: Uuid,
    noms: HashMap<Uuid, String>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let salarie = RwSignal::new(String::new());
    let rubrique = RwSignal::new("retenue".to_string());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let options = options_salaries(&noms);
    let rubriques: Vec<(String, String)> = ["retenue", "acompte", "avance", "indemnite_transport"]
        .iter()
        .map(|c| (c.to_string(), libelle_rubrique(c).to_string()))
        .collect();
    let poser = Callback::new(move |_| {
        let (s, r, m, mo) = (
            salarie.get_untracked(),
            rubrique.get_untracked(),
            montant.get_untracked(),
            motif.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            let m = montant_en_centimes(&m)
                .ok_or_else(|| ApiError::Invalide("Montant invalide (exemple : 125,50).".into()))?;
            if !motif_valide(&mo) {
                return Err(ApiError::Invalide(
                    "Indiquez un motif de 3 à 300 caractères.".into(),
                ));
            }
            let v = session::client()
                .paie_poser_variable(periode, s, &r, Some(m), None, Some(mo.trim()))
                .await?;
            version.update(|x| *x += 1);
            Ok(format!(
                "{} posée : {}.",
                libelle_rubrique(&v.rubrique_code),
                euros(v.quantite)
            ))
        });
    });
    view! {
        <section class="rh-section" aria-labelledby="pv-poser">
            <h3 id="pv-poser" class="vs-section-titre">"Poser une variable à la main"</h3>
            <p class="texte-attenue">"Retenue, acompte, avance ou indemnité de transport : le motif est obligatoire. Une prime passe par une décision de la direction."</p>
            <Selection id="pv-p-salarie" libelle="Salarié" valeur=salarie options=options requis=true/>
            <Selection id="pv-p-rubrique" libelle="Rubrique" valeur=rubrique options=rubriques requis=true/>
            <ChampTexte id="pv-p-montant" libelle="Montant en euros" valeur=montant requis=true inputmode="decimal"/>
            <ChampTexte id="pv-p-motif" libelle="Motif" valeur=motif requis=true/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=poser>"Poser la variable"</Bouton>
            </div>
        </section>
    }
}

/// Prime ou indemnité décidée par la direction (jamais pour soi) : la décision est enregistrée puis la variable posée.
#[component]
fn Decision(
    periode: Uuid,
    noms: HashMap<Uuid, String>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let salarie = RwSignal::new(String::new());
    let nature = RwSignal::new("prime".to_string());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let options = options_salaries(&noms);
    let natures = vec![
        ("prime".to_string(), "Prime".to_string()),
        ("indemnite".to_string(), "Indemnité".to_string()),
    ];
    let decider = Callback::new(move |_| {
        let (s, n, m, mo) = (
            salarie.get_untracked(),
            nature.get_untracked(),
            montant.get_untracked(),
            motif.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            let m = montant_en_centimes(&m)
                .ok_or_else(|| ApiError::Invalide("Montant invalide (exemple : 250).".into()))?;
            if !motif_valide(&mo) {
                return Err(ApiError::Invalide(
                    "Indiquez un motif de 3 à 300 caractères.".into(),
                ));
            }
            let c = session::client();
            let d = c.paie_prendre_decision(s, &n, m, mo.trim()).await?;
            c.paie_poser_variable(periode, s, &n, None, Some(d.id), None)
                .await?;
            version.update(|x| *x += 1);
            Ok(format!(
                "Décision enregistrée : {} de {}.",
                libelle_rubrique(&n).to_lowercase(),
                euros(d.montant_centimes)
            ))
        });
    });
    view! {
        <section class="rh-section" aria-labelledby="pv-decider">
            <h3 id="pv-decider" class="vs-section-titre">"Décider une prime ou une indemnité"</h3>
            <p class="texte-attenue">"La décision est enregistrée avec son motif, puis la variable est posée dans ce mois. Vous ne pouvez pas décider pour vous-même."</p>
            <Selection id="pv-d-salarie" libelle="Salarié" valeur=salarie options=options requis=true/>
            <Selection id="pv-d-nature" libelle="Nature" valeur=nature options=natures requis=true/>
            <ChampTexte id="pv-d-montant" libelle="Montant en euros" valeur=montant requis=true inputmode="decimal"/>
            <ChampTexte id="pv-d-motif" libelle="Motif de la décision" valeur=motif requis=true/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=decider>"Décider"</Bouton>
            </div>
        </section>
    }
}
