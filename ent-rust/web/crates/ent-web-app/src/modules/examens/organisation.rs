//! Organisation d'une épreuve (socle 38, EX3 et EX4) : `/web/examens/epreuves/:id`. Quatre sections, chacune avec sa propre
//! ressource : salles, placement des candidats, surveillances, contrôle du plan. Le serveur décide (capacités,
//! conflits de créneau, droits) ; l'écran propose avant d'écrire (le placement et la répartition des surveillants se
//! prévisualisent, rien n'est écrit tant qu'on n'applique pas) et dit ce qui manque.

use ent_types::examens::{ControleDto, PlaceExamenDto, PlanDto, PropositionDto, SalleEpreuveDto};
use ent_types::personnels::AgentResumeDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, Niveau, OptionSegment,
    Segmente, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::commun::GardeExamens;
use super::cours_touches::CoursTouches;
use super::gestes::{AmenagementsEpreuve, IncidentsEpreuve};
use super::organisation_modele::{
    est_pret, libelle_role, options_role, phrase_place, places_de_salle, remplissage,
    resume_controle, suivi_lecture, valider_deplacement, valider_erratum, valider_modif_salle,
    valider_proposition, valider_salle, valider_surveillance,
};
use super::sujets_copies::{CopiesEpreuve, SujetsEpreuve};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;

#[component]
pub fn PageEpreuveExamen() -> impl IntoView {
    view! {
        <Title text="Organisation d'une épreuve"/>
        <GardeExamens titre="Organisation de l'épreuve" sous_titre="Salles, placement, surveillances et contrôle du plan.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let section = RwSignal::new("salles".to_string());
    view! {
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::EXAMENS>"Examens"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Organisation de l'épreuve"</span>
        </nav>
        {move || match id.get() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Identifiant d'épreuve invalide."/> }.into_any(),
            Some(id) => view! {
                <Segmente nom="exa-org-section" legende="Section" valeur=section
                    options=vec![
                        OptionSegment::new("salles", "Salles"),
                        OptionSegment::new("placement", "Placement"),
                        OptionSegment::new("surveillances", "Surveillances"),
                        OptionSegment::new("amenagements", "Aménagements"),
                        OptionSegment::new("controle", "Contrôle"),
                        OptionSegment::new("incidents", "Incidents"),
                        OptionSegment::new("sujets", "Sujets"),
                        OptionSegment::new("copies", "Copies"),
                        OptionSegment::new("errata", "Errata"),
                        OptionSegment::new("cours", "Cours touchés"),
                    ]/>
                {move || match section.get().as_str() {
                    "placement" => view! { <Placement epreuve=id/> }.into_any(),
                    "surveillances" => view! { <Surveillances epreuve=id/> }.into_any(),
                    "amenagements" => view! { <AmenagementsEpreuve epreuve=id/> }.into_any(),
                    "incidents" => view! { <IncidentsEpreuve epreuve=id/> }.into_any(),
                    "sujets" => view! { <SujetsEpreuve epreuve=id/> }.into_any(),
                    "copies" => view! { <CopiesEpreuve epreuve=id/> }.into_any(),
                    "controle" => view! { <Controle epreuve=id/> }.into_any(),
                    "errata" => view! { <Errata epreuve=id/> }.into_any(),
                    "cours" => view! { <CoursTouches epreuve=id/> }.into_any(),
                    _ => view! { <Salles epreuve=id/> }.into_any(),
                }}
            }.into_any(),
        }}
    }
}

/// Personnes rattachées à un compte (seules à pouvoir être responsables ou surveillantes).
fn personnes(l: Vec<AgentResumeDto>) -> Vec<(Uuid, String)> {
    let mut v: Vec<(Uuid, String)> = l
        .into_iter()
        .filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche)))
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    v
}

fn nom_de(l: &[(Uuid, String)], id: Option<Uuid>) -> String {
    id.and_then(|i| l.iter().find(|(u, _)| *u == i).map(|(_, n)| n.clone()))
        .unwrap_or_else(|| "Personne non listée".to_string())
}

// ── Salles ─────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Salles(epreuve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let salles = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_salles(epreuve).await }
    });
    let agents = LocalResource::new(|| async {
        session_web::client().annuaire_personnel("", "actif").await
    });
    view! {
        <section aria-labelledby="exa-salles">
            <h2 id="exa-salles" class="vs-section-titre">"Salles de l'épreuve"</h2>
            <p class="texte-attenue">"La capacité d'examen est par défaut la moitié de la capacité ordinaire de la salle. Une salle « à part » n'est jamais remplie automatiquement."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match salles.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des salles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune salle" message="Aucune salle n'est prévue pour cette épreuve."/> }.into_any(),
                Some(Ok(l)) => {
                    let noms = agents.get().and_then(Result::ok).map(personnes).unwrap_or_default();
                    view! {
                        <ul class="jvs-liste">
                            {l.into_iter().map(|s| view! { <LigneSalle s=s noms=noms.clone() ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| view! { <AjoutSalle epreuve=epreuve agents=agents ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn LigneSalle(s: SalleEpreuveDto, noms: Vec<(Uuid, String)>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = s.id;
    let depasse = s.places > i64::from(s.capacite_utile);
    let capacite = RwSignal::new(s.capacite_utile.to_string());
    let responsable = RwSignal::new(
        s.responsable_user_id
            .map(|u| u.to_string())
            .unwrap_or_default(),
    );
    let erreur = RwSignal::new(None::<String>);
    let fin = s.fin_prevue;
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucun".to_string()))
        .chain(noms.iter().map(|(u, n)| (u.to_string(), n.clone())))
        .collect();
    let resp = nom_de(&noms, s.responsable_user_id);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_modif_salle(
            &capacite.get_untracked(),
            &responsable.get_untracked(),
            Some(fin),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(m) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_salle_modifier(id, &m).await?;
                    Ok("Salle modifiée.".to_string())
                });
            }
        }
    };
    let lib = s.libelle.clone();
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{s.libelle.clone()}</h3>
            {s.a_part.then(|| view! { <Badge libelle="À part" ton=TonEtat::Info/> })}
            <Badge libelle=remplissage(&s) ton=if depasse { TonEtat::Mal } else { TonEtat::Neutre }/>
            <p class="texte-attenue">{if s.responsable_user_id.is_some() { format!("Responsable : {resp}") } else { "Aucun responsable".to_string() }}</p>
            {move || moteur.get().a("examens.session_gerer").then(|| {
                let options = options.clone();
                let lib = lib.clone();
                view! {
                    <form class="exa-formulaire" on:submit=enregistrer novalidate=true>
                        <ChampTexte id=format!("exa-sal-cap-{id}") libelle=format!("Capacité d'examen : {lib}") valeur=capacite genre="number" requis=true/>
                        <Selection id=format!("exa-sal-resp-{id}") libelle=format!("Responsable : {lib}") valeur=responsable options=options/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <div class="exa-actions">
                            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                            <Bouton variante=Variante::Danger libelle_accessible=format!("Retirer la salle {lib}")
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session_web::client().examens_salle_retirer(id).await?;
                                    Ok("Salle retirée de l'épreuve.".to_string())
                                }))>"Retirer la salle"</Bouton>
                        </div>
                    </form>
                }
            })}
        </li>
    }
}

#[component]
fn AjoutSalle(
    epreuve: Uuid,
    agents: LocalResource<Result<Vec<AgentResumeDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let salles = LocalResource::new(|| async { session_web::client().salles().await });
    let salle = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let a_part = RwSignal::new(false);
    let responsable = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_salle(
            &salle.get_untracked(),
            &capacite.get_untracked(),
            a_part.get_untracked(),
            &responsable.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_salle_ajouter(epreuve, &n)
                        .await?;
                    Ok("Salle ajoutée.".to_string())
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Ajouter une salle"</h3>
        {move || match salles.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des salles de l'établissement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                    .chain(l.into_iter().map(|s| (s.id.to_string(), match s.capacite { Some(c) => format!("{} ({c} places)", s.libelle), None => s.libelle })))
                    .collect();
                let resp: Vec<(String, String)> = std::iter::once((String::new(), "Aucun".to_string()))
                    .chain(agents.get().and_then(Result::ok).map(personnes).unwrap_or_default().into_iter().map(|(u, n)| (u.to_string(), n)))
                    .collect();
                view! {
                    <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                        <Selection id="exa-as-salle" libelle="Salle" valeur=salle options=options requis=true/>
                        <ChampTexte id="exa-as-cap" libelle="Capacité d'examen (facultative)" valeur=capacite genre="number"
                            aide="Vide : la moitié de la capacité ordinaire."/>
                        <Case id="exa-as-part" libelle="Salle à part (aménagements, jamais remplie automatiquement)" coche=a_part/>
                        <Selection id="exa-as-resp" libelle="Responsable" valeur=responsable options=resp/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la salle"</Bouton>
                    </form>
                }.into_any()
            }
        }}
    }
}

// ── Placement ──────────────────────────────────────────────────────────────────────────────────

#[component]
fn Placement(epreuve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let proposition = RwSignal::new(None::<PlanDto>);
    let en_cours = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let places = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_places(epreuve).await }
    });
    let salles = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_salles(epreuve).await }
    });
    let proposer = Callback::new(move |_| {
        en_cours.set(true);
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session_web::client()
                .examens_placement_proposer(epreuve)
                .await
            {
                Ok(p) => proposition.set(Some(p)),
                Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    let appliquer = Callback::new(move |_| {
        proposition.set(None);
        ecriture.lancer(async move {
            let p = session_web::client()
                .examens_placement_appliquer(epreuve)
                .await?;
            Ok(format!(
                "Placement appliqué : {} place(s), {} candidat(s) sans place.",
                p.places.len(),
                p.sans_place.len()
            ))
        });
    });
    let envoyer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let n = session_web::client()
                .examens_convocations_envoyer(epreuve)
                .await?;
            Ok(format!(
                "Convocations envoyées pour {n} candidat(s) placé(s)."
            ))
        });
    });
    view! {
        <section aria-labelledby="exa-placement">
            <h2 id="exa-placement" class="vs-section-titre">"Placement des candidats"</h2>
            <p class="texte-attenue">"La proposition ne change rien. L'application remplace les places non verrouillées ; une place déplacée à la main reste verrouillée. Personne n'est prévenu avant l'envoi des convocations."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <div class="exa-actions">
                    <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=proposer>"Voir une proposition"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer>"Envoyer les convocations"</Bouton>
                </div>
            })}
            {move || proposition.get().map(|p| view! {
                <Alerte niveau=Niveau::Info titre=format!(
                    "Proposition : {} place(s) à poser, {} candidat(s) resteraient sans place, {} paire(s) de voisins non séparée(s).",
                    p.places.len(), p.sans_place.len(), p.voisins_restants.len())>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=appliquer>"Appliquer cette proposition"</Bouton>
                </Alerte>
            })}
            {move || match (places.get(), salles.get()) {
                (Some(Ok(p)), Some(Ok(s))) => view! { <PlanSalles places=p salles=s ecriture=ecriture/> }.into_any(),
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { places.refetch(); salles.refetch(); })/> }.into_any(),
                _ => view! { <Squelette lignes=3 libelle="Chargement du plan…"/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn PlanSalles(
    places: Vec<PlaceExamenDto>,
    salles: Vec<SalleEpreuveDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    if salles.is_empty() {
        return view! { <EtatVide titre="Aucune salle" message="Ajoutez d'abord des salles à l'épreuve."/> }.into_any();
    }
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(salles.iter().map(|s| (s.id.to_string(), s.libelle.clone())))
        .collect();
    view! {
        {salles.iter().map(|s| {
            let l = places_de_salle(&places, s.id).into_iter().cloned().collect::<Vec<_>>();
            view! {
                <h3 class="vs-section-titre">{format!("{} : {}", s.libelle, remplissage(s))}</h3>
                {if l.is_empty() {
                    view! { <p class="texte-attenue">"Aucun candidat placé dans cette salle."</p> }.into_any()
                } else {
                    view! {
                        <ul class="exa-public">
                            {l.into_iter().map(|p| view! { <LignePlace p=p options=options.clone() ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            }
        }).collect_view()}
    }.into_any()
}

#[component]
fn LignePlace(
    p: PlaceExamenDto,
    options: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = p.candidat_id;
    let phrase = phrase_place(&p);
    let salle = RwSignal::new(p.salle_epreuve_id.to_string());
    let table = RwSignal::new(p.numero_table.to_string());
    let erreur = RwSignal::new(None::<String>);
    let deplacer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_deplacement(&salle.get_untracked(), &table.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(d) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_place_deplacer(id, &d).await?;
                    Ok("Candidat déplacé, place verrouillée.".to_string())
                });
            }
        }
    };
    let nom = format!("{} {}", p.prenom, p.nom);
    view! {
        <li aria-label=phrase>
            <span><strong>{format!("Table {}", p.numero_table)}</strong>{format!(" · {}", nom)}</span>
            {p.verrouillee.then(|| view! { <Badge libelle="Verrouillée" ton=TonEtat::Info/> })}
            {move || moteur.get().a("examens.session_gerer").then(|| {
                let options = options.clone();
                let nom = nom.clone();
                let nom2 = nom.clone();
                view! {
                    <form class="exa-actions" on:submit=deplacer novalidate=true>
                        <Selection id=format!("exa-pl-salle-{id}") libelle=format!("Salle de {nom}") valeur=salle options=options/>
                        <ChampTexte id=format!("exa-pl-table-{id}") libelle=format!("Table de {nom2}") valeur=table genre="number"/>
                        <Bouton variante=Variante::Secondaire soumettre=true>"Déplacer"</Bouton>
                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Libérer la place de {nom2}")
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session_web::client().examens_place_liberer(id).await?;
                                Ok("Place libérée.".to_string())
                            }))>"Libérer"</Bouton>
                    </form>
                }
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </li>
    }
}

// ── Surveillances ──────────────────────────────────────────────────────────────────────────────

#[component]
fn Surveillances(epreuve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_surveillances(epreuve).await }
    });
    let salles = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_salles(epreuve).await }
    });
    let agents = LocalResource::new(|| async {
        session_web::client().annuaire_personnel("", "actif").await
    });
    view! {
        <section aria-labelledby="exa-surv">
            <h2 id="exa-surv" class="vs-section-titre">"Surveillances"</h2>
            <p class="texte-attenue">"Une personne ne peut pas surveiller deux salles au même créneau : le serveur refuse l'affectation et le dit."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match (liste.get(), salles.get()) {
                (Some(Ok(l)), Some(Ok(s))) => {
                    let noms = agents.get().and_then(Result::ok).map(personnes).unwrap_or_default();
                    view! { <ParSalle l=l salles=s noms=noms ecriture=ecriture/> }.into_any()
                }
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { liste.refetch(); salles.refetch(); })/> }.into_any(),
                _ => view! { <Squelette lignes=3 libelle="Chargement des surveillances…"/> }.into_any(),
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <Proposition epreuve=epreuve agents=agents ecriture=ecriture/>
                <BilanHeures epreuve=epreuve agents=agents version=version/>
            })}
        </section>
    }
}

/// Heures de surveillance par personne sur la session (EXA-158).
#[component]
fn BilanHeures(
    epreuve: Uuid,
    agents: LocalResource<Result<Vec<AgentResumeDto>, ApiError>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let bilan = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session_web::client()
                .examens_surveillances_bilan(epreuve)
                .await
        }
    });
    view! {
        <h3 class="vs-section-titre">"Heures de la session par personne"</h3>
        {move || match bilan.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune surveillance affectée."</p> }.into_any(),
            Some(Ok(l)) => {
                let noms = agents.get().and_then(Result::ok).map(personnes).unwrap_or_default();
                view! {
                    <ul class="exa-public">
                        {l.into_iter().map(|h| view! {
                            <li>{format!("{} · {} h {:02} ({} surveillance(s))", nom_de(&noms, Some(h.user_id)), h.minutes / 60, h.minutes % 60, h.surveillances)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
            None => view! { <Squelette lignes=2 libelle="Chargement du bilan…"/> }.into_any(),
        }}
    }
}

#[component]
fn ParSalle(
    l: Vec<ent_types::examens::SurveillanceDto>,
    salles: Vec<SalleEpreuveDto>,
    noms: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    if salles.is_empty() {
        return view! { <EtatVide titre="Aucune salle" message="Ajoutez d'abord des salles à l'épreuve."/> }.into_any();
    }
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(noms.iter().map(|(u, n)| (u.to_string(), n.clone())))
        .collect();
    view! {
        {salles.into_iter().map(|s| {
            let sid = s.id;
            let propres: Vec<_> = l.iter().filter(|x| x.salle_epreuve_id == sid).cloned().collect();
            let noms = noms.clone();
            let options = options.clone();
            let personne = RwSignal::new(String::new());
            let role = RwSignal::new("surveillant".to_string());
            let erreur = RwSignal::new(None::<String>);
            let ajouter = move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match valider_surveillance(&personne.get_untracked(), &role.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(n) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session_web::client().examens_surveillance_ajouter(sid, &n).await?;
                            Ok("Surveillant affecté.".to_string())
                        });
                    }
                }
            };
            let lib = s.libelle.clone();
            view! {
                <h3 class="vs-section-titre">{s.libelle.clone()}</h3>
                {if propres.is_empty() {
                    view! { <p class="texte-attenue">"Aucun surveillant affecté."</p> }.into_any()
                } else {
                    view! {
                        <ul class="exa-public">
                            {propres.into_iter().map(|x| {
                                let nom = nom_de(&noms, Some(x.user_id));
                                let nom2 = nom.clone();
                                let xid = x.id;
                                view! {
                                    <li>
                                        <span>{format!("{nom} · {}", libelle_role(&x.role))}</span>
                                        {move || moteur.get().a("examens.session_gerer").then(|| {
                                            let nom2 = nom2.clone();
                                            view! {
                                                <Bouton variante=Variante::Secondaire taille=ent_web_ui::Taille::Compacte
                                                    libelle_accessible=format!("Retirer {nom2} de la surveillance")
                                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                        session_web::client().examens_surveillance_retirer(xid).await?;
                                                        Ok("Surveillant retiré.".to_string())
                                                    }))>"Retirer"</Bouton>
                                            }
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
                {move || moteur.get().a("examens.session_gerer").then(|| {
                    let options = options.clone();
                    let lib = lib.clone();
                    view! {
                        <form class="exa-formulaire" on:submit=ajouter novalidate=true>
                            <Selection id=format!("exa-sv-pers-{sid}") libelle=format!("Personne à affecter : {lib}") valeur=personne options=options/>
                            <Selection id=format!("exa-sv-role-{sid}") libelle="Rôle" valeur=role options=options_role()/>
                            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Affecter"</Bouton>
                        </form>
                    }
                })}
            }
        }).collect_view()}
    }.into_any()
}

#[component]
fn Proposition(
    epreuve: Uuid,
    agents: LocalResource<Result<Vec<AgentResumeDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let par_salle = RwSignal::new("2".to_string());
    let erreur = RwSignal::new(None::<String>);
    let resultat = RwSignal::new(None::<PropositionDto>);
    let coches: RwSignal<Vec<(Uuid, String, RwSignal<bool>)>> = RwSignal::new(Vec::new());
    Effect::new(move |_| {
        if let Some(Ok(l)) = agents.get() {
            if coches.with_untracked(Vec::is_empty) {
                coches.set(
                    personnes(l)
                        .into_iter()
                        .map(|(u, n)| (u, n, RwSignal::new(false)))
                        .collect(),
                );
            }
        }
    });
    let demande = move || {
        let pool: Vec<Uuid> = coches
            .get_untracked()
            .iter()
            .filter(|(_, _, c)| c.get_untracked())
            .map(|(u, _, _)| *u)
            .collect();
        valider_proposition(pool, &par_salle.get_untracked())
    };
    let voir = move |_| match demande() {
        Err(m) => erreur.set(Some(m)),
        Ok(d) => {
            erreur.set(None);
            leptos::task::spawn_local(async move {
                match session_web::client()
                    .examens_surveillances_proposer(epreuve, &d)
                    .await
                {
                    Ok(p) => resultat.set(Some(p)),
                    Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                }
            });
        }
    };
    let appliquer = move |_| match demande() {
        Err(m) => erreur.set(Some(m)),
        Ok(d) => {
            erreur.set(None);
            resultat.set(None);
            ecriture.lancer(async move {
                let p = session_web::client()
                    .examens_surveillances_appliquer(epreuve, &d)
                    .await?;
                Ok(format!(
                    "{} affectation(s) faite(s), {} salle(s) sous-dotée(s).",
                    p.affectations.len(),
                    p.manques.len()
                ))
            });
        }
    };
    view! {
        <h3 class="vs-section-titre">"Répartition équitable"</h3>
        <p class="texte-attenue">"Parmi les personnes cochées, les moins chargées dans la session passent d'abord ; les indisponibles, les absentes, les personnes en cours et les déjà affectées sont écartées."</p>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| coches.with_untracked(|l| l.iter().for_each(|(_, _, c)| c.set(true))))>"Tout cocher (absents et personnes en cours seront écartés)"</Bouton>
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Personnes disponibles pour surveiller"</legend>
            {move || match agents.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'annuaire…"/> }.into_any(),
                Some(Err(_)) => view! { <Alerte niveau=Niveau::Info titre="L'annuaire du personnel n'est pas accessible avec vos droits."/> }.into_any(),
                Some(Ok(_)) => view! {
                    <ul class="exa-public">
                        {coches.get().into_iter().map(|(u, n, c)| view! { <li><Case id=format!("exa-pool-{u}") libelle=n coche=c/></li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </fieldset>
        <ChampTexte id="exa-pool-par-salle" libelle="Surveillants par salle" valeur=par_salle genre="number" requis=true/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || resultat.get().map(|p| view! {
            <Alerte niveau=Niveau::Info titre=format!("Proposition : {} affectation(s), {} salle(s) sous-dotée(s).", p.affectations.len(), p.manques.len())/>
            {(!p.ecartes.is_empty()).then(|| {
                let noms = coches.get_untracked();
                view! {
                    <ul class="exa-public">
                        {p.ecartes.iter().map(|e| {
                            let nom = noms.iter().find(|(u, _, _)| *u == e.user_id).map(|(_, n, _)| n.clone()).unwrap_or_default();
                            let raison = if e.motif == "absent" { "absent(e)" } else { "en cours" };
                            view! { <li>{format!("{nom} : {raison}")}</li> }
                        }).collect_view()}
                    </ul>
                }
            })}
        })}
        <div class="exa-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| voir(()))>"Voir une proposition"</Bouton>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| appliquer(()))>"Appliquer"</Bouton>
        </div>
    }
}

// ── Contrôle ───────────────────────────────────────────────────────────────────────────────────

// ── Errata (EXA-422) ───────────────────────────────────────────────────────────────────────────

/// Corrections du sujet communiquées en cours d'épreuve : la gestion publie, les surveillants les reçoivent en salle sur
/// l'application et accusent réception. Un erratum ne se modifie pas : une erreur se corrige par un nouvel erratum.
#[component]
fn Errata(epreuve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_errata(epreuve).await }
    });
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_erratum(&texte.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(_) => {
                erreur.set(None);
                confirmer.set(true);
            }
        }
    };
    let publier = move |()| {
        let Ok(n) = valider_erratum(&texte.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session_web::client()
                .examens_erratum_publier(epreuve, &n)
                .await?;
            texte.set(String::new());
            Ok("Erratum publié.".to_string())
        });
    };
    view! {
        <section aria-labelledby="exa-errata">
            <h2 id="exa-errata" class="vs-section-titre">"Errata du sujet"</h2>
            <p class="texte-attenue">"Les personnes affectées aux salles voient l'erratum dans l'application et accusent réception ; aucune notification n'est envoyée, prévenez-les. Aucun nom de candidat ne figure dans un erratum."</p>
            <RetourEcriture ecriture=ecriture/>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <ZoneTexte id="exa-errata-texte" libelle="Nouvel erratum" valeur=texte requis=true
                    aide="600 caractères au plus. Exemple : « Question 3 : lire 12 et non 21. »"/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Publier l'erratum"</Bouton>
            </form>
            <Confirmation ouvert=confirmer id="exa-errata-confirmation" titre="Publier l'erratum ?"
                message="Un erratum publié ne se modifie ni ne se supprime : relisez-le avant de confirmer."
                libelle_confirmer="Publier" on_confirmer=Callback::new(publier)/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des errata…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun erratum" message="Aucun erratum n'a été publié pour cette épreuve."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="jvs-ligne exa-ligne">
                                <h3 class="exa-ligne__titre">{format!("Erratum n° {}", e.numero)}</h3>
                                <p>{e.texte.clone()}</p>
                                <p class="texte-attenue">{suivi_lecture(e.nb_lus, e.nb_attendus)}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Controle(epreuve: Uuid) -> impl IntoView {
    let controle =
        LocalResource::new(
            move || async move { session_web::client().examens_controle(epreuve).await },
        );
    view! {
        <section aria-labelledby="exa-controle">
            <h2 id="exa-controle" class="vs-section-titre">"Contrôle du plan"</h2>
            {move || match controle.get() {
                None => view! { <Squelette lignes=2 libelle="Contrôle en cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controle.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <ResultatControle c=c/> }.into_any(),
            }}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| controle.refetch())>"Relancer le contrôle"</Bouton>
        </section>
    }
}

#[component]
fn ResultatControle(c: ControleDto) -> impl IntoView {
    if est_pret(&c) {
        return view! { <Alerte niveau=Niveau::Succes titre="Tout est prêt : chaque candidat a sa place, chaque salle son responsable."/> }.into_any();
    }
    let lignes = resume_controle(&c);
    view! {
        <Alerte niveau=Niveau::Avertissement titre="Le plan n'est pas prêt.">
            <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
        </Alerte>
    }
    .into_any()
}
