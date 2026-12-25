//! Discipline, lot D4 : accueil des exclus de la classe, liste du jour, suspension conservatoire de l'accès et remise
//! contrôlée d'un élève (socle 13) : `/web/discipline/accueil`.
//!
//! Règles d'écran : la liste du jour ne montre que des noms et des classes (**jamais un motif ni une date de fin**,
//! R-DS41) ; le nombre de places, les droits (`discipline.eleves.remettre`…), les délais et les refus sont ceux du
//! serveur, que l'écran montre tels quels. Une suspension conservatoire n'a aucun effet sur le dossier de l'élève.

use chrono::Duration;
use ent_types::discipline_d4::{ListeAccueilDto, ListeDuJourDto, SeanceAccueilDto, SuspensionDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::est_direction;
use super::modele_d3::options;
use super::modele_d4::{
    corps_affectation, corps_geste_suspension, corps_pointage, corps_remise_eleve,
    corps_seance_accueil, corps_suspension, libelle_motif_suspension, options_parents,
    options_remise, places_restantes, MOTIFS_REMISE, MOTIFS_SUSPENSION, QUALITES_SUSPENDU,
};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::composants_metier::personnes_recuperation::{options_personnes, options_titulaires};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

#[component]
pub fn PageAccueil() -> impl IntoView {
    // Suspendre : direction avec le droit des mesures conservatoires (le serveur revérifie).
    let direction = est_direction();
    let moteur = use_droits_moteur();
    let peut_suspendre =
        Memo::new(move |_| direction.get() && moteur.get().a("discipline.mesures_conservatoires"));
    let voit_seances = Memo::new(move |_| seances_visibles(&moteur.get()));
    view! {
        <Title text="Accueil des élèves exclus"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Accueil et accès".to_string()
            sous_titre="Qui n'entre pas aujourd'hui, accueil des exclus de la classe, suspension de l'accès, remise d'un élève.".to_string()
        />
        <ListeDuJour/>
        {move || voit_seances.get().then(|| view! { <Seances/> })}
        {move || peut_suspendre.get().then(|| view! { <Suspension/> })}
        <Remise/>
    }
}

// ═══════════════════════════ Liste du jour ═══════════════════════════

#[component]
fn ListeDuJour() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().discipline_liste_du_jour().await });
    view! {
        <section class="ra-section" aria-labelledby="acc-jour">
            <h2 id="acc-jour" class="vs-section-titre">"Qui n'entre pas aujourd'hui"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la liste du jour…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ContenuListeDuJour l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuListeDuJour(l: ListeDuJourDto) -> impl IntoView {
    let vide = l.eleves.is_empty() && l.parents.is_empty();
    view! {
        <p class="texte-attenue">{date_longue(l.jour)}" : noms et classes seulement, sans motif."</p>
        {vide.then(|| view! { <p class="texte-attenue">"Personne n'est interdit d'accès aujourd'hui."</p> })}
        {(!l.eleves.is_empty()).then(|| view! {
            <h3>"Élèves"</h3>
            <ul class="dis-personnes">
                {l.eleves.iter().map(|p| view! {
                    <li class="dis-personne">
                        <strong>{format!("{} {}", p.prenom.clone().unwrap_or_default(), p.nom)}</strong>
                        {p.classe.clone().map(|c| format!(" · {c}"))}
                    </li>
                }).collect_view()}
            </ul>
        })}
        {(!l.parents.is_empty()).then(|| view! {
            <h3>"Parents"</h3>
            <ul class="dis-personnes">
                {l.parents.iter().map(|p| view! {
                    <li class="dis-personne">{format!("{} {}", p.prenom.clone().unwrap_or_default(), p.nom)}</li>
                }).collect_view()}
            </ul>
        })}
    }
}

// ═══════════════════════════ Séances d'accueil ═══════════════════════════

/// Lire les séances : gérer les retenues ou suivre l'exécution (mêmes droits que le serveur).
fn seances_visibles(m: &DroitsMoteur) -> bool {
    m.a("discipline.retenues.gerer")
        || m.a("discipline.execution.suivre")
        || m.a("discipline.procedures.engager")
}

#[component]
fn Seances() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let j = aujourdhui();
            session::client()
                .discipline_seances_accueil(j, j + Duration::days(30))
                .await
        }
    });
    let choisie = RwSignal::new(None::<Uuid>);
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let creer = move |_| match corps_seance_accueil(
        &jour.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
        &lieu.get_untracked(),
        &capacite.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_creer_seance_accueil(&corps)
                .await
                .map(|_| "Séance d'accueil créée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let moteur = use_droits_moteur();
    let cree = Memo::new(move |_| moteur.get().a("discipline.retenues.gerer"));
    view! {
        <section class="ra-section" aria-labelledby="acc-seances">
            <h2 id="acc-seances" class="vs-section-titre">"Accueil des exclus de la classe"</h2>
            <p class="texte-attenue">"Séances des 30 prochains jours. Pour y affecter un élève, ouvrez sa sanction depuis l'exécution des sanctions."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des séances d'accueil…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune séance".to_string()>"Aucune séance d'accueil prévue."</EtatVide> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| view! { <LigneSeance s=s choisie=choisie/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || choisie.get().map(|id| view! { <Detail id=id choisie=choisie/> })}
            {move || cree.get().then(|| view! {
                <h3>"Créer une séance d'accueil"</h3>
                <ChampTexte id="acc-jour-s" libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id="acc-debut" libelle="Début" valeur=debut genre="time" requis=true/>
                <ChampTexte id="acc-fin" libelle="Fin" valeur=fin genre="time" requis=true/>
                <ChampTexte id="acc-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
                <ChampTexte id="acc-cap" libelle="Places" valeur=capacite genre="number" requis=true/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer la séance"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn LigneSeance(s: SeanceAccueilDto, choisie: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = s.id;
    view! {
        <li class="dis-personne">
            <p>
                <strong>{date_longue(s.jour)}</strong>" · "{date_heure_paris(s.debut)}" – "{date_heure_paris(s.fin)}
                " "<Badge libelle=format!("{} place(s) libre(s)", places_restantes(s.capacite, s.accueillis)) ton=TonEtat::Info/>
            </p>
            {s.lieu.clone().map(|l| view! { <p class="texte-attenue">{l}</p> })}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir la liste"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Detail(id: Uuid, choisie: RwSignal<Option<Uuid>>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_liste_accueil(id).await }
    });
    view! {
        <div class="dis-personne">
            <h3>"Liste de la séance"</h3>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la liste…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ContenuListeAccueil l=l ecriture=ecriture/> }.into_any(),
            }}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(None))>"Fermer"</Bouton>
            </div>
        </div>
    }
}

#[component]
fn ContenuListeAccueil(l: ListeAccueilDto, ecriture: Ecriture) -> impl IntoView {
    let vide = l.eleves.is_empty();
    view! {
        {vide.then(|| view! { <p class="texte-attenue">"Aucun élève affecté."</p> })}
        <ul class="dis-personnes">
            {l.eleves.into_iter().map(|e| {
                let id = e.id;
                let pointer = move |code: &'static str| {
                    match corps_pointage(code) {
                        Ok(corps) => ecriture.lancer(async move {
                            session::client()
                                .discipline_pointer_accueil(id, &corps)
                                .await
                                .map(|_| "Présence pointée.".to_string())
                        }),
                        Err(m) => ecriture.erreur.set(Some(m)),
                    };
                };
                let presence = match e.presence.as_deref() {
                    Some("present") => "Présent",
                    Some("absent") => "Absent",
                    _ => "Pas encore pointé",
                };
                view! {
                    <li class="dis-personne">
                        <p>
                            <strong>{e.eleve_nom.clone()}</strong>
                            {e.classe.clone().map(|c| format!(" · {c}"))}
                            {e.travail_prevu.then_some(" · travail prévu")}
                        </p>
                        <p class="texte-attenue">{presence}</p>
                        {e.presence.is_none().then(|| view! {
                            <div class="dis-actions">
                                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| pointer("present"))>"Présent"</Bouton>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer("absent"))>"Absent"</Bouton>
                            </div>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Depuis une sanction d'exclusion de la classe : l'affecter à une séance d'accueil prévue dans les 30 jours.
#[component]
pub fn AffecterAccueil(sanction: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let seance = RwSignal::new(String::new());
    let travail = RwSignal::new(false);
    let liste = LocalResource::new(|| async {
        let j = aujourdhui();
        session::client()
            .discipline_seances_accueil(j, j + Duration::days(30))
            .await
    });
    let valider = move |_| match (
        Uuid::parse_str(seance.get_untracked().trim()),
        corps_affectation(&sanction.to_string(), travail.get_untracked()),
    ) {
        (Ok(s), Ok(corps)) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_affecter_accueil(s, &corps)
                    .await
                    .map(|_| "Élève affecté à la séance d'accueil.".to_string())
            });
        }
        _ => ecriture
            .erreur
            .set(Some("Choisissez une séance.".to_string())),
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Affecter à une séance d'accueil"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Affecter à une séance d'accueil".to_string() id="acc-dialogue-affecter".to_string()>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des séances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.into_iter().map(|s| (
                            s.id.to_string(),
                            format!("{} · {} place(s) libre(s)", date_longue(s.jour), places_restantes(s.capacite, s.accueillis)),
                        )))
                        .collect();
                    view! { <Selection id="acc-aff-seance" libelle="Séance" valeur=seance options=options requis=true/> }.into_any()
                }
            }}
            <Case id="acc-aff-travail" libelle="Du travail est prévu" coche=travail/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(valider)>"Affecter"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════ Suspension conservatoire ═══════════════════════════

#[component]
fn Suspension() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let parent = RwSignal::new(String::new());
    let choisir = Callback::new(move |(id, nom): (Uuid, String)| {
        parent.set(String::new());
        eleve.set(Some((id, nom)));
    });
    let qualite = RwSignal::new("eleve".to_string());
    let motif = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let saisine = RwSignal::new(String::new());
    let confirmation = RwSignal::new(false);
    let en_cours = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_suspensions().await }
    });
    let suspendre = move |confirme: bool| {
        let Some((id, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        match corps_suspension(
            &qualite.get_untracked(),
            id,
            &parent.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
            &motif.get_untracked(),
            &saisine.get_untracked(),
        ) {
            Ok(corps) if confirme => ecriture.lancer(async move {
                session::client()
                    .discipline_suspendre_acces(&corps)
                    .await
                    .map(|_| {
                        let _ = eleve.try_set(None);
                        let _ = qualite.try_set("eleve".to_string());
                        for champ in [parent, motif, debut, fin, saisine] {
                            let _ = champ.try_set(String::new());
                        }
                        "Accès suspendu.".to_string()
                    })
            }),
            Ok(_) => confirmation.set(true),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let mut motifs = vec![(String::new(), "Choisir…".to_string())];
    motifs.extend(options(MOTIFS_SUSPENSION));
    view! {
        <section class="ra-section" aria-labelledby="acc-susp">
            <h2 id="acc-susp" class="vs-section-titre">"Suspension conservatoire de l'accès"</h2>
            <p class="texte-attenue">"Motif codé, sans texte libre : aucun effet sur le dossier de l'élève. Le DASEN doit être saisi."</p>
            <RetourEcriture ecriture=ecriture/>
            <RechercheEleve id="acc-susp-q" libelle="Rechercher l'élève (nom, prénom ou classe)" action="Suspendre l'accès de" on_choisir=choisir/>
            {move || eleve.get().map(|(_, nom)| view! { <p>"Élève choisi : "<strong>{nom}</strong></p> })}
            <Selection id="acc-susp-qualite" libelle="Qui est suspendu" valeur=qualite options=options(QUALITES_SUSPENDU)/>
            {move || (qualite.get() == "parent").then(|| match eleve.get() {
                Some((id, _)) => view! { <ChoixParent eleve=id valeur=parent/> }.into_any(),
                None => view! { <p class="texte-attenue">"Choisissez d'abord l'élève."</p> }.into_any(),
            })}
            <Selection id="acc-susp-motif" libelle="Motif" valeur=motif options=motifs requis=true/>
            <ChampTexte id="acc-susp-debut" libelle="Du" valeur=debut genre="date" requis=true/>
            <ChampTexte id="acc-susp-fin" libelle="Au" valeur=fin genre="date" requis=true/>
            <ChampTexte id="acc-susp-saisine" libelle="DASEN saisi le (facultatif)" valeur=saisine genre="date"/>
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| suspendre(false))>"Suspendre l'accès"</Bouton>
            </div>
            <Confirmation ouvert=confirmation id="acc-susp-confirmation".to_string() titre="Suspendre l'accès ?".to_string()
                message="La personne choisie ne pourra plus entrer dans l'établissement sur la période indiquée.".to_string()
                libelle_confirmer="Suspendre l'accès" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| suspendre(true))/>
            <h3>"Suspensions en cours"</h3>
            {move || match en_cours.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des suspensions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| en_cours.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune suspension en cours."</p> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|s| view! { <SuiteSuspension s=s ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

/// Le parent visé : un responsable dont le lien à l'élève est actif.
#[component]
fn ChoixParent(eleve: Uuid, valeur: RwSignal<String>) -> impl IntoView {
    let responsables =
        LocalResource::new(
            move || async move { session::client().responsables_eleve(eleve).await },
        );
    view! {
        {move || match responsables.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des responsables…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| responsables.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <Selection id="acc-susp-parent" libelle="Parent suspendu" valeur=valeur options=options_parents(&l) requis=true/>
            }.into_any(),
        }}
    }
}

#[component]
fn SuiteSuspension(s: SuspensionDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let saisine = RwSignal::new(String::new());
    let geste = move |lever: bool| {
        match corps_geste_suspension(&saisine.get_untracked(), lever) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_geste_suspension(id, &corps)
                    .await
                    .map(|_| {
                        if lever {
                            "Suspension levée."
                        } else {
                            "Saisine du DASEN enregistrée."
                        }
                        .to_string()
                    })
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        };
    };
    let a_saisir = s.saisine_dasen_le.is_none();
    view! {
        <Alerte niveau=Niveau::Info titre="Accès suspendu".to_string()>
            <p>
                <NomEleve eleve=s.eleve_id/>
                {(s.qualite == "parent").then_some(" (un parent)")}
                " · "{libelle_motif_suspension(&s.motif_code)}
                {format!(" · du {} au {}", date_longue(s.debut), date_longue(s.fin))}
            </p>
            <p class="texte-attenue">
                {match s.saisine_dasen_le {
                    Some(d) => format!("DASEN saisi le {}", date_longue(d)),
                    None => "DASEN pas encore saisi".to_string(),
                }}
            </p>
            {a_saisir.then(|| view! {
                <ChampTexte id=format!("acc-susp-saisine-{id}") libelle="DASEN saisi le" valeur=saisine genre="date"/>
            })}
            <div class="dis-actions">
                {a_saisir.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste(false))>"Enregistrer la saisine"</Bouton>
                })}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste(true))>"Lever la suspension"</Bouton>
            </div>
        </Alerte>
    }
}

// ═══════════════════════════ Remise contrôlée d'un élève ═══════════════════════════

#[component]
fn Remise() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let personne = RwSignal::new(String::new());
    let choisir = Callback::new(move |(id, nom): (Uuid, String)| {
        personne.set(String::new());
        eleve.set(Some((id, nom)));
    });
    let motif = RwSignal::new(String::new());
    let remettre = move |_| {
        let Some((id, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        match corps_remise_eleve(id, &motif.get_untracked(), &personne.get_untracked()) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_remettre_eleve(&corps)
                    .await
                    .map(|r| {
                        let _ = eleve.try_set(None);
                        let _ = personne.try_set(String::new());
                        let _ = motif.try_set(String::new());
                        format!("Remise enregistrée le {}.", date_heure_paris(r.remis_le))
                    })
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let mut motifs = vec![(String::new(), "Choisir…".to_string())];
    motifs.extend(options(MOTIFS_REMISE));
    view! {
        <section class="ra-section" aria-labelledby="acc-remise">
            <h2 id="acc-remise" class="vs-section-titre">"Remise contrôlée d'un élève"</h2>
            <p class="texte-attenue">"Pour un élève exclu, sous mesure conservatoire ou suspendu : un mineur n'est remis qu'à une personne autorisée ; seul un élève majeur part seul. Le serveur contrôle et refuse sinon."</p>
            <RetourEcriture ecriture=ecriture/>
            <RechercheEleve id="acc-remise-q" libelle="Rechercher l'élève (nom, prénom ou classe)" action="Remettre" on_choisir=choisir/>
            {move || eleve.get().map(|(id, nom)| view! {
                <p>"Élève choisi : "<strong>{nom}</strong></p>
                <ChoixPersonne eleve=id valeur=personne/>
            })}
            <Selection id="acc-remise-motif" libelle="Motif de la remise" valeur=motif options=motifs requis=true/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(remettre)>"Enregistrer la remise"</Bouton>
            </div>
        </section>
    }
}

/// À qui l'élève est remis : titulaires et personnes autorisées de son dossier, ou départ seul d'un majeur.
#[component]
fn ChoixPersonne(eleve: Uuid, valeur: RwSignal<String>) -> impl IntoView {
    let contacts =
        LocalResource::new(
            move || async move { session::client().contacts_recuperation(eleve).await },
        );
    let responsables =
        LocalResource::new(
            move || async move { session::client().responsables_eleve(eleve).await },
        );
    view! {
        {move || match (contacts.get(), responsables.get()) {
            (Some(c), Some(r)) => {
                let erreur = c.as_ref().err().or(r.as_ref().err()).cloned();
                let options = options_remise(
                    r.map(|l| options_titulaires(&l)).unwrap_or_default(),
                    c.map(|l| options_personnes(&l)).unwrap_or_default(),
                );
                view! {
                    {erreur.map(|e| view! {
                        <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| {
                            contacts.refetch();
                            responsables.refetch();
                        })/>
                    })}
                    <Selection id="acc-remise-personne" libelle="Remis à" valeur=valeur options=options requis=true/>
                }.into_any()
            }
            _ => view! { <Squelette lignes=1 libelle="Chargement des personnes autorisées…"/> }.into_any(),
        }}
    }
}
