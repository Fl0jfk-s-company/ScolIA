//! Association sportive côté personnel (socle 43, lot PS4) : `/web/association-sportive`. Cotisation, adhésions,
//! équipes et créneaux, rencontres, convocations, présences et résultats. Le serveur est l'autorité.

pub mod famille;
pub mod modele;

use ent_types::association_sportive::{
    AccesAsDto, AdhesionAsDto, ConvocationAsDto, EquipeAsDto, RencontreAsDto,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::json;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete};
use modele::*;

fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn heure(h: chrono::NaiveTime) -> String {
    h.format("%H:%M").to_string()
}

/// « 14:30 » en heure transmise au serveur ; vide : absente.
fn heure_saisie(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| format!("{t}:00"))
}

#[component]
pub fn PageAssociationSportive() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    let acces = LocalResource::new(|| async { session::client().as_acces().await });
    view! {
        <Title text="Association sportive"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Association sportive".to_string()
            sous_titre="Adhésions, équipes, rencontres UNSS et convocations.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => match acces.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| acces.refetch())/> }.into_any(),
                Some(Ok(a)) if !a.gestion && !a.lecture && !a.encadrant => {
                    view! { <AccesRefuse message="Vous n'encadrez aucune équipe de l'association sportive."/> }.into_any()
                }
                Some(Ok(a)) => view! { <Corps acces=a/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Corps(acces: AccesAsDto) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let gestion = acces.gestion;
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Cotisation gestion=gestion version=version ecriture=ecriture/>
        <Adhesions gestion=gestion version=version ecriture=ecriture/>
        <Equipes gestion=gestion version=version ecriture=ecriture/>
        <Rencontres version=version ecriture=ecriture/>
    }
}

#[component]
fn Cotisation(gestion: bool, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let saison = LocalResource::new(move || {
        version.track();
        async { session::client().as_saison().await }
    });
    let montant = RwSignal::new(String::new());
    let deux = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(s)) = saison.get() {
            deux.set(s.deux_titulaires);
        }
    });
    view! {
        <section class="per-section" aria-labelledby="as-cotisation">
            <h2 id="as-cotisation" class="vs-section-titre">"Cotisation"</h2>
            {move || match saison.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| saison.refetch())/> }.into_any(),
                Some(Ok(s)) => view! {
                    <p>{format!("Saison {}-{} : {}. L'encaissement se fait dans les finances.", s.saison, s.saison + 1, euros(s.tarif_centimes))}</p>
                }.into_any(),
            }}
            {gestion.then(|| view! {
                <ChampTexte id="as-montant" libelle="Nouveau montant en euros (vide : aucun)" valeur=montant inputmode="decimal"/>
                <Bouton
                    variante=Variante::Secondaire
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| match centimes(&montant.get_untracked()) {
                        Err(m) => ecriture.erreur.set(Some(m.to_string())),
                        Ok(c) => ecriture.lancer(async move {
                            session::client().as_fixer_cotisation(c).await?;
                            Ok("Cotisation enregistrée.".to_string())
                        }),
                    })
                >
                    "Enregistrer la cotisation"
                </Bouton>
                <Case id="as-deux-titulaires" libelle="Exiger l'accord des deux titulaires de l'autorité parentale" coche=deux/>
                <p class="texte-attenue">"Sinon un seul suffit. Un titulaire dont les droits sont suspendus n'est ni attendu ni accepté. Pour une autorisation papier, ne l'enregistrez qu'une fois les signatures exigées reçues."</p>
                <Bouton
                    variante=Variante::Secondaire
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        let d = deux.get_untracked();
                        ecriture.lancer(async move {
                            session::client().as_fixer_reglage(d).await?;
                            Ok("Règle d'autorisation enregistrée.".to_string())
                        })
                    })
                >
                    "Enregistrer la règle d'autorisation"
                </Bouton>
            })}
        </section>
    }
}

#[component]
fn Adhesions(gestion: bool, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.track();
        async { session::client().as_adhesions().await }
    });
    view! {
        <section class="per-section" aria-labelledby="as-adhesions">
            <h2 id="as-adhesions" class="vs-section-titre">"Adhésions"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des adhésions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune adhésion" message="Aucun élève n'a adhéré cette saison."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="per-liste">
                        {l.into_iter().map(|a| view! { <LigneAdhesion a=a gestion=gestion ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {gestion.then(|| view! {
                <RechercheEleve
                    id="as-nouvel-adherent"
                    libelle="Ajouter un adhérent (autorisation à recevoir)"
                    on_choisir=Callback::new(move |(eleve, _): (Uuid, String)| {
                        ecriture.lancer(async move {
                            session::client().as_adherer(eleve, None).await?;
                            Ok("Adhésion créée, autorisation attendue.".to_string())
                        });
                    })
                />
            })}
        </section>
    }
}

#[component]
fn LigneAdhesion(a: AdhesionAsDto, gestion: bool, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let (libelle, ton) = libelle_adhesion(&a.etat);
    let attente = a.etat == "attente_autorisation";
    let nom = a.eleve_libelle.clone();
    let pour_autoriser = format!("Autorisation reçue au secrétariat : {nom}");
    let pour_retirer = format!("Retirer l'adhésion : {nom}");
    let retirer = RwSignal::new(false);
    let titre_retrait = pour_retirer.clone();
    view! {
        <li class="per-ligne">
            <strong>{nom}</strong>
            <Badge libelle=libelle.to_string() ton=ton/>
            <span class="texte-attenue">{format!("Cotisation : {}", euros(a.tarif_centimes))}</span>
            {gestion.then(|| view! {
                {attente.then(|| view! {
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        libelle_accessible=pour_autoriser.clone()
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let jour = aujourdhui().to_string();
                            ecriture.lancer(async move {
                                session::client().as_autoriser(id, &jour, "secretariat").await?;
                                Ok("Autorisation enregistrée.".to_string())
                            });
                        })
                    >
                        "Autorisation reçue"
                    </Bouton>
                })}
                <Bouton
                    variante=Variante::Discret
                    taille=Taille::Compacte
                    libelle_accessible=pour_retirer.clone()
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| retirer.set(true))
                >
                    "Retirer"
                </Bouton>
                <Confirmation
                    ouvert=retirer
                    id=format!("as-retrait-{id}")
                    titre=titre_retrait.clone()
                    message="L'élève quitte ses équipes et ses convocations à venir sont annulées."
                    libelle_confirmer="Retirer l'adhésion"
                    danger=true
                    on_confirmer=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().as_retirer_adhesion(id).await?;
                            Ok("Adhésion retirée.".to_string())
                        });
                    })
                />
            })}
        </li>
    }
}

#[component]
fn Equipes(gestion: bool, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.track();
        async { session::client().as_equipes().await }
    });
    let ouverte = RwSignal::new(None::<Uuid>);
    view! {
        <section class="per-section" aria-labelledby="as-equipes">
            <h2 id="as-equipes" class="vs-section-titre">"Équipes"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des équipes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune équipe" message="Aucune équipe n'est créée cette saison."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="per-liste">
                        {l.into_iter().map(|e| view! { <CarteEquipe e=e ouverte=ouverte version=version ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {gestion.then(|| view! { <FormulaireEquipe ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn FormulaireEquipe(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let sport = RwSignal::new(String::new());
    let categorie = RwSignal::new("mixte".to_string());
    let encadrant = RwSignal::new(String::new());
    let agents = LocalResource::new(|| async { session::client().agents_pour_encadrement().await });
    view! {
        <h3>"Nouvelle équipe"</h3>
        <ChampTexte id="as-code" libelle="Code (minuscules, chiffres, _)" valeur=code requis=true/>
        <ChampTexte id="as-libelle" libelle="Nom de l'équipe" valeur=libelle requis=true/>
        <ChampTexte id="as-sport" libelle="Sport" valeur=sport requis=true/>
        <Selection id="as-categorie" libelle="Catégorie" valeur=categorie options=options(&CATEGORIES)/>
        {move || match agents.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des agents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut opts = vec![(String::new(), "Aucun encadrant".to_string())];
                opts.extend(l.iter().filter(|a| a.etat == "actif").map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())));
                view! { <Selection id="as-encadrant" libelle="Professeur encadrant" valeur=encadrant options=opts/> }.into_any()
            }
        }}
        <Bouton
            variante=Variante::Primaire
            en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                let corps = json!({
                    "code": code.get_untracked(),
                    "libelle": libelle.get_untracked(),
                    "sport": sport.get_untracked(),
                    "categorie": categorie.get_untracked(),
                    "encadrant_agent_id": Uuid::parse_str(&encadrant.get_untracked()).ok(),
                });
                ecriture.lancer(async move {
                    session::client().as_creer_equipe(corps).await?;
                    Ok("Équipe créée.".to_string())
                });
            })
        >
            "Créer l'équipe"
        </Bouton>
    }
}

#[component]
fn CarteEquipe(
    e: EquipeAsDto,
    ouverte: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let modifiable = e.modifiable;
    let pour_voir = format!(
        "Composer l'équipe et préparer une rencontre : {}",
        e.libelle
    );
    let infos = format!(
        "{} · {} · {} membre(s)",
        e.sport,
        libelle_categorie(&e.categorie),
        e.membres
    );
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{e.libelle.clone()}</strong>
                <span class="texte-attenue">{infos}</span>
            </div>
            <ul>
                {e.creneaux.into_iter().map(|c| {
                    let texte = format!("{} {}–{}, {}", jour_semaine(c.jour_semaine), heure(c.heure_debut), heure(c.heure_fin), c.lieu);
                    let pour_retirer = format!("Retirer le créneau : {texte}");
                    let creneau = c.id;
                    view! {
                        <li>
                            {texte}
                            {modifiable.then(|| view! {
                                <Bouton
                                    variante=Variante::Discret
                                    taille=Taille::Compacte
                                    libelle_accessible=pour_retirer.clone()
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().as_retirer_creneau(creneau).await?;
                                            Ok("Créneau retiré.".to_string())
                                        });
                                    })
                                >
                                    "Retirer"
                                </Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {modifiable.then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=pour_voir.clone()
                    on_click=Callback::new(move |_| ouverte.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))
                >
                    "Composer et préparer"
                </Bouton>
            })}
            {move || (ouverte.get() == Some(id)).then(|| view! { <Composition equipe=id version=version ecriture=ecriture/> })}
        </li>
    }
}

fn jour_semaine(j: i16) -> &'static str {
    [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ]
    .get((j.clamp(1, 7) - 1) as usize)
    .copied()
    .unwrap_or("lundi")
}

#[component]
fn Composition(equipe: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let membres = LocalResource::new(move || {
        version.track();
        async move { session::client().as_membres(equipe).await }
    });
    let adherents = LocalResource::new(move || {
        version.track();
        async { session::client().as_adhesions().await }
    });
    let choix = RwSignal::new(String::new());
    let (jour, debut, fin, lieu) = (
        RwSignal::new("3".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let genre = RwSignal::new("competition".to_string());
    let cadre = RwSignal::new("unss".to_string());
    let niveau = RwSignal::new(String::new());
    let (titre, endroit, date, rdv, retour) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let jours: Vec<(String, String)> = (1..=7)
        .map(|j| (j.to_string(), jour_semaine(j).to_string()))
        .collect();
    view! {
        <h3>"Membres"</h3>
        {move || match membres.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des membres…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="per-liste">
                    {l.into_iter().map(|m| {
                        let membre = m.id;
                        let pour_retirer = format!("Retirer de l'équipe : {}", m.eleve_libelle);
                        view! {
                            <li class="per-ligne">
                                <span>{m.eleve_libelle}</span>
                                <Bouton
                                    variante=Variante::Discret
                                    taille=Taille::Compacte
                                    libelle_accessible=pour_retirer
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().as_retirer_membre(membre).await?;
                                            Ok("Membre retiré.".to_string())
                                        });
                                    })
                                >
                                    "Retirer"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || match adherents.get() {
            Some(Ok(l)) => {
                let mut opts = vec![(String::new(), "Choisir un adhérent".to_string())];
                opts.extend(l.into_iter().map(|a| (a.eleve_id.to_string(), a.eleve_libelle)));
                view! { <Selection id=format!("as-membre-{equipe}") libelle="Ajouter un adhérent" valeur=choix options=opts/> }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| adherents.refetch())/> }.into_any(),
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
        }}
        <Bouton
            variante=Variante::Secondaire
            en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                let Ok(eleve) = Uuid::parse_str(&choix.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().as_ajouter_membre(equipe, eleve).await?;
                    Ok("Membre ajouté.".to_string())
                });
            })
        >
            "Ajouter à l'équipe"
        </Bouton>
        <h3>"Nouveau créneau"</h3>
        <Selection id=format!("as-jour-{equipe}") libelle="Jour" valeur=jour options=jours/>
        <ChampTexte id=format!("as-debut-{equipe}") libelle="Début" valeur=debut genre="time"/>
        <ChampTexte id=format!("as-fin-{equipe}") libelle="Fin" valeur=fin genre="time"/>
        <ChampTexte id=format!("as-lieu-{equipe}") libelle="Lieu" valeur=lieu/>
        <Bouton
            variante=Variante::Secondaire
            en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                let corps = json!({
                    "jour_semaine": jour.get_untracked().parse::<i16>().unwrap_or(0),
                    "heure_debut": heure_saisie(&debut.get_untracked()),
                    "heure_fin": heure_saisie(&fin.get_untracked()),
                    "lieu": lieu.get_untracked(),
                });
                ecriture.lancer(async move {
                    session::client().as_ajouter_creneau(equipe, corps).await?;
                    Ok("Créneau ajouté.".to_string())
                });
            })
        >
            "Ajouter le créneau"
        </Bouton>
        <h3>"Nouvelle rencontre"</h3>
        <Selection id=format!("as-genre-{equipe}") libelle="Type" valeur=genre options=options(&GENRES)/>
        <Selection id=format!("as-cadre-{equipe}") libelle="Cadre" valeur=cadre options=options(&CADRES)/>
        <Selection id=format!("as-niveau-{equipe}") libelle="Niveau" valeur=niveau options=options(&NIVEAUX)/>
        <ChampTexte id=format!("as-titre-{equipe}") libelle="Intitulé" valeur=titre/>
        <ChampTexte id=format!("as-endroit-{equipe}") libelle="Lieu de rendez-vous" valeur=endroit/>
        <ChampTexte id=format!("as-date-{equipe}") libelle="Date" valeur=date genre="date"/>
        <ChampTexte id=format!("as-rdv-{equipe}") libelle="Heure du rendez-vous" valeur=rdv genre="time"/>
        <ChampTexte id=format!("as-retour-{equipe}") libelle="Heure de retour (facultative)" valeur=retour genre="time"/>
        <Bouton
            variante=Variante::Primaire
            en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| {
                let n = niveau.get_untracked();
                let corps = json!({
                    "genre": genre.get_untracked(),
                    "cadre": cadre.get_untracked(),
                    "niveau": (!n.is_empty()).then_some(n),
                    "libelle": titre.get_untracked(),
                    "lieu": endroit.get_untracked(),
                    "jour": date.get_untracked(),
                    "heure_rdv": heure_saisie(&rdv.get_untracked()),
                    "heure_retour": heure_saisie(&retour.get_untracked()),
                });
                ecriture.lancer(async move {
                    session::client().as_creer_rencontre(equipe, corps).await?;
                    Ok("Rencontre créée. Convoquez les élèves depuis la liste des rencontres.".to_string())
                });
            })
        >
            "Créer la rencontre"
        </Bouton>
    }
}

#[component]
fn Rencontres(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.track();
        async { session::client().as_rencontres().await }
    });
    let equipes = LocalResource::new(move || {
        version.track();
        async { session::client().as_equipes().await }
    });
    let ouverte = RwSignal::new(None::<Uuid>);
    view! {
        <section class="per-section" aria-labelledby="as-rencontres">
            <h2 id="as-rencontres" class="vs-section-titre">"Rencontres et compétitions"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rencontres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune rencontre" message="Aucune rencontre cette saison."/> }.into_any(),
                Some(Ok(l)) => {
                    let modifiables: Vec<Uuid> = equipes
                        .get()
                        .and_then(Result::ok)
                        .map(|e| e.iter().filter(|x| x.modifiable).map(|x| x.id).collect())
                        .unwrap_or_default();
                    view! {
                        <ul class="per-liste">
                            {l.into_iter().map(|r| {
                                let modifiable = modifiables.contains(&r.equipe_id);
                                view! { <CarteRencontre r=r modifiable=modifiable ouverte=ouverte version=version ecriture=ecriture/> }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn CarteRencontre(
    r: RencontreAsDto,
    modifiable: bool,
    ouverte: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (id, equipe) = (r.id, r.equipe_id);
    let annulee = r.etat == "annulee";
    let saisie = modifiable && !annulee;
    let prevue = r.etat == "prevue";
    let quand = format!(
        "{} à {} · {}",
        date_complete(r.jour),
        heure(r.heure_rdv),
        r.lieu
    );
    let infos = format!(
        "{} · {} · {} convoqué(s)",
        r.equipe_libelle,
        libelle_genre(&r.genre),
        r.convoques
    );
    let resultat = r.resultat.clone().unwrap_or_default();
    let pour_voir = format!("Convocations et résultats : {}", r.libelle);
    let pour_annuler = format!("Annuler : {}", r.libelle);
    let classement = r.classement;
    let annuler = RwSignal::new(false);
    let titre_annulation = pour_annuler.clone();
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{r.libelle.clone()}</strong>
                <span class="texte-attenue">{infos}</span>
                {annulee.then(|| view! { <Badge libelle="Annulée".to_string() ton=TonEtat::Mal/> })}
            </div>
            <p>{quand}</p>
            {(!resultat.is_empty()).then(|| view! { <p>{format!("Résultat : {resultat}")}</p> })}
            {classement.map(|c| view! { <p>{format!("Classement : {c}")}</p> })}
            <div class="per-carte__actions">
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=pour_voir
                    on_click=Callback::new(move |_| ouverte.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))
                >
                    "Convocations"
                </Bouton>
                {(modifiable && prevue).then(|| view! {
                    <Bouton
                        variante=Variante::Danger
                        taille=Taille::Compacte
                        libelle_accessible=pour_annuler.clone()
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| annuler.set(true))
                    >
                        "Annuler la rencontre"
                    </Bouton>
                    <Confirmation
                        ouvert=annuler
                        id=format!("as-annulation-{id}")
                        titre=titre_annulation.clone()
                        message="L'annulation est définitive. Les élèves convoqués et leurs familles sont prévenus aussitôt."
                        libelle_confirmer="Annuler la rencontre"
                        libelle_annuler="Garder la rencontre"
                        danger=true
                        on_confirmer=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().as_annuler_rencontre(id).await?;
                                Ok("Rencontre annulée, les familles sont prévenues.".to_string())
                            });
                        })
                    />
                })}
            </div>
            {move || (ouverte.get() == Some(id)).then(|| view! {
                <Convocations rencontre=id equipe=equipe modifiable=saisie version=version ecriture=ecriture/>
            })}
        </li>
    }
}

#[component]
fn Convocations(
    rencontre: Uuid,
    equipe: Uuid,
    modifiable: bool,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().as_convocations(rencontre).await }
    });
    let resultat = RwSignal::new(String::new());
    let classement = RwSignal::new(String::new());
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des convocations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun élève convoqué."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="per-liste">
                    {l.into_iter().map(|c| view! { <LigneConvocation c=c rencontre=rencontre modifiable=modifiable ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {modifiable.then(|| view! {
            <Convoquer rencontre=rencontre equipe=equipe version=version ecriture=ecriture/>
            <h4>"Résultat de l'équipe (le jour venu)"</h4>
            <ChampTexte id=format!("as-res-{rencontre}") libelle="Résultat" valeur=resultat/>
            <ChampTexte id=format!("as-cl-{rencontre}") libelle="Classement" valeur=classement inputmode="numeric"/>
            <Bouton
                variante=Variante::Secondaire
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let texte = resultat.get_untracked();
                    let rang = classement.get_untracked().trim().parse::<i16>().ok();
                    ecriture.lancer(async move {
                        session::client().as_resultat(rencontre, &texte, rang).await?;
                        Ok("Résultat enregistré.".to_string())
                    });
                })
            >
                "Enregistrer le résultat"
            </Bouton>
        })}
    }
}

#[component]
fn LigneConvocation(
    c: ConvocationAsDto,
    rencontre: Uuid,
    modifiable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let (id, eleve) = (c.id, c.eleve_id);
    let presence = RwSignal::new(c.presence.clone().unwrap_or_default());
    let performance = RwSignal::new(c.performance.clone().unwrap_or_default());
    let rang = c.rang;
    let aptitude = libelle_aptitude(c.aptitude.as_deref());
    let role = if c.role == "officiel" {
        "Jeune officiel"
    } else {
        "Participant"
    };
    let infos = format!("{role} · {}", libelle_reponse(c.reponse.as_deref()));
    let nom = c.eleve_libelle.clone();
    let pour_retirer = format!("Retirer la convocation : {nom}");
    let pour_saisir = format!("Enregistrer la présence : {nom}");
    view! {
        <li class="per-ligne">
            <strong>{nom}</strong>
            <span class="texte-attenue">{infos}</span>
            {aptitude.map(|(l, t)| view! { <Badge libelle=l.to_string() ton=t/> })}
            {modifiable.then(|| view! {
                <Selection id=format!("as-pres-{id}") libelle="Présence" valeur=presence options=options(&PRESENCES)/>
                <ChampTexte id=format!("as-perf-{id}") libelle="Résultat individuel" valeur=performance/>
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=pour_saisir.clone()
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        let p = presence.get_untracked();
                        if p.is_empty() {
                            ecriture.manque("Indiquez la valeur demandée.");
                            return;
                        }
                        let corps = json!({ "presences": [{ "eleve_id": eleve, "presence": p, "performance": performance.get_untracked(), "rang": rang }] });
                        ecriture.lancer(async move {
                            session::client().as_presences(rencontre, corps).await?;
                            Ok("Présence enregistrée.".to_string())
                        });
                    })
                >
                    "Enregistrer"
                </Bouton>
                <Bouton
                    variante=Variante::Discret
                    taille=Taille::Compacte
                    libelle_accessible=pour_retirer.clone()
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().as_annuler_convocation(id).await?;
                            Ok("Convocation retirée.".to_string())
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
fn Convoquer(
    rencontre: Uuid,
    equipe: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let membres = LocalResource::new(move || {
        version.track();
        async move { session::client().as_membres(equipe).await }
    });
    let refus = RwSignal::new(Vec::<String>::new());
    let convoquer = move |eleves: Vec<(Uuid, &'static str)>| {
        ecriture.lancer(async move {
            let r = session::client().as_convoquer(rencontre, &eleves).await?;
            refus.set(
                r.refus
                    .iter()
                    .map(|x| format!("{} : {}", x.eleve_libelle, libelle_refus(&x.code)))
                    .collect(),
            );
            Ok(format!("{} convocation(s) envoyée(s).", r.convoques))
        });
    };
    view! {
        <h4>"Convoquer"</h4>
        {move || match membres.get() {
            Some(Ok(l)) => {
                let tous: Vec<(Uuid, &'static str)> = l.iter().map(|m| (m.eleve_id, "participant")).collect();
                let tous = StoredValue::new(tous);
                view! {
                    <Bouton
                        variante=Variante::Primaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let t = tous.get_value();
                            if !t.is_empty() {
                                convoquer(t);
                            }
                        })
                    >
                        "Convoquer toute l'équipe"
                    </Bouton>
                    <ul class="per-liste">
                        {l.into_iter().map(|m| {
                            let eleve = m.eleve_id;
                            let pour = format!("Convoquer comme jeune officiel : {}", m.eleve_libelle);
                            let pour_p = format!("Convoquer comme participant : {}", m.eleve_libelle);
                            view! {
                                <li class="per-ligne">
                                    <span>{m.eleve_libelle}</span>
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=pour_p
                                        en_cours=ecriture.en_cours on_click=Callback::new(move |_| convoquer(vec![(eleve, "participant")]))>
                                        "Participant"
                                    </Bouton>
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=pour
                                        en_cours=ecriture.en_cours on_click=Callback::new(move |_| convoquer(vec![(eleve, "officiel")]))>
                                        "Officiel"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
        }}
        <ul aria-live="polite">
            {move || refus.get().into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}
        </ul>
    }
}
