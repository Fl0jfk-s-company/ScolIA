//! Planning de service des personnels (socle 6, PRS-133 à 136) : `/web/personnels/planning`. Chacun voit sa
//! semaine et propose ou accepte un échange ; qui lit le planning voit les postes à combler du jour ; qui le
//! gère tient les postes, les affectations, les exceptions et les compteurs. Aucune règle ici : le serveur décide.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_planning::{EchangeDto, PosteDto, RegleSuivieDto, ServiceJourDto};
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

/// Lundi de la semaine de `d`.
pub fn lundi(d: NaiveDate) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

pub fn horaire(debut: NaiveTime, fin: NaiveTime) -> String {
    format!("{} – {}", debut.format("%H:%M"), fin.format("%H:%M"))
}

/// Ce que je peux faire d'un échange : (chemin de l'action, libellé du bouton).
pub fn actions(e: &EchangeDto, gestion: bool) -> Vec<(&'static str, &'static str)> {
    let mut a = Vec::new();
    let place = e.ma_place.as_deref();
    if e.etat == "demande" && place == Some("receveur") {
        a.push(("acceptation", "Accepter"));
        a.push(("refus", "Refuser"));
    }
    let en_cours = e.etat == "demande" || e.etat == "accepte";
    if en_cours && (place == Some("demandeur") || gestion) {
        a.push(("annulation", "Annuler la demande"));
    }
    if e.etat == "accepte" && gestion {
        a.push(("validation", "Valider"));
        a.push(("rejet", "Rejeter"));
    }
    a
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "demande" => "Attend la réponse du collègue",
        "accepte" => "Accepté, à valider",
        "valide" => "Validé",
        "refuse" => "Refusé",
        _ => "Annulé",
    }
}

fn jours_saisis(s: &str) -> Vec<i16> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter_map(|x| x.parse().ok())
        .filter(|j| (1..=7).contains(j))
        .collect()
}

fn date_saisie(s: RwSignal<String>) -> Option<NaiveDate> {
    s.get_untracked().trim().parse().ok()
}

#[component]
pub fn PagePlanningService() -> impl IntoView {
    let moteur = use_droits_moteur();
    let semaine = RwSignal::new(lundi(aujourdhui()));
    let mien = LocalResource::new(move || {
        let du = semaine.get();
        async move {
            session::client()
                .planning_moi(du, du + Duration::days(6))
                .await
        }
    });
    let echanges = LocalResource::new(|| async { session::client().planning_echanges().await });
    let collegues =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        mien.refetch();
        echanges.refetch();
        version.update(|v| *v += 1);
    }));
    let cede = RwSignal::new(None::<ServiceJourDto>);
    // Chaque écriture du planning fait avancer ce compteur : la vue du jour et les compteurs se relisent.
    let version = RwSignal::new(0u32);
    let gere = move || moteur.get().peut_gerer_planning();
    view! {
        <Title text="Planning de service"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Planning de service".to_string()
            sous_titre="Vos services de la semaine et les échanges avec vos collègues.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section" aria-labelledby="pl-moi">
            <h2 id="pl-moi">{move || format!("Semaine du {}", date_longue(semaine.get()).to_lowercase())}</h2>
            <div class="anp-actions">
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    on_click=Callback::new(move |_| semaine.update(|d| *d -= Duration::days(7)))>"Semaine précédente"</Bouton>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    on_click=Callback::new(move |_| semaine.update(|d| *d += Duration::days(7)))>"Semaine suivante"</Bouton>
            </div>
            {move || match mien.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de vos services…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mien.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun service" message="Aucun service de planning cette semaine."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| {
                            let a_venir = s.jour >= aujourdhui();
                            let copie = s.clone();
                            let nom = format!("Proposer un échange : {} le {}", s.poste_libelle, date_longue(s.jour));
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} : {}", date_longue(s.jour), s.poste_libelle)}</span>
                                        <span class="ui-liste__detail">{horaire(s.heure_debut, s.heure_fin)}</span>
                                        {s.absent.then(|| view! { <span class="ui-liste__detail">"Vous êtes déclaré absent sur ce service."</span> })}
                                    </div>
                                    {a_venir.then(|| view! {
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=nom
                                            on_click=Callback::new(move |_| cede.set(Some(copie.clone())))>"Échanger"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || cede.get().map(|s| view! {
                <Proposer service=s collegues=collegues.get().and_then(Result::ok).unwrap_or_default() cede=cede ecriture=ecriture/>
            })}
        </section>
        <section class="classe-section" aria-labelledby="pl-echanges">
            <h2 id="pl-echanges">"Échanges de service"</h2>
            {move || match echanges.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des échanges…"/> }.into_any(),
                // Un compte sans fiche d'agent n'a simplement pas d'échanges.
                Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Aucun échange à afficher."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echanges.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun échange."</p> }.into_any(),
                Some(Ok(l)) => {
                    let gestion = gere();
                    view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|e| view! { <Echange e=e gestion=gestion ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
        {move || moteur.get().peut_lire_planning().then(|| view! { <Couverture version=version/> })}
        {move || gere().then(|| view! { <Gestion collegues=collegues version=version/> })}
    }
}

#[component]
fn Proposer(
    service: ServiceJourDto,
    collegues: Vec<AgentResumeDto>,
    cede: RwSignal<Option<ServiceJourDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let receveur = RwSignal::new(String::new());
    let (poste, jour, moi) = (service.poste_id, service.jour, service.agent_id);
    let mut options = vec![(String::new(), "Choisir un collègue".to_string())];
    options.extend(
        collegues
            .into_iter()
            .filter(|a| a.agent_id != moi)
            .map(|a| (a.agent_id.to_string(), a.nom_affiche)),
    );
    let envoyer = Callback::new(move |_| {
        let Ok(r) = Uuid::parse_str(&receveur.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez un collègue.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .planning_echange_demander(r, poste, jour)
                .await?;
            cede.set(None);
            Ok("Demande envoyée à votre collègue.".to_string())
        });
    });
    view! {
        <div class="classe-section">
            <h3>{format!("Céder : {}, {}", service.poste_libelle, date_longue(service.jour).to_lowercase())}</h3>
            <Selection id="pl-receveur" libelle="À qui ?" valeur=receveur options=options/>
            <div class="ui-dialogue__actions">
                <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Envoyer la demande"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| cede.set(None))>"Renoncer"</Bouton>
            </div>
        </div>
    }
}

#[component]
fn Echange(e: EchangeDto, gestion: bool, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let boutons = actions(&e, gestion);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{} cède à {}", e.demandeur_nom, e.receveur_nom)}</span>
                <span class="ui-liste__detail">{format!("{}, {}", e.poste_cede, date_longue(e.jour_cede).to_lowercase())}</span>
                {e.jour_rendu.map(|j| view! {
                    <span class="ui-liste__detail">{format!("En retour : {}, {}", e.poste_rendu.clone().unwrap_or_default(), date_longue(j).to_lowercase())}</span>
                })}
                <span class="ui-liste__detail">{libelle_etat(&e.etat)}</span>
            </div>
            <div class="ui-dialogue__actions">
                {boutons.into_iter().map(|(action, libelle)| view! {
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().planning_echange_agir(id, action).await?;
                            Ok("Échange mis à jour.".to_string())
                        });
                    })>{libelle}</Bouton>
                }).collect_view()}
            </div>
        </li>
    }
}

/// Qui est de service un jour donné, et où il manque quelqu'un.
#[component]
fn Couverture(version: RwSignal<u32>) -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let lu = LocalResource::new(move || {
        version.track();
        let d = jour
            .get()
            .parse::<NaiveDate>()
            .unwrap_or_else(|_| aujourdhui());
        async move {
            let c = session::client();
            let p = c.planning_jour(d).await?;
            let a = c.planning_attendus(d).await?;
            Ok::<_, ent_web_api::ApiError>((p, a))
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="pl-jour">
            <h2 id="pl-jour">"Qui est de service"</h2>
            <ChampTexte id="pl-date" libelle="Jour" genre="date" valeur=jour/>
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du jour…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok((p, attendus))) => view! {
                    {p.jour_ferme.then(|| view! { <p role="status">"Établissement fermé ce jour : seuls les services ajoutés apparaissent."</p> })}
                    {p.postes.is_empty().then(|| view! { <p class="texte-attenue">"Aucun poste prévu ce jour."</p> })}
                    <ul class="ui-liste">
                        {p.postes.into_iter().map(|c| {
                            let noms = c.services.iter().map(|s| {
                                if s.absent { format!("{} (absent)", s.agent_nom) } else { s.agent_nom.clone() }
                            }).collect::<Vec<_>>().join(", ");
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} · {}", c.poste_libelle, horaire(c.heure_debut, c.heure_fin))}</span>
                                        <span class="ui-liste__detail">{if noms.is_empty() { "Personne".to_string() } else { noms }}</span>
                                        {c.manque.then(|| view! {
                                            <span class="ui-champ__erreur">{format!("Il manque du monde : {} présent(s) pour {} attendu(s).", c.presents, c.effectif_min)}</span>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    {(!attendus.is_empty()).then(|| view! {
                        <h3>"Personnes extérieures ou temporaires attendues"</h3>
                        <ul class="ui-liste">
                            {attendus.into_iter().map(|a| view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{a.agent_nom}</span>
                                        <span class="ui-liste__detail">{a.nature.replace('_', " ")}</span>
                                        {a.referent_nom.map(|r| view! { <span class="ui-liste__detail">{format!("Référent : {r}")}</span> })}
                                        {(!a.services.is_empty()).then(|| view! { <span class="ui-liste__detail">{a.services.join(", ")}</span> })}
                                    </div>
                                </li>
                            }).collect_view()}
                        </ul>
                    })}
                }.into_any(),
            }}
        </section>
    }
}

const NATURES: [(&str, &str); 7] = [
    ("surveillance", "Surveillance"),
    ("accueil", "Accueil"),
    ("restauration", "Restauration"),
    ("entretien", "Entretien"),
    ("internat_nuit", "Nuit d'internat"),
    ("astreinte", "Astreinte"),
    ("autre", "Autre"),
];

const MOTIFS: [(&str, &str); 6] = [
    ("besoin_service", "Besoin du service"),
    ("remplacement", "Remplacement"),
    ("formation", "Formation"),
    ("reunion", "Réunion"),
    ("recuperation", "Récupération"),
    ("autre", "Autre"),
];

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[component]
fn Gestion(
    collegues: LocalResource<Result<Vec<AgentResumeDto>, ent_web_api::ApiError>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let postes = LocalResource::new(|| async { session::client().planning_postes().await });
    let regles = LocalResource::new(|| async { session::client().planning_regles().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        postes.refetch();
        regles.refetch();
        version.update(|v| *v += 1);
    }));
    view! {
        <section class="classe-section" aria-labelledby="pl-gestion">
            <h2 id="pl-gestion">"Tenir le planning"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match postes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des postes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| postes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let agents = collegues.get().and_then(Result::ok).unwrap_or_default();
                    view! {
                        <Postes postes=l.clone() ecriture=ecriture/>
                        <Affecter postes=l agents=agents ecriture=ecriture/>
                    }.into_any()
                }
            }}
            {move || match regles.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => ().into_any(),
                Some(Ok(l)) => view! { <Affectations regles=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <Compteurs version=version/>
    }
}

#[component]
fn Postes(postes: Vec<PosteDto>, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("surveillance".to_string());
    let debut = RwSignal::new("08:00".to_string());
    let fin = RwSignal::new("12:00".to_string());
    let jours = RwSignal::new("1 2 3 4 5".to_string());
    let semaine = RwSignal::new(String::new());
    let effectif = RwSignal::new("1".to_string());
    let creer = Callback::new(move |_| {
        let corps = serde_json::json!({
            "code": code.get_untracked(),
            "libelle": libelle.get_untracked(),
            "nature": nature.get_untracked(),
            "heure_debut": format!("{}:00", debut.get_untracked()),
            "heure_fin": format!("{}:00", fin.get_untracked()),
            "jours": jours_saisis(&jours.get_untracked()),
            "semaine": Some(semaine.get_untracked()).filter(|s| !s.is_empty()),
            "effectif_min": effectif.get_untracked().parse::<i16>().unwrap_or(1),
        });
        ecriture.lancer(async move {
            session::client().planning_poste_creer(corps).await?;
            Ok("Poste créé.".to_string())
        });
    });
    let ouverts: Vec<PosteDto> = postes
        .into_iter()
        .filter(|p| p.ferme_le.is_none_or(|f| f > aujourdhui()))
        .collect();
    view! {
        <h3>"Postes"</h3>
        <ul class="ui-liste">
            {ouverts.into_iter().map(|p| {
                let id = p.id;
                let nom = format!("Fermer le poste {}", p.libelle);
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{p.libelle}</span>
                            <span class="ui-liste__detail">{format!("{}, au moins {} personne(s)", horaire(p.heure_debut, p.heure_fin), p.effectif_min)}</span>
                        </div>
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=nom
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().planning_poste_fermer(id, aujourdhui() + Duration::days(1)).await?;
                                Ok("Poste fermé à partir de demain.".to_string())
                            }))>"Fermer"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
        <details>
            <summary>"Créer un poste"</summary>
            <ChampTexte id="pl-code" libelle="Code court" valeur=code requis=true/>
            <ChampTexte id="pl-libelle" libelle="Nom du poste" valeur=libelle requis=true/>
            <Selection id="pl-nature" libelle="Nature" valeur=nature options=paires(&NATURES)/>
            <ChampTexte id="pl-debut" libelle="Début" genre="time" valeur=debut/>
            <ChampTexte id="pl-fin" libelle="Fin" genre="time" valeur=fin/>
            <ChampTexte id="pl-jours" libelle="Jours" valeur=jours aide="1 = lundi … 7 = dimanche, séparés par des espaces."/>
            <Selection id="pl-semaine" libelle="Semaines" valeur=semaine
                options=paires(&[("", "Toutes"), ("a", "Semaines A"), ("b", "Semaines B")])/>
            <ChampTexte id="pl-effectif" libelle="Effectif minimal" genre="number" valeur=effectif/>
            <Bouton en_cours=ecriture.en_cours on_click=creer>"Créer le poste"</Bouton>
        </details>
    }
}

/// Affecter quelqu'un à un poste dans la durée, ou ajouter / retirer un seul jour.
#[component]
fn Affecter(
    postes: Vec<PosteDto>,
    agents: Vec<AgentResumeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let poste = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(String::new());
    let jour = RwSignal::new(aujourdhui().to_string());
    let motif = RwSignal::new("besoin_service".to_string());
    let choix = move || match (
        Uuid::parse_str(&agent.get_untracked()),
        Uuid::parse_str(&poste.get_untracked()),
    ) {
        (Ok(a), Ok(p)) => Some((a, p)),
        _ => {
            ecriture
                .erreur
                .set(Some("Choisissez la personne et le poste.".into()));
            None
        }
    };
    let affecter = Callback::new(move |_| {
        let (Some((a, p)), Some(d)) = (choix(), date_saisie(du)) else {
            ecriture.manque("Choisissez l'agent et la date.");
            return;
        };
        let f = date_saisie(au);
        ecriture.lancer(async move {
            session::client().planning_regle_poser(a, p, d, f).await?;
            Ok("Affectation enregistrée.".to_string())
        });
    });
    let exception = move |nature: &'static str| {
        let (Some((a, p)), Some(d)) = (choix(), date_saisie(jour)) else {
            ecriture.manque("Choisissez l'agent et la date.");
            return;
        };
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .planning_exception_poser(a, p, d, nature, &m)
                .await?;
            Ok("Jour modifié.".to_string())
        });
    };
    let mut opt_agents = vec![(String::new(), "Choisir".to_string())];
    opt_agents.extend(
        agents
            .into_iter()
            .map(|a| (a.agent_id.to_string(), a.nom_affiche)),
    );
    let mut opt_postes = vec![(String::new(), "Choisir".to_string())];
    opt_postes.extend(postes.into_iter().map(|p| (p.id.to_string(), p.libelle)));
    view! {
        <h3>"Affecter"</h3>
        <Selection id="pl-agent" libelle="Personne" valeur=agent options=opt_agents/>
        <Selection id="pl-poste" libelle="Poste" valeur=poste options=opt_postes/>
        <ChampTexte id="pl-du" libelle="À partir du" genre="date" valeur=du/>
        <ChampTexte id="pl-au" libelle="Jusqu'au (facultatif)" genre="date" valeur=au/>
        <Bouton en_cours=ecriture.en_cours on_click=affecter>"Affecter dans la durée"</Bouton>
        <ChampTexte id="pl-jour-exc" libelle="Ou un seul jour" genre="date" valeur=jour/>
        <Selection id="pl-motif" libelle="Motif" valeur=motif options=paires(&MOTIFS)/>
        <div class="ui-dialogue__actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exception("ajout"))>"Ajouter ce jour"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exception("retrait"))>"Retirer ce jour"</Bouton>
        </div>
    }
}

/// Les affectations en cours ou à venir : on y met fin ce soir, ou on retire celle qui n'a pas commencé.
#[component]
fn Affectations(regles: Vec<RegleSuivieDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <h3>"Affectations dans la durée"</h3>
        <ul class="ui-liste">
            {regles.into_iter().map(|r| {
                let id = r.id;
                let commencee = r.du <= aujourdhui();
                let geste = if commencee { "Terminer aujourd'hui" } else { "Retirer" };
                let nom = format!("{geste} : {}, {}", r.agent_nom, r.poste_libelle);
                let periode = match r.au {
                    Some(a) => format!("Du {} au {}", r.du.format("%d/%m/%Y"), a.format("%d/%m/%Y")),
                    None if !commencee => format!("À partir du {}", r.du.format("%d/%m/%Y")),
                    None => format!("Depuis le {}", r.du.format("%d/%m/%Y")),
                };
                // Terminée aujourd'hui, une affectation qui finit ce jour n'a plus rien à terminer.
                let utile = r.au != Some(aujourdhui());
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{format!("{} : {}", r.poste_libelle, r.agent_nom)}</span>
                            <span class="ui-liste__detail">{periode}</span>
                        </div>
                        {utile.then(|| view! {
                            <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=nom
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().planning_regle_finir(id, commencee.then(aujourdhui)).await?;
                                    Ok("Affectation mise à jour.".to_string())
                                }))>{geste}</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Heures planifiées et dues sur une période (l'année scolaire en cours par défaut).
#[component]
fn Compteurs(version: RwSignal<u32>) -> impl IntoView {
    let auj = aujourdhui();
    let annee = if auj.month() >= 9 {
        auj.year()
    } else {
        auj.year() - 1
    };
    let du = RwSignal::new(format!("{annee}-09-01"));
    let au = RwSignal::new(auj.to_string());
    let lu = LocalResource::new(move || {
        version.track();
        let (d, f) = (du.get(), au.get());
        async move {
            match (d.parse::<NaiveDate>(), f.parse::<NaiveDate>()) {
                (Ok(d), Ok(f)) => session::client().planning_compteurs(d, f).await.map(Some),
                _ => Ok(None),
            }
        }
    });
    view! {
        <details class="classe-section">
            <summary>"Heures planifiées et dues"</summary>
            <ChampTexte id="pl-cdu" libelle="Du" genre="date" valeur=du/>
            <ChampTexte id="pl-cau" libelle="Au" genre="date" valeur=au/>
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Calcul…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Indiquez les deux dates."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <table class="ui-tableau"><caption class="ui-sr">"Heures de service par personne"</caption>
                        <thead><tr><th scope="col">"Personne"</th><th scope="col">"Planifiées"</th><th scope="col">"Dues"</th><th scope="col">"Écart"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|c| {
                                let h = |v: Option<f64>| v.map_or_else(|| "—".to_string(), |v| format!("{v:.1} h"));
                                view! {
                                    <tr><th scope="row">{c.agent_nom}</th><td>{h(Some(c.heures_planifiees))}</td>
                                        <td>{h(c.heures_dues)}</td><td>{h(c.ecart)}</td></tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any(),
            }}
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(etat: &str, place: Option<&str>) -> EchangeDto {
        EchangeDto {
            id: Uuid::nil(),
            demandeur_agent_id: Uuid::nil(),
            receveur_agent_id: Uuid::nil(),
            poste_cede_id: Uuid::nil(),
            jour_cede: NaiveDate::from_ymd_opt(2026, 1, 7).expect("date"),
            poste_rendu_id: None,
            jour_rendu: None,
            etat: etat.into(),
            demandeur_nom: String::new(),
            receveur_nom: String::new(),
            poste_cede: String::new(),
            poste_rendu: None,
            ma_place: place.map(str::to_string),
        }
    }

    #[test]
    fn chacun_ne_voit_que_ses_gestes() {
        let noms = |x: &EchangeDto, g| actions(x, g).iter().map(|a| a.0).collect::<Vec<_>>();
        assert_eq!(
            noms(&e("demande", Some("receveur")), false),
            ["acceptation", "refus"]
        );
        assert_eq!(
            noms(&e("demande", Some("demandeur")), false),
            ["annulation"]
        );
        assert_eq!(
            noms(&e("accepte", None), true),
            ["annulation", "validation", "rejet"]
        );
        assert!(noms(&e("valide", Some("demandeur")), true).is_empty());
        assert!(noms(&e("demande", None), false).is_empty());
    }

    #[test]
    fn semaine_et_jours() {
        let j = NaiveDate::from_ymd_opt(2026, 12, 24).expect("date");
        assert_eq!(
            lundi(j),
            NaiveDate::from_ymd_opt(2026, 12, 21).expect("date")
        );
        assert_eq!(jours_saisis("1, 3;5 9"), vec![1, 3, 5]);
    }
}
