//! Activités périscolaires (socle 43, lot P0) : `/web/periscolaire`. Le serveur reste l'autorité (places, liste
//! d'attente, autorisation d'un responsable, séances et appel) ; l'écran affiche et relie les actions.

pub mod covoiturage;
pub mod facturation;
pub mod famille;
mod historique;
pub mod modele;
mod places;
pub mod purges;
pub mod regles;
pub mod services;
pub mod soir;
pub mod transports;

use std::collections::HashMap;

use ent_types::periscolaire::{ActiviteDto, EncadrementDto, InscriptionDto, SeanceDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, GroupeChoix, Selection,
    Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::*;

/// Libellés « Prénom Nom · classe » des élèves ; un échec laisse la liste vide (l'écran dit « Élève »).
pub(crate) async fn libelles_eleves(ids: Vec<Uuid>) -> HashMap<Uuid, String> {
    if ids.is_empty() {
        return HashMap::new();
    }
    match session::client().messagerie_libelles_eleves(&ids).await {
        Ok(l) => l.into_iter().map(|x| (x.id, x.label)).collect(),
        Err(_) => HashMap::new(),
    }
}

pub(crate) fn nom_eleve(m: &HashMap<Uuid, String>, id: Uuid) -> String {
    m.get(&id).cloned().unwrap_or_else(|| "Élève".to_string())
}

pub(crate) fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
pub fn PageActivites() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Activités périscolaires"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Activités périscolaires".to_string()
            sous_titre="Clubs, études, garderie : inscriptions, séances et appel.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_lire_periscolaire() => {
                view! { <AccesRefuse message="Les activités périscolaires ne sont pas ouvertes à votre profil."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Corps gerer=moteur.get().peut_gerer_periscolaire()/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(gerer: bool) -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(|| async { session::client().periscolaire_activites().await });
    let choisie = RwSignal::new(None::<Uuid>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p><a href="/web/periscolaire/ce-soir">"Qui est hors cours ce soir"</a></p>
        <section class="per-section" aria-labelledby="per-activites">
            <h2 id="per-activites" class="vs-section-titre">"Activités"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des activités…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune activité" message="Aucune activité périscolaire n'est encore créée."/> }.into_any(),
                Some(Ok(l)) => {
                    let pour_reconduction = l.clone();
                    view! {
                        <ul class="per-liste">
                            {l.into_iter().map(|a| view! { <CarteActivite a=a gerer=gerer ecriture=ecriture choisie=choisie/> }).collect_view()}
                        </ul>
                        {gerer.then(|| view! { <regles::Reconduction activites=pour_reconduction recharger=Callback::new(move |_| liste.refetch())/> })}
                    }.into_any()
                }
            }}
        </section>
        {gerer.then(|| view! { <FormulaireActivite ecriture=ecriture/> })}
        {gerer.then(|| view! { <regles::ReglagesEtablissement/> <places::ReglageAttente/> <places::ArgentEtHeures/> })}
        {move || choisie.get().map(|id| view! { <Detail id=id gerer=gerer/> })}
        {gerer.then(|| view! { <services::FilService gerer=true service="periscolaire"/> })}
        <services::IndicateursServices/>
        {move || moteur.get().a("conservation.lots.valider").then(|| view! { <purges::Purges/> })}
    }
}

#[component]
fn CarteActivite(
    a: ActiviteDto,
    gerer: bool,
    ecriture: Ecriture,
    choisie: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let id = a.id;
    let pour_voir = a.libelle.clone();
    let pour_modifier = a.libelle.clone();
    let en_modification = RwSignal::new(false);
    let modifiable = (gerer && a.etat != "annulee").then(|| a.clone());
    let transitions = if gerer {
        transitions_proposees(&a.etat)
    } else {
        Vec::new()
    };
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{a.libelle.clone()}</strong>
                <span class="texte-attenue">{libelle_nature(&a.nature)}</span>
                <Badge libelle=libelle_etat_activite(&a.etat) ton=ton_etat_activite(&a.etat)/>
            </div>
            <p>{phrase_horaire(&a)}</p>
            <p class="texte-attenue">
                {phrase_effectif(&a)} " · " {libelle_tarif(a.tarif_centimes)}
            </p>
            <div class="per-carte__actions">
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("Voir : {pour_voir}")
                    on_click=Callback::new(move |_| choisie.set(Some(id)))
                >
                    "Voir"
                </Bouton>
                {modifiable.is_some().then(|| view! {
                    <Bouton
                        variante=Variante::Discret
                        taille=Taille::Compacte
                        libelle_accessible=format!("Modifier : {pour_modifier}")
                        on_click=Callback::new(move |_| en_modification.update(|v| *v = !*v))
                    >
                        "Modifier"
                    </Bouton>
                })}
                {transitions.into_iter().map(|(code, libelle)| {
                    let nom = a.libelle.clone();
                    view! {
                        <Bouton
                            variante=if code == "annulee" { Variante::Danger } else { Variante::Discret }
                            taille=Taille::Compacte
                            libelle_accessible=format!("{libelle} : {nom}")
                            on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().periscolaire_changer_etat(id, code).await?;
                                    Ok("Activité mise à jour.".to_string())
                                });
                            })
                        >
                            {libelle}
                        </Bouton>
                    }
                }).collect_view()}
            </div>
            {move || en_modification.get().then(|| modifiable.clone().map(|a| view! { <FormulaireActivite ecriture=ecriture existante=a/> }))}
        </li>
    }
}

/// Formulaire de création ; avec `existante`, il modifie cette activité (le code et la nature ne changent pas).
#[component]
fn FormulaireActivite(
    ecriture: Ecriture,
    #[prop(optional)] existante: Option<ActiviteDto>,
) -> impl IntoView {
    let a = existante.as_ref();
    let cible = a.map(|a| a.id);
    let (site, responsable) = (
        a.and_then(|a| a.site_id),
        a.and_then(|a| a.responsable_agent_id),
    );
    let prefixe = cible.map_or_else(|| "per".to_string(), |i| format!("per-{i}"));
    let code = RwSignal::new(a.map(|a| a.code.clone()).unwrap_or_default());
    let libelle = RwSignal::new(a.map(|a| a.libelle.clone()).unwrap_or_default());
    let nature = RwSignal::new(a.map_or_else(|| "club".to_string(), |a| a.nature.clone()));
    let places = RwSignal::new(
        a.and_then(|a| a.places)
            .map(|p| p.to_string())
            .unwrap_or_default(),
    );
    let debut = RwSignal::new(a.map_or_else(|| "17:00".to_string(), |a| heure(a.heure_debut)));
    let fin = RwSignal::new(a.map_or_else(|| "18:00".to_string(), |a| heure(a.heure_fin)));
    let du = RwSignal::new(a.map(|a| a.du.to_string()).unwrap_or_default());
    let au = RwSignal::new(a.map(|a| a.au.to_string()).unwrap_or_default());
    let tarif = RwSignal::new(
        a.and_then(|a| a.tarif_centimes)
            .map(|c| format!("{},{:02}", c / 100, c % 100))
            .unwrap_or_default(),
    );
    let jours = RwSignal::new(a.map(|a| a.jours.clone()).unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match corps_activite(
            &code.get_untracked(),
            &libelle.get_untracked(),
            &nature.get_untracked(),
            &places.get_untracked(),
            &jours.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &tarif.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(mut corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let Some(id) = cible else {
                        session::client().periscolaire_creer_activite(corps).await?;
                        return Ok("Activité créée en brouillon : ouvrez les inscriptions quand elle est prête.".to_string());
                    };
                    corps["site_id"] = serde_json::json!(site);
                    corps["responsable_agent_id"] = serde_json::json!(responsable);
                    session::client().periscolaire_modifier_activite(id, corps).await?;
                    Ok("Activité modifiée. Les familles sont prévenues si les jours ou les horaires changent.".to_string())
                });
            }
        }
    };
    view! {
        <section class="per-section" aria-labelledby=format!("{prefixe}-titre")>
            <h2 id=format!("{prefixe}-titre") class="vs-section-titre">{if cible.is_some() { "Modifier l'activité" } else { "Nouvelle activité" }}</h2>
            <form class="per-formulaire" on:submit=envoyer novalidate>
                {cible.is_none().then(|| view! { <ChampTexte id="per-code" libelle="Code (minuscules, chiffres, _)" valeur=code requis=true/> })}
                <ChampTexte id=format!("{prefixe}-libelle") libelle="Libellé" valeur=libelle requis=true/>
                {cible.is_none().then(|| view! { <Selection id="per-nature" libelle="Nature" valeur=nature options=options(&NATURES)/> })}
                <ChampTexte id=format!("{prefixe}-places") libelle="Places (vide : illimité)" valeur=places genre="number"/>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">"Jours"</legend>
                    <div class="per-jours">
                        {JOURS.iter().map(|(n, l)| {
                            let prefixe = prefixe.clone();
                            let n = *n;
                            let coche = RwSignal::new(jours.get_untracked().contains(&n));
                            Effect::new(move |_| {
                                let c = coche.get();
                                jours.update(|v| {
                                    v.retain(|x| *x != n);
                                    if c { v.push(n); }
                                });
                            });
                            view! { <Case id=format!("{prefixe}-jour-{n}") libelle=*l coche=coche/> }
                        }).collect_view()}
                    </div>
                </fieldset>
                <ChampTexte id=format!("{prefixe}-debut") libelle="Début (HH:MM)" valeur=debut requis=true/>
                <ChampTexte id=format!("{prefixe}-fin") libelle="Fin (HH:MM)" valeur=fin requis=true/>
                <ChampTexte id=format!("{prefixe}-du") libelle="Du" valeur=du genre="date" requis=true/>
                <ChampTexte id=format!("{prefixe}-au") libelle="Au" valeur=au genre="date" requis=true/>
                <ChampTexte id=format!("{prefixe}-tarif") libelle="Tarif en euros (vide : gratuit)" valeur=tarif inputmode="decimal"/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <div><Bouton soumettre=true en_cours=ecriture.en_cours>{if cible.is_some() { "Enregistrer" } else { "Créer l'activité" }}</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn Detail(id: Uuid, gerer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let activite = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let l = session::client().periscolaire_activites().await?;
            Ok::<_, ent_web_api::ApiError>(l.into_iter().find(|a| a.id == id))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match activite.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'activité…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activite.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Activité introuvable"/> }.into_any(),
            Some(Ok(Some(a))) => view! {
                <h2 class="vs-section-titre">{format!("Activité : {}", a.libelle)}</h2>
                <regles::ReglesActivite a=a.clone() gerer=gerer version=version/>
                {gerer.then(|| view! { <places::PlacesReservees activite=a.id ecriture=ecriture version=version/> })}
                <Inscriptions a=a.clone() gerer=gerer version=version ecriture=ecriture/>
                {matches!(a.nature.as_str(), "etude" | "garderie").then(|| view! {
                    <soir::Grille activite=a.clone() gerer=gerer version=version ecriture=ecriture/>
                })}
                <Seances a=a gerer=gerer version=version ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

#[component]
fn Inscriptions(
    a: ActiviteDto,
    gerer: bool,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = a.id;
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let l = session::client().periscolaire_inscriptions(aid).await?;
            let noms = libelles_eleves(l.iter().map(|i| i.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((trier_inscriptions(l), noms))
        }
    });
    let choix = RwSignal::new(None::<(Uuid, String)>);
    let autorisee = RwSignal::new(false);
    let motif = RwSignal::new("famille".to_string());
    let decision = RwSignal::new(String::new());
    let inscrire = move |_| {
        if let Some((eleve, nom)) = choix.get_untracked() {
            let aut = autorisee
                .get_untracked()
                .then(|| (aujourdhui().to_string(), "secretariat"));
            ecriture.lancer(async move {
                let r = session::client()
                    .periscolaire_inscrire(aid, eleve, aut)
                    .await?;
                choix.set(None);
                Ok(format!(
                    "{nom} : {}.",
                    libelle_etat_inscription(&r.etat).to_lowercase()
                ))
            });
        }
    };
    view! {
        <section class="per-section" aria-labelledby="per-inscrits">
            <h3 id="per-inscrits" class="vs-section-titre">"Inscriptions"</h3>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des inscriptions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Aucune inscription"/> }.into_any(),
                Some(Ok((l, noms))) => view! {
                    {gerer.then(|| view! {
                        <Selection id="per-motif" libelle="Motif d'un retrait" valeur=motif options=options(&MOTIFS_RETRAIT)/>
                        {move || (motif.get() == "exclusion").then(|| view! {
                            <ChampTexte id="per-decision" libelle="Décision écrite, envoyée à la famille" valeur=decision/>
                        })}
                    })}
                    <ul class="per-liste">
                        {l.into_iter().map(|i| {
                            let nom = nom_eleve(&noms, i.eleve_id);
                            view! { <LigneInscription i=i nom=nom gerer=gerer motif=motif decision=decision ecriture=ecriture/> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {(gerer && a.etat == "ouverte").then(|| view! {
                <h4>"Inscrire un élève"</h4>
                <RechercheEleve
                    id="per-recherche"
                    libelle="Rechercher un élève"
                    action="Inscrire"
                    on_choisir=Callback::new(move |c| choix.set(Some(c)))
                />
                {move || choix.get().map(|(_, nom)| view! {
                    <p>{format!("Élève choisi : {nom}")}</p>
                    <Case id="per-autorisee" libelle="Autorisation d'un responsable légal reçue" coche=autorisee/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(inscrire)>"Inscrire"</Bouton>
                })}
            })}
        </section>
    }
}

#[component]
fn LigneInscription(
    i: InscriptionDto,
    nom: String,
    gerer: bool,
    motif: RwSignal<String>,
    decision: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = i.id;
    let actif = i.etat != "retire";
    let rang = i
        .rang_attente
        .map(|r| format!(" (rang {r})"))
        .unwrap_or_default();
    let (n1, n2) = (nom.clone(), nom.clone());
    let (n3, n4) = (nom.clone(), nom.clone());
    view! {
        <li class="per-ligne">
            <strong>{nom}</strong>
            <Badge libelle=format!("{}{rang}", libelle_etat_inscription(&i.etat)) ton=ton_etat_inscription(&i.etat)/>
            {(gerer && i.etat == "attente_autorisation").then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("Autorisation reçue : {n1}")
                    on_click=Callback::new(move |_| {
                        let n = n1.clone();
                        ecriture.lancer(async move {
                            session::client().periscolaire_autoriser(id, &aujourdhui().to_string(), "secretariat").await?;
                            Ok(format!("{n} : autorisation enregistrée."))
                        });
                    })
                >
                    "Autorisation reçue"
                </Bouton>
            })}
            {(gerer && i.etat == "attente").then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("Donner une place réservée : {n3}")
                    on_click=Callback::new(move |_| {
                        let n = n3.clone();
                        ecriture.lancer(async move {
                            session::client().periscolaire_place_reservee(id).await?;
                            Ok(format!("{n} : place réservée attribuée."))
                        });
                    })
                >
                    "Place réservée"
                </Bouton>
            })}
            {(gerer && i.etat == "proposee").then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("La famille prend la place : {n4}")
                    on_click=Callback::new(move |_| {
                        let n = n4.clone();
                        ecriture.lancer(async move {
                            session::client().periscolaire_accepter_place(id).await?;
                            Ok(format!("{n} : inscrit."))
                        });
                    })
                >
                    "La famille prend la place"
                </Bouton>
            })}
            {(gerer && actif).then(|| view! {
                <Bouton
                    variante=Variante::Danger
                    taille=Taille::Compacte
                    libelle_accessible=format!("Retirer : {n2}")
                    on_click=Callback::new(move |_| {
                        let (n, m) = (n2.clone(), motif.get_untracked());
                        ecriture.lancer(async move {
                            let d = (m == "exclusion").then(|| decision.get_untracked());
                            let r = session::client().periscolaire_retirer(id, &m, d).await?;
                            Ok(if r.promue.is_empty() {
                                format!("{n} retiré.")
                            } else {
                                format!("{n} retiré ; le premier de la liste d'attente prend la place (pensez à le prévenir).")
                            })
                        });
                    })
                >
                    "Retirer"
                </Bouton>
            })}
        </li>
    }
}

#[component]
fn Seances(
    a: ActiviteDto,
    gerer: bool,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let aid = a.id;
    let seances = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().periscolaire_seances(aid).await }
    });
    let appel = RwSignal::new(None::<Uuid>);
    let motif = RwSignal::new("autre".to_string());
    let en_assiduite = matches!(a.nature.as_str(), "etude" | "accompagnement");
    let (du, au) = (a.du, a.au.min(a.du + chrono::Duration::days(399)));
    let generer = move |_| {
        ecriture.lancer(async move {
            let l = session::client()
                .periscolaire_generer_seances(aid, &du.to_string(), &au.to_string())
                .await?;
            Ok(format!("{} séances au calendrier.", l.len()))
        });
    };
    view! {
        <section class="per-section" aria-labelledby="per-seances">
            <h3 id="per-seances" class="vs-section-titre">"Séances et appel"</h3>
            {gerer.then(|| view! {
                <div class="per-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(generer)>
                        "Générer les séances (hors vacances)"
                    </Bouton>
                </div>
                <Selection id="per-motif-seance" libelle="Motif d'une annulation" valeur=motif options=options(&MOTIFS_SEANCE)/>
            })}
            {move || match seances.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des séances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| seances.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune séance" message="Générez les séances de la période."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="per-liste">
                        {l.into_iter().map(|s| view! { <LigneSeance s=s motif=motif appel=appel ecriture=ecriture gerer=gerer en_assiduite=en_assiduite/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || appel.get().map(|sid| view! { <Appel seance=sid ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn LigneSeance(
    s: SeanceDto,
    motif: RwSignal<String>,
    appel: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
    gerer: bool,
    en_assiduite: bool,
) -> impl IntoView {
    let id = s.id;
    let assiduite_possible =
        en_assiduite && s.etat != "annulee" && soir::ouvrable_en_assiduite(s.jour, aujourdhui());
    let jour = s.jour.format("%d/%m/%Y").to_string();
    let (j1, j2) = (jour.clone(), jour.clone());
    let passee = s.jour <= aujourdhui();
    let (tenue, prevue, annulee) = (s.etat == "tenue", s.etat == "prevue", s.etat == "annulee");
    let a_venir = prevue && s.jour >= aujourdhui();
    let suppleant = s.suppleant_agent_id;
    let s_jour = s.jour;
    view! {
        <li class="per-ligne">
            <strong>{jour}</strong>
            <span>{libelle_etat_seance(&s)}</span>
            {(!annulee && passee).then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("Appel du {j1}")
                    on_click=Callback::new(move |_| appel.set(Some(id)))
                >
                    {if tenue { "Voir ou corriger l'appel" } else { "Faire l'appel" }}
                </Bouton>
            })}
            {prevue.then(|| view! {
                <Bouton
                    variante=Variante::Discret
                    taille=Taille::Compacte
                    libelle_accessible=format!("Annuler la séance du {j2}")
                    on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        ecriture.lancer(async move {
                            session::client().periscolaire_annuler_seance(id, &m).await?;
                            Ok("Séance annulée.".to_string())
                        });
                    })
                >
                    "Annuler la séance"
                </Bouton>
            })}
            {assiduite_possible.then(|| view! { <soir::AppelAssiduite seance=id ecriture=ecriture/> })}
            {a_venir.then(|| view! { <soir::Exception seance=id ecriture=ecriture/> })}
            {(gerer && a_venir).then(|| view! { <Suppleant seance=id courant=suppleant ecriture=ecriture/> })}
            {(!annulee && s_jour >= aujourdhui()).then(|| view! { <Encadrement seance=id gerer=gerer ecriture=ecriture/> })}
        </li>
    }
}

/// Capacité de sécurité (R-PS34) : affichée seulement quand l'activité en déclare une ; au-delà, l'appel est refusé
/// tant qu'un encadrant n'est pas ajouté ou qu'une dérogation n'est pas motivée.
#[component]
fn Encadrement(seance: Uuid, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let etat = LocalResource::new(move || async move {
        session::client().periscolaire_encadrement(seance).await
    });
    view! {
        {move || match etat.get() {
            Some(Ok(e)) if e.limite => view! { <DetailEncadrement seance=seance etat=e gerer=gerer ecriture=ecriture/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn DetailEncadrement(
    seance: Uuid,
    etat: EncadrementDto,
    gerer: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let agents = LocalResource::new(|| async { session::client().agents_pour_encadrement().await });
    let choix = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let resume = format!(
        "{} attendu(s), {} encadrant(s), {} requis.",
        etat.attendus, etat.encadrants, etat.requis
    );
    let renforts = etat.renfort_agent_ids.clone();
    let insuffisant = !etat.suffisant;
    view! {
        <div class="per-encadrement">
            <span role="status">{resume}</span>
            {insuffisant.then(|| view! { <strong>"Encadrement insuffisant : l'appel est bloqué."</strong> })}
            {etat.derogation_motif.map(|m| view! { <span class="texte-attenue">{format!("Dérogation : {m}")}</span> })}
            {move || agents.get().and_then(Result::ok).map(|l| {
                let actifs: Vec<_> = l.into_iter().filter(|a| a.etat == "actif").collect();
                let noms: Vec<(Uuid, String)> = renforts.iter().map(|id| {
                    (*id, actifs.iter().find(|a| a.agent_id == *id).map(|a| a.nom_affiche.clone()).unwrap_or_else(|| "Agent".to_string()))
                }).collect();
                let mut opts = vec![(String::new(), "Choisir un renfort".to_string())];
                opts.extend(actifs.iter().filter(|a| !renforts.contains(&a.agent_id)).map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())));
                view! {
                    <ul class="per-liste">
                        {noms.into_iter().map(|(agent, nom)| view! {
                            <li class="per-ligne">
                                <span>{format!("Renfort : {nom}")}</span>
                                <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=format!("Retirer le renfort {nom}")
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().periscolaire_renfort(seance, agent, true).await?;
                                            Ok("Renfort retiré.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                            </li>
                        }).collect_view()}
                    </ul>
                    <Selection id=format!("per-renfort-{seance}") libelle="Second encadrant" valeur=choix options=opts/>
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let Ok(agent) = Uuid::parse_str(&choix.get_untracked()) else { return };
                            ecriture.lancer(async move {
                                session::client().periscolaire_renfort(seance, agent, false).await?;
                                Ok("Renfort ajouté.".to_string())
                            });
                        })>"Ajouter"</Bouton>
                }
            })}
            {(gerer && insuffisant).then(|| view! {
                <ChampTexte id=format!("per-derogation-{seance}") libelle="Motif de la dérogation" valeur=motif/>
                <Bouton variante=Variante::Discret taille=Taille::Compacte
                    on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        ecriture.lancer(async move {
                            session::client().periscolaire_derogation_capacite(seance, &m).await?;
                            Ok("Dérogation enregistrée.".to_string())
                        });
                    })>"Accorder la dérogation"</Bouton>
            })}
        </div>
    }
}

/// Appel d'une séance : un statut par inscrit ; les inscrits non cités seraient absents côté serveur, l'écran les
/// envoie tous.
#[component]
fn Appel(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let appel = c.periscolaire_lire_appel(seance).await?;
        // La liste proposée par le serveur (grille du jour et exceptions), complétée de l'appel déjà fait.
        let attendus = c.periscolaire_attendus(seance).await?;
        let annonces: Vec<(Uuid, String)> = attendus
            .iter()
            .filter_map(|a| a.annonce.clone().map(|t| (a.eleve_id, t)))
            .collect();
        let mut inscrits: Vec<Uuid> = attendus.iter().map(|a| a.eleve_id).collect();
        for p in &appel.presences {
            if !inscrits.contains(&p.eleve_id) {
                inscrits.push(p.eleve_id);
            }
        }
        let noms = libelles_eleves(inscrits.clone()).await;
        Ok::<_, ent_web_api::ApiError>((appel, inscrits, noms, annonces))
    });
    view! {
        <section class="per-section" aria-labelledby="per-appel">
            <h4 id="per-appel">"Appel"</h4>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'appel…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((_, inscrits, _, _))) if inscrits.is_empty() => view! { <EtatVide titre="Aucun inscrit" message="Aucun élève n'est attendu à cette séance."/> }.into_any(),
                Some(Ok((appel, inscrits, noms, annonces))) => {
                    let lignes: Vec<(Uuid, String, RwSignal<String>)> = inscrits.into_iter().map(|e| {
                        let deja = appel.presences.iter().find(|p| p.eleve_id == e).map(|p| p.statut.clone());
                        (e, nom_eleve(&noms, e), RwSignal::new(deja.unwrap_or_else(|| "present".to_string())))
                    }).collect();
                    let pour_envoi = lignes.clone();
                    let enregistrer = move |_| {
                        let l: Vec<(Uuid, String)> = pour_envoi.iter().map(|(e, _, s)| (*e, s.get_untracked())).collect();
                        ecriture.lancer(async move {
                            let r: Vec<(Uuid, &str)> = l.iter().map(|(e, s)| (*e, s.as_str())).collect();
                            session::client().periscolaire_faire_appel(seance, &r).await?;
                            Ok("Appel enregistré.".to_string())
                        });
                    };
                    view! {
                        {lignes.into_iter().map(|(e, nom, st)| view! {
                            {annonces.iter().find(|(x, _)| *x == e).map(|(_, t)| view! { <p class="ui-message" role="status"><strong>{format!("{nom} : {t}")}</strong></p> })}
                            <RemiseEleve seance=seance eleve=e nom=nom.clone() ecriture=ecriture/>
                            <GroupeChoix
                                nom=format!("per-appel-{e}")
                                legende=nom
                                valeur=st
                                options=vec![
                                    ("present".to_string(), libelle_statut_presence("present").to_string()),
                                    ("absent".to_string(), libelle_statut_presence("absent").to_string()),
                                    ("excuse".to_string(), libelle_statut_presence("excuse").to_string()),
                                ]
                            />
                        }).collect_view()}
                        <div class="per-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>
                                "Enregistrer l'appel"
                            </Bouton>
                        </div>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Remise en fin d'activité : le serveur ne propose que les personnes habilitées aujourd'hui (titulaires, personnes
/// autorisées à récupérer, aucune interdiction) et refuse toute autre ; l'écran ne contourne rien.
#[component]
fn RemiseEleve(seance: Uuid, eleve: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    let titre = nom.clone();
    view! {
        <div class="per-remise">
            <Bouton
                variante=Variante::Discret
                taille=Taille::Compacte
                libelle_accessible=format!("Remise de {titre}")
                on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))
            >
                {format!("Remise : {nom}")}
            </Bouton>
            {move || ouverte.get().then(|| view! { <ChoixRemise seance=seance eleve=eleve ecriture=ecriture/> })}
            <div class="per-actions" role="group" aria-label=format!("Départ de {nom}")>
                {[("seul", "Parti seul"), ("car", "Parti en car"), ("internat", "Rentré à l'internat")].into_iter().map(|(mode, libelle)| view! {
                    <Bouton
                        variante=Variante::Discret
                        taille=Taille::Compacte
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().periscolaire_depart(seance, eleve, mode).await?;
                                Ok("Départ marqué.".to_string())
                            });
                        })
                    >{libelle}</Bouton>
                }).collect_view()}
            </div>
        </div>
    }
}

#[component]
fn ChoixRemise(seance: Uuid, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .periscolaire_habilitees(seance, eleve)
            .await
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des personnes habilitées…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="texte-attenue" role="status">
                    "Personne n'est habilité à reprendre l'enfant aujourd'hui (aucune personne autorisée, ou interdiction en vigueur). Prévenez la direction."
                </p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="per-liste">
                    {l.into_iter().map(|p| {
                        let (pid, nom) = (p.personne_id, format!("{} {}", p.prenom.clone().unwrap_or_default(), p.nom).trim().to_string());
                        let n2 = nom.clone();
                        view! {
                            <li class="per-ligne">
                                <span>{format!("{nom} ({})", p.relation)}</span>
                                <Bouton
                                    variante=Variante::Secondaire
                                    taille=Taille::Compacte
                                    libelle_accessible=format!("Remettre l'enfant à {n2}")
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().periscolaire_remettre(seance, eleve, pid).await?;
                                            Ok("Remise enregistrée.".to_string())
                                        });
                                    })
                                >
                                    "Remettre"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// Choix du suppléant d'une séance à venir (socle 15 : annuaire des agents). Le responsable d'origine est conservé ;
/// le suppléant ne fait que l'appel et la remise de cette séance.
#[component]
fn Suppleant(seance: Uuid, courant: Option<Uuid>, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let choix = RwSignal::new(courant.map(|c| c.to_string()).unwrap_or_default());
    view! {
        <div class="per-suppleant">
            <Bouton
                variante=Variante::Discret
                taille=Taille::Compacte
                libelle_accessible="Choisir le suppléant de cette séance"
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))
            >
                {if courant.is_some() { "Suppléant posé : modifier" } else { "Poser un suppléant" }}
            </Bouton>
            {move || ouvert.get().then(|| view! { <ChoixSuppleant seance=seance choix=choix ecriture=ecriture/> })}
        </div>
    }
}

#[component]
fn ChoixSuppleant(seance: Uuid, choix: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let agents = LocalResource::new(|| async { session::client().agents_pour_encadrement().await });
    view! {
        {move || match agents.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des agents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut opts = vec![(String::new(), "Aucun suppléant".to_string())];
                opts.extend(l.iter().filter(|a| a.etat == "actif").map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())));
                view! {
                    <Selection id=format!("per-suppleant-{seance}") libelle="Suppléant" valeur=choix options=opts/>
                    <Bouton
                        variante=Variante::Secondaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let agent = Uuid::parse_str(&choix.get_untracked()).ok();
                            ecriture.lancer(async move {
                                session::client().periscolaire_poser_suppleant(seance, agent).await?;
                                Ok(if agent.is_some() { "Suppléant posé." } else { "Suppléance retirée." }.to_string())
                            });
                        })
                    >
                        "Enregistrer"
                    </Bouton>
                }.into_any()
            }
        }}
    }
}
