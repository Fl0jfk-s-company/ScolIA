//! `/web/instances` : instances de l'établissement, composition datée, mandats, et campagne d'élection des délégués de classe
//! (socle 46, lots DEM0 et DEM1). Le serveur juge les droits (`instances.lire`, `instances.gerer`, `elections.organiser`,
//! `elections.bureau`) et toutes les règles (quorum, double saisie par deux personnes, calcul des sièges, tirage au sort) ;
//! l'écran déclare, affiche et transmet. La composition ne montre jamais de coordonnées.

use chrono::NaiveDate;
use ent_web_api::{
    libelle_etat_scrutin, libelle_fondement, libelle_qualite, ApiError, CompositionApi,
    InstanceApi, LigneCampagne, MandatApi, PersonneChoixApi, ScrutinApi, ScrutinDetailApi,
    TypeInstance,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_INSTANCES: &str = "/web/instances";
pub const ADRESSE_CAMPAGNE_DELEGUES: &str = "/web/elections/delegues";

/// Date saisie `AAAA-MM-JJ` ; message clair sinon.
pub fn date_saisie(texte: &str) -> Result<NaiveDate, String> {
    texte
        .trim()
        .parse()
        .map_err(|_| "Date attendue au format AAAA-MM-JJ.".to_string())
}

/// Entier positif saisi (nombre de voix, de sièges…).
pub fn entier_saisi(texte: &str, nom: &str) -> Result<i32, String> {
    match texte.trim().parse::<i32>() {
        Ok(n) if n >= 0 => Ok(n),
        _ => Err(format!("{nom} : nombre entier positif ou nul attendu.")),
    }
}

/// Résumé lisible d'un collège : « 3 sièges, 2 pourvus, 1 vacant ».
pub fn texte_college(sieges: u32, pourvus: u32, vacants: u32) -> String {
    let s = |n: u32, un: &str, plus: &str| format!("{n} {}", if n > 1 { plus } else { un });
    format!(
        "{}, {}, {}",
        s(sieges, "siège", "sièges"),
        s(pourvus, "pourvu", "pourvus"),
        s(vacants, "vacant", "vacants")
    )
}

pub fn libelle_etat_instance(etat: &str) -> &'static str {
    match etat {
        "preparation" => "En préparation",
        "active" => "En cours",
        "close" => "Close",
        _ => "État à préciser",
    }
}

/// Ton du badge d'état d'un scrutin.
pub fn ton_scrutin(etat: &str) -> TonEtat {
    match etat {
        "proclame" => TonEtat::Ok,
        "ecart" | "tirage_requis" => TonEtat::Mal,
        "second_tour" | "calcule" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    }
}

/// Un mandat clos ou à échéance dépassée n'est plus « en cours ».
pub fn texte_mandat(m: &MandatApi) -> String {
    let fin = m
        .clos_le
        .map(|d| format!("clos le {d}"))
        .or_else(|| m.au_prevu.map(|d| format!("jusqu'au {d}")))
        .unwrap_or_else(|| "sans fin prévue".to_string());
    format!("depuis le {}, {fin}", m.du)
}

// ───────────────────────────── Tableau des instances ─────────────────────────────

#[component]
pub fn PageInstances() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Instances"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Instances de l'établissement".to_string()
            sous_titre="Conseil d'administration, conseils, commissions : compositions datées et mandats.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! {
                <ul class="jvs-liste">
                    <li><a href=ADRESSE_CAMPAGNE_DELEGUES>"Campagne d'élection des délégués de classe"</a></li>
                    <li><a href=crate::modules::instances_l28::ADRESSE_ELECTIONS>"Élections au conseil d'administration et internes"</a></li>
                    <li><a href=crate::modules::instances_l28::ADRESSE_SEANCES>"Séances et ordres du jour"</a></li>
                    <li><a href=crate::modules::instances_l28::ADRESSE_ACTES>"Délibérations et actes"</a></li>
                    <li><a href=crate::modules::vie_eleves::ADRESSE_VIE_ELEVES>"Projets, formation des délégués et mandats"</a></li>
                    <li><a href=crate::modules::espace_elu::ADRESSE_ANNUAIRE>"Annuaire des élus"</a></li>
                    <li><a href=crate::modules::espace_elu::ADRESSE_ASSOCIATIONS>"Associations de parents d'élèves"</a></li>
                    <li><a href=crate::modules::representants::ADRESSE_REPRESENTANTS>"Représentants des parents"</a></li>
                    <li><a href=crate::modules::representants::ADRESSE_DESIGNATIONS>"Désigner les représentants des classes"</a></li>
                    <li><a href=crate::modules::espace_elu::ADRESSE_CONSERVATION>"Conservation et destruction des élections"</a></li>
                </ul>
                <ListeInstances/>
                <MesMandats/>
            }.into_any(),
        }}
    }
}

#[component]
fn ListeInstances() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        match c.instances_annee_courante().await? {
            None => Ok((None, Vec::new(), Vec::new())),
            Some(a) => {
                let liste = c.instances_liste(a.annee_id).await?;
                let types = c.instances_types().await.unwrap_or_default();
                Ok((Some(a), liste, types))
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="inst-liste">
            <h2 id="inst-liste" class="vs-section-titre">"Instances de l'année"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux instances."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((None, _, _))) => view! { <EtatVide titre="Aucune année courante" message="Ouvrez d'abord une année scolaire."/> }.into_any(),
                Some(Ok((Some(a), l, types))) => view! {
                    <p>{format!("Année scolaire {}", a.libelle)}</p>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucune instance" message="Créez les instances de l'année (conseil d'administration, CVL…)."/> }.into_any()
                    } else {
                        view! { <ul class="jvs-liste">{l.into_iter().map(|i| view! { <LigneInstance i=i types=types.clone()/> }).collect_view()}</ul> }.into_any()
                    }}
                    <crate::modules::instances_dem4::AlertesInstances/>
                    <crate::modules::instances_suite::TableauInstances annee=a.annee_id/>
                    <FormInstance annee=a.annee_id types=types ecriture=ecr/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneInstance(i: InstanceApi, types: Vec<TypeInstance>) -> impl IntoView {
    let type_libelle = i
        .type_code
        .as_ref()
        .and_then(|c| types.iter().find(|t| &t.code == c))
        .map(|t| t.libelle.clone())
        .unwrap_or_else(|| "Instance libre".to_string());
    let ton = if i.etat == "active" {
        TonEtat::Ok
    } else {
        TonEtat::Info
    };
    view! {
        <li class="pile carte">
            <a href=format!("{ADRESSE_INSTANCES}/{}", i.id)>{i.libelle.clone()}</a>
            " "<Badge libelle=libelle_etat_instance(&i.etat) ton=ton/>
            <p>{type_libelle}" · depuis le "{i.du.to_string()}</p>
        </li>
    }
}

#[component]
fn FormInstance(annee: Uuid, types: Vec<TypeInstance>, ecriture: Ecriture) -> impl IntoView {
    let type_code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let mut options = vec![(String::new(), "Instance libre (sans règle)".to_string())];
    options.extend(types.iter().map(|t| (t.code.clone(), t.libelle.clone())));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&du.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let (t, l) = (type_code.get_untracked(), libelle.get_untracked());
        if t.is_empty() && l.trim().is_empty() {
            return erreur.set(Some(
                "Une instance libre a besoin d'un libellé.".to_string(),
            ));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .instance_creer(
                    (!t.is_empty()).then_some(t.as_str()),
                    (!l.trim().is_empty()).then_some(l.trim()),
                    annee,
                    d,
                )
                .await?;
            Ok("Instance créée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Créer une instance"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="inst-type" libelle="Type d'instance" valeur=type_code options=options/>
                <ChampTexte id="inst-lib" libelle="Libellé" valeur=libelle aide="Facultatif pour un type réglementaire."/>
                <ChampTexte id="inst-du" libelle="Début" valeur=du aide="AAAA-MM-JJ" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn MesMandats() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mandats_mes().await });
    view! {
        <section class="fgc-section" aria-labelledby="inst-mes-mandats">
            <h2 id="inst-mes-mandats" class="vs-section-titre">"Mes mandats"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun mandat" message="Vous ne siégez dans aucune instance en ce moment."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|m| view! {
                        <li class="pile carte">
                            <strong>{m.instance_libelle.clone()}</strong>
                            <p>{libelle_qualite(&m.qualite)}" · "{libelle_fondement(&m.fondement)}" · "{texte_mandat(&m)}</p>
                        </li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────────── Une instance ─────────────────────────────

#[component]
pub fn PageInstance() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let date = RwSignal::new(aujourdhui().to_string());
    let compo = LocalResource::new(move || {
        let (i, d) = (id.get(), date_saisie(&date.get()));
        async move {
            match (i, d) {
                (Some(i), Ok(d)) => session::client().instance_composition(i, d).await,
                (None, _) => Err(ApiError::Introuvable("instance invalide".into())),
                (_, Err(m)) => Err(ApiError::Invalide(m)),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| compo.refetch()));
    view! {
        <Title text="Composition d'une instance"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Composition de l'instance".to_string()
            sous_titre="Sièges, occupants et vacances à la date choisie. Aucune coordonnée n'est affichée.".to_string()
        />
        <p><a href=ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        <form class="fgc-formulaire" on:submit=move |ev| { ev.prevent_default(); compo.refetch(); } novalidate=true>
            <ChampTexte id="compo-date" libelle="Composition au" valeur=date aide="AAAA-MM-JJ"/>
            <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true>"Afficher"</Bouton></div>
        </form>
        {move || match compo.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Vous n'avez pas accès à cette instance."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| compo.refetch())/> }.into_any(),
            Some(Ok(c)) => {
                let ca = (c.instance.type_code.as_deref() == Some("ca")).then_some(c.instance.id);
                view! {
                    <Composition c=c ecriture=ecr/>
                    {ca.map(|id| view! { <crate::modules::instances_suite::DelegationsCa instance=id/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Composition(c: CompositionApi, ecriture: Ecriture) -> impl IntoView {
    let instance = c.instance.clone();
    let export = format!(
        "{}/instances/{}/composition/export?date={}",
        ent_web_api::PREFIXE_RELAIS,
        c.instance.id,
        c.date
    );
    let (instance_id, a_la_date) = (c.instance.id, c.date.to_string());
    let sieges: Vec<SiegeAGerer> = c
        .lignes
        .iter()
        .map(|l| SiegeAGerer {
            id: l.siege.id,
            mandat: l.mandat_id,
            libelle: format!(
                "{} {} · {} · {}",
                l.siege.college_code.clone().unwrap_or_default(),
                l.siege.rang,
                libelle_qualite(&l.siege.qualite),
                l.personne_nom
                    .clone()
                    .unwrap_or_else(|| "Vacant".to_string()),
            ),
        })
        .collect();
    let (ton, texte) = if c.complete {
        (TonEtat::Ok, "Composition complète")
    } else {
        (TonEtat::Avertissement, "Composition incomplète")
    };
    view! {
        <section class="fgc-section" aria-labelledby="compo-titre">
            <h2 id="compo-titre" class="vs-section-titre">{c.instance.libelle.clone()}" "<Badge libelle=texte ton=ton/></h2>
            <p>{format!("{} titulaire(s) à voix délibérative en exercice, {} siège(s) vacant(s).", c.en_exercice_deliberatif, c.vacants)}</p>
            <ul class="jvs-liste">
                {c.par_college.iter().map(|e| view! {
                    <li>{e.college_code.clone().unwrap_or_else(|| "Sans collège".to_string())}" : "{texte_college(e.sieges, e.pourvus, e.vacants)}</li>
                }).collect_view()}
            </ul>
            <p><a href=export rel="external" download="composition.csv">"Exporter la composition (CSV)"</a>" · "<a href=format!("/web/api/instances/{instance_id}/composition/pdf?date={a_la_date}") rel="external" download="composition.pdf">"Composition à imprimer (PDF)"</a></p>
            <table class="fgc-tableau">
                <caption>"Sièges et occupants"</caption>
                <thead><tr><th scope="col">"Siège"</th><th scope="col">"Occupant"</th><th scope="col">"Fondement"</th><th scope="col">"Mandat"</th></tr></thead>
                <tbody>
                    {c.lignes.into_iter().map(|l| {
                        let siege = format!("{} {} · {}", l.siege.college_code.clone().unwrap_or_default(), l.siege.rang, libelle_qualite(&l.siege.qualite));
                        let occupant = l.personne_nom.clone().unwrap_or_else(|| "Vacant".to_string());
                        let fondement = l.fondement.as_deref().map_or("", libelle_fondement).to_string();
                        let mandat = l.du.map(|d| format!("depuis le {d}")).unwrap_or_default();
                        view! { <tr><td>{siege}</td><td>{occupant}</td><td>{fondement}</td><td>{mandat}</td></tr> }
                    }).collect_view()}
                </tbody>
            </table>
        </section>
        <FormSiege instance=instance ecriture=ecriture/>
        <GestionMandats sieges=sieges ecriture=ecriture/>
    }
}

#[derive(Clone)]
struct SiegeAGerer {
    id: Uuid,
    mandat: Option<Uuid>,
    libelle: String,
}

#[component]
fn FormSiege(instance: InstanceApi, ecriture: Ecriture) -> impl IntoView {
    let type_code = instance.type_code.clone();
    let types = LocalResource::new(|| async { session::client().instances_types().await });
    let college = RwSignal::new(String::new());
    let id = instance.id;
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c = college.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .instance_ajouter_siege(
                    id,
                    (!c.is_empty()).then_some(c.as_str()),
                    "titulaire",
                    None,
                )
                .await?;
            Ok("Siège ajouté.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ajouter un siège"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                {move || {
                    let colleges = types
                        .get()
                        .and_then(Result::ok)
                        .and_then(|t| t.into_iter().find(|t| Some(&t.code) == type_code.as_ref()))
                        .map(|t| t.colleges)
                        .unwrap_or_default();
                    let mut options = vec![(String::new(), "Sans collège".to_string())];
                    options.extend(colleges.into_iter().map(|c| (c.code, c.libelle)));
                    view! { <Selection id="siege-college" libelle="Collège" valeur=college options=options/> }
                }}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter le siège"</Bouton></div>
            </form>
        </details>
    }
}

/// Recherche d'une personne (élève ou adulte) ; `on_choisir` reçoit la fiche personne et le nom.
#[component]
fn RechercheMembre(on_choisir: Callback<(Uuid, String)>) -> impl IntoView {
    let requete = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultats = RwSignal::new(None::<Vec<PersonneChoixApi>>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = requete.get_untracked();
        if q.trim().chars().count() < 2 {
            return erreur.set(Some("Saisissez au moins 2 caractères.".to_string()));
        }
        erreur.set(None);
        spawn_local(async move {
            match session::client().instances_personnes(&q).await {
                Ok(l) => resultats.set(Some(l)),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    let choisir = move |p: PersonneChoixApi| {
        let nom = p.nom.clone();
        spawn_local(async move {
            let id = match (p.personne_id, p.eleve_id) {
                (Some(id), _) => Ok(id),
                (None, Some(e)) => session::client().instances_personne_de_l_eleve(e).await,
                (None, None) => return,
            };
            match id {
                Ok(id) => on_choisir.run((id, nom)),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <form role="search" on:submit=chercher novalidate=true>
            <ChampTexte id="membre-q" libelle="Nom de la personne" valeur=requete genre="search" erreur=Signal::derive(move || erreur.get()) autocomplete="off"/>
            <Bouton soumettre=true>"Rechercher"</Bouton>
        </form>
        {move || resultats.get().map(|l| if l.is_empty() {
            view! { <p class="texte-attenue" role="status">"Personne ne correspond."</p> }.into_any()
        } else {
            view! {
                <ul class="jvs-liste" aria-label="Personnes trouvées">
                    {l.into_iter().map(|p| {
                        let sorte = if p.sorte == "eleve" { "élève" } else { "adulte" };
                        let libelle = format!("{} ({sorte})", p.nom);
                        view! { <li><Bouton variante=Variante::Secondaire libelle_accessible=format!("Choisir {libelle}")
                            on_click=Callback::new(move |_| choisir(p.clone()))>{libelle}</Bouton></li> }
                    }).collect_view()}
                </ul>
            }.into_any()
        })}
    }
}

#[component]
fn GestionMandats(sieges: Vec<SiegeAGerer>, ecriture: Ecriture) -> impl IntoView {
    let siege = RwSignal::new(String::new());
    let fondement = RwSignal::new("designation".to_string());
    let du = RwSignal::new(aujourdhui().to_string());
    let fin = RwSignal::new(String::new());
    let motif = RwSignal::new("fin".to_string());
    let personne = RwSignal::new(None::<(Uuid, String)>);
    let erreur = RwSignal::new(None::<String>);
    let mut options = vec![(String::new(), "Choisir un siège".to_string())];
    options.extend(sieges.iter().map(|s| (s.id.to_string(), s.libelle.clone())));
    let sieges = StoredValue::new(sieges);
    let courant = move || {
        let v = siege.get();
        sieges.with_value(|l| {
            l.iter()
                .find(|s| s.id.to_string() == v)
                .map(|s| (s.id, s.mandat))
        })
    };
    let attribuer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((s, mandat)) = sieges.with_value(|l| {
            let v = siege.get_untracked();
            l.iter()
                .find(|x| x.id.to_string() == v)
                .map(|x| (x.id, x.mandat))
        }) else {
            return erreur.set(Some("Choisissez un siège.".to_string()));
        };
        let Some((p, _)) = personne.get_untracked() else {
            return erreur.set(Some("Choisissez la personne.".to_string()));
        };
        let d = match date_saisie(&du.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let f = fin.get_untracked();
        let au = if f.trim().is_empty() {
            None
        } else {
            match date_saisie(&f) {
                Ok(d) => Some(d),
                Err(m) => return erreur.set(Some(m)),
            }
        };
        erreur.set(None);
        let fo = fondement.get_untracked();
        ecriture.lancer(async move {
            let c = session::client();
            match mandat {
                Some(m) => c.mandat_remplacer(m, p, &fo, d).await?,
                None => c.mandat_saisir(s, p, &fo, d, au).await?,
            };
            Ok("Mandat enregistré.".to_string())
        });
    };
    let clore = move |_| {
        let Some((_, Some(m))) = courant() else {
            ecriture.manque("Choisissez d'abord l'élément concerné.");
            return;
        };
        let d = match date_saisie(&du.get_untracked()) {
            Ok(d) => d,
            Err(e) => return erreur.set(Some(e)),
        };
        erreur.set(None);
        let mo = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().mandat_clore(m, d, &mo).await?;
            Ok("Mandat clos.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Attribuer, remplacer ou clore un mandat"</summary>
            <Selection id="mandat-siege" libelle="Siège" valeur=siege options=options/>
            <RechercheMembre on_choisir=Callback::new(move |c| personne.set(Some(c)))/>
            {move || personne.get().map(|(_, nom)| view! { <p role="status">"Personne choisie : "{nom}</p> })}
            <form class="fgc-formulaire" on:submit=attribuer novalidate=true>
                <Selection id="mandat-fondement" libelle="Fondement" valeur=fondement options=vec![
                    ("designation".to_string(), "Désignation".to_string()),
                    ("de_droit".to_string(), "De droit".to_string()),
                    ("tirage_au_sort".to_string(), "Tirage au sort".to_string()),
                ]/>
                <ChampTexte id="mandat-du" libelle="À partir du (ou date de clôture)" valeur=du aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id="mandat-fin" libelle="Fin prévue" valeur=fin aide="Facultatif, AAAA-MM-JJ"/>
                <p class="fgc-aide">"Un élu issu d'un scrutin reçoit son mandat à la proclamation."</p>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Attribuer le siège"</Bouton>
                </div>
            </form>
            {move || matches!(courant(), Some((_, Some(_)))).then(|| view! {
                <Selection id="mandat-motif" libelle="Motif de clôture" valeur=motif options=vec![
                    ("fin".to_string(), "Fin du mandat".to_string()),
                    ("demission".to_string(), "Démission".to_string()),
                    ("perte_qualite".to_string(), "Perte de la qualité".to_string()),
                    ("deces".to_string(), "Décès".to_string()),
                    ("annulation".to_string(), "Annulation".to_string()),
                ]/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(clore)>"Clore le mandat"</Bouton>
            })}
        </details>
    }
}

// ───────────────────────────── Campagne des délégués ─────────────────────────────

#[component]
pub fn PageCampagneDelegues() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Élection des délégués"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Élection des délégués de classe".to_string()
            sous_titre="Un scrutin par classe, à deux tours au plus ; résultats saisis deux fois par deux personnes différentes.".to_string()
        />
        <p><a href=ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Campagne/> <crate::modules::instances_dem4::Enchainement/> <crate::modules::instances_dem4::Referents/> <crate::modules::instances_dem4::EngagementsAProposer/> <crate::modules::campagne_espace::EspacesDelegues/> <crate::modules::campagne_espace::ReglagesInstances/> }.into_any(),
        }}
    }
}

/// L'assemblée des délégués de l'année : la seule instance où siègent les délégués de classe.
async fn assemblee_des_delegues() -> Result<Option<InstanceApi>, ApiError> {
    let c = session::client();
    let Some(a) = c.instances_annee_courante().await? else {
        return Ok(None);
    };
    Ok(c.instances_liste(a.annee_id)
        .await?
        .into_iter()
        .find(|i| i.type_code.as_deref() == Some("ag_delegues")))
}

#[component]
fn Campagne() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        match assemblee_des_delegues().await? {
            None => Ok(None),
            Some(i) => {
                let l = session::client().campagne_delegues(i.id).await?;
                Ok::<_, ApiError>(Some((i, l)))
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès à la campagne."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Pas d'assemblée des délégués" message="Créez d'abord l'instance « assemblée des délégués » de l'année."/> }.into_any(),
            Some(Ok(Some((i, l)))) => view! {
                {if l.is_empty() {
                    view! { <EtatVide titre="Aucun scrutin" message="Ouvrez le scrutin d'une classe pour lancer l'appel à candidatures."/> }.into_any()
                } else {
                    view! { <TableauCampagne l=l/> }.into_any()
                }}
                <FormScrutin instance=i.id ecriture=ecr/>
            }.into_any(),
        }}
    }
}

#[component]
fn TableauCampagne(l: Vec<LigneCampagne>) -> impl IntoView {
    view! {
        <table class="fgc-tableau">
            <caption>"Scrutins par classe"</caption>
            <thead><tr><th scope="col">"Classe"</th><th scope="col">"Tour"</th><th scope="col">"Date"</th><th scope="col">"Candidats"</th><th scope="col">"État"</th></tr></thead>
            <tbody>
                {l.into_iter().map(|s| view! {
                    <tr>
                        <td><a href=format!("{ADRESSE_CAMPAGNE_DELEGUES}/{}", s.scrutin.id)>{s.classe_libelle.clone()}</a></td>
                        <td>{s.scrutin.tour}</td>
                        <td>{s.scrutin.date_scrutin.to_string()}</td>
                        <td>{s.candidats}</td>
                        <td><Badge libelle=libelle_etat_scrutin(&s.scrutin.etat) ton=ton_scrutin(&s.scrutin.etat)/></td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn FormScrutin(instance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let titulaires = RwSignal::new("2".to_string());
    let suppleants = RwSignal::new("2".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(c) = classe.get_untracked().parse::<Uuid>() else {
            return erreur.set(Some("Choisissez une classe.".to_string()));
        };
        let (t, s) = match (
            entier_saisi(&titulaires.get_untracked(), "Titulaires"),
            entier_saisi(&suppleants.get_untracked(), "Suppléants"),
        ) {
            (Ok(t), Ok(s)) => (t, s),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .scrutin_ouvrir(instance, c, t as i16, s as i16, d)
                .await?;
            Ok("Scrutin ouvert : les candidatures peuvent être déposées.".to_string())
        });
    };
    let ouvrir_tout = move |_| {
        let (t, s) = match (
            entier_saisi(&titulaires.get_untracked(), "Titulaires"),
            entier_saisi(&suppleants.get_untracked(), "Suppléants"),
        ) {
            (Ok(t), Ok(s)) => (t, s),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let n = session::client()
                .scrutins_campagne_ouvrir(instance, t as i16, s as i16, d)
                .await?;
            Ok(format!(
                "{n} scrutin(s) ouvert(s) pour les classes qui n'en avaient pas."
            ))
        });
    };
    view! {
        <details>
            <summary>"Ouvrir le scrutin d'une classe ou de toutes"</summary>
            {move || match classes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(_)) => view! { <Alerte niveau=Niveau::Info titre="La liste des classes n'est pas disponible."/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir une classe".to_string())];
                    options.extend(l.iter().map(|c| (c.id.to_string(), c.libelle.clone())));
                    view! {
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <Selection id="scr-classe" libelle="Classe" valeur=classe options=options requis=true/>
                            <ChampTexte id="scr-t" libelle="Délégués titulaires" valeur=titulaires aide="1 à 10." requis=true/>
                            <ChampTexte id="scr-s" libelle="Délégués suppléants" valeur=suppleants aide="Au plus autant que de titulaires." requis=true/>
                            <ChampTexte id="scr-d" libelle="Date du scrutin" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions">
                                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ouvrir le scrutin"</Bouton>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(ouvrir_tout)>"Ouvrir pour toutes les classes"</Bouton>
                            </div>
                        </form>
                    }.into_any()
                }
            }}
        </details>
    }
}

// ───────────────────────────── Un scrutin ─────────────────────────────

#[component]
pub fn PageScrutin() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let detail = LocalResource::new(move || {
        let i = id.get();
        async move {
            match i {
                Some(i) => session::client().scrutin_detail(i).await,
                None => Err(ApiError::Introuvable("scrutin invalide".into())),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| detail.refetch()));
    view! {
        <Title text="Scrutin de délégués"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Scrutin des délégués d'une classe".to_string()
            sous_titre="Candidatures, double saisie des résultats, calcul expliqué, tirage au sort et proclamation.".to_string()
        />
        <p><a href=ADRESSE_CAMPAGNE_DELEGUES>"Retour à la campagne"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Vous n'avez pas accès à ce scrutin."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <DetailScrutin d=d ecriture=ecr/> }.into_any(),
        }}
    }
}

#[component]
fn DetailScrutin(d: ScrutinDetailApi, ecriture: Ecriture) -> impl IntoView {
    let s = d.scrutin.clone();
    let id = s.id;
    let etat = s.etat.clone();
    let actifs: Vec<_> = d.candidats.iter().filter(|c| !c.retire).cloned().collect();
    view! {
        <section class="fgc-section" aria-labelledby="scr-titre">
            <h2 id="scr-titre" class="vs-section-titre">
                {format!("Tour {} du {}", s.tour, s.date_scrutin)}" "
                <Badge libelle=libelle_etat_scrutin(&etat) ton=ton_scrutin(&etat)/>
            </h2>
            <p>{format!("{} titulaire(s) et {} suppléant(s) à élire.", s.sieges_titulaires, s.sieges_suppleants)}</p>
            {s.explication.clone().map(|e| view! { <pre class="fgc-explication">{e}</pre> })}
            <h3>"Candidats"</h3>
            {if actifs.is_empty() {
                view! { <EtatVide titre="Aucun candidat" message="Déposez les candidatures avant la clôture."/> }.into_any()
            } else {
                view! { <ul class="jvs-liste">{actifs.iter().map(|c| view! { <li>{c.nom.clone()}</li> }).collect_view()}</ul> }.into_any()
            }}
            {(etat == "ouvert").then(|| view! { <DepotCandidat scrutin=id ecriture=ecriture/> })}
            {(!d.saisies.is_empty()).then(|| view! {
                <h3>"Saisies du bureau"</h3>
                <ul class="jvs-liste">{d.saisies.iter().map(|x| view! {
                    <li>{format!("Saisie {} : {} inscrits, {} votants, {} blancs, {} nuls", x.saisie_no, x.inscrits, x.votants, x.blancs, x.nuls)}</li>
                }).collect_view()}</ul>
            })}
            {(!d.resultats.is_empty()).then(|| view! {
                <h3>"Résultats"</h3>
                <table class="fgc-tableau">
                    <caption class="ui-sr">"Élus du scrutin"</caption>
                    <thead><tr><th scope="col">"Élu"</th><th scope="col">"Qualité"</th><th scope="col">"Rang"</th><th scope="col">"Voix"</th><th scope="col">"Étape"</th></tr></thead>
                    <tbody>{d.resultats.iter().map(|r| view! {
                        <tr><td>{r.nom.clone()}</td><td>{libelle_qualite(&r.qualite)}</td><td>{r.rang}</td><td>{r.voix}</td><td>{r.etape.clone()}</td></tr>
                    }).collect_view()}</tbody>
                </table>
            })}
            {(etat == "second_tour" && s.tour == 1).then(|| view! { <SecondTour scrutin=s.clone() ecriture=ecriture/> })}
            {(etat == "calcule" || etat == "proclame").then(|| view! { <crate::modules::instances_dossier::PvDelegues scrutin=id/> })}
            <ActionsScrutin scrutin=id etat=etat candidats=actifs ecriture=ecriture/>
        </section>
    }
}

/// Après un premier tour incomplet : lien vers le second tour s'il existe, sinon formulaire de date pour l'organiser.
#[component]
fn SecondTour(scrutin: ScrutinApi, ecriture: Ecriture) -> impl IntoView {
    let (id, instance, classe) = (scrutin.id, scrutin.instance_id, scrutin.classe_id);
    let campagne =
        LocalResource::new(
            move || async move { session::client().campagne_delegues(instance).await },
        );
    let jour = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().scrutin_second_tour(id, d).await?;
            Ok("Second tour organisé.".to_string())
        });
    };
    view! {
        {move || match campagne.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(r) => match r.ok().and_then(|l| l.into_iter().find(|x| x.scrutin.classe_id == classe && x.scrutin.tour == 2)) {
                Some(t) => view! { <p><a href=format!("{ADRESSE_CAMPAGNE_DELEGUES}/{}", t.scrutin.id)>"Ouvrir le second tour"</a></p> }.into_any(),
                None => view! {
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        <p>"Des sièges restent à pourvoir : organisez le second tour."</p>
                        <ChampTexte id="tour2-d" libelle="Date du second tour" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Organiser le second tour"</Bouton></div>
                    </form>
                }.into_any(),
            },
        }}
    }
}

#[component]
fn DepotCandidat(scrutin: Uuid, ecriture: Ecriture) -> impl IntoView {
    view! {
        <details>
            <summary>"Déposer une candidature"</summary>
            <RechercheEleve
                id="scr-cand"
                libelle="Rechercher l'élève candidat"
                action="Déposer la candidature de"
                on_choisir=Callback::new(move |(eleve, _nom): (Uuid, String)| {
                    ecriture.lancer(async move {
                        session::client().scrutin_deposer_candidat(scrutin, eleve).await?;
                        Ok("Candidature déposée.".to_string())
                    });
                })
            />
        </details>
    }
}

#[component]
fn ActionsScrutin(
    scrutin: Uuid,
    etat: String,
    candidats: Vec<ent_web_api::CandidatApi>,
    ecriture: Ecriture,
) -> impl IntoView {
    // Clore et proclamer ne se défont pas : un premier clic demande confirmation.
    let confirmer = RwSignal::new(None::<u8>);
    let simple = move |nom: &'static str, ok: &'static str, variante: Variante, geste: u8| {
        view! {
            {move || (confirmer.get() == Some(geste)).then(|| view! { <p role="alert">"Ce geste ne se défait pas : cliquez de nouveau pour confirmer."</p> })}
            <Bouton variante=variante en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                if geste != 1 && confirmer.get_untracked() != Some(geste) {
                    return confirmer.set(Some(geste));
                }
                confirmer.set(None);
                ecriture.lancer(async move {
                    let c = session::client();
                    match geste {
                        0 => c.scrutin_clore(scrutin).await?,
                        1 => c.scrutin_calculer(scrutin).await?,
                        _ => c.scrutin_proclamer(scrutin).await?,
                    };
                    Ok(ok.to_string())
                });
            })>{nom}</Bouton>
        }
    };
    view! {
        <div class="fgc-actions">
            {(etat == "ouvert").then(|| simple("Clore les candidatures", "Candidatures closes.", Variante::Secondaire, 0))}
            {matches!(etat.as_str(), "saisi").then(|| simple("Calculer les sièges", "Sièges calculés.", Variante::Primaire, 1))}
            {(etat == "calcule").then(|| simple("Proclamer les résultats", "Résultats proclamés : les mandats sont créés.", Variante::Primaire, 2))}
        </div>
        {matches!(etat.as_str(), "clos" | "ecart" | "saisi").then(|| view! { <FormSaisie scrutin=scrutin candidats=candidats ecriture=ecriture/> })}
        {(etat == "tirage_requis").then(|| view! { <FormTirage scrutin=scrutin ecriture=ecriture/> })}
    }
}

#[component]
fn FormSaisie(
    scrutin: Uuid,
    candidats: Vec<ent_web_api::CandidatApi>,
    ecriture: Ecriture,
) -> impl IntoView {
    let no = RwSignal::new("1".to_string());
    let inscrits = RwSignal::new(String::new());
    let votants = RwSignal::new(String::new());
    let blancs = RwSignal::new("0".to_string());
    let nuls = RwSignal::new("0".to_string());
    let voix: Vec<(Uuid, String, RwSignal<String>)> = candidats
        .iter()
        .map(|c| (c.id, c.nom.clone(), RwSignal::new("0".to_string())))
        .collect();
    let erreur = RwSignal::new(None::<String>);
    let voix_envoi = voix.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n: i16 = if no.get_untracked() == "2" { 2 } else { 1 };
        let mut chiffres = [0i32; 4];
        for (k, (s, nom)) in [
            (inscrits, "Inscrits"),
            (votants, "Votants"),
            (blancs, "Blancs"),
            (nuls, "Nuls"),
        ]
        .into_iter()
        .enumerate()
        {
            match entier_saisi(&s.get_untracked(), nom) {
                Ok(v) => chiffres[k] = v,
                Err(m) => return erreur.set(Some(m)),
            }
        }
        let mut v = Vec::new();
        for (c, nom, s) in &voix_envoi {
            match entier_saisi(&s.get_untracked(), nom) {
                Ok(x) => v.push((*c, x)),
                Err(m) => return erreur.set(Some(m)),
            }
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .scrutin_saisir(scrutin, n, chiffres, &v)
                .await?;
            Ok(format!("Saisie {n} enregistrée."))
        });
    };
    view! {
        <details open=true>
            <summary>"Saisir les résultats du bureau"</summary>
            <p>"Deux saisies, par deux personnes différentes, sont nécessaires : un écart bloque le calcul."</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="sai-no" libelle="Numéro de la saisie" valeur=no options=vec![("1".to_string(), "Première saisie".to_string()), ("2".to_string(), "Seconde saisie".to_string())]/>
                <ChampTexte id="sai-i" libelle="Inscrits" valeur=inscrits requis=true/>
                <ChampTexte id="sai-v" libelle="Votants" valeur=votants requis=true/>
                <ChampTexte id="sai-b" libelle="Bulletins blancs" valeur=blancs requis=true/>
                <ChampTexte id="sai-n" libelle="Bulletins nuls" valeur=nuls requis=true/>
                {voix.into_iter().map(|(c, nom, s)| view! { <ChampTexte id=format!("sai-c-{c}") libelle=format!("Voix de {nom}") valeur=s requis=true/> }).collect_view()}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la saisie"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormTirage(scrutin: Uuid, ecriture: Ecriture) -> impl IntoView {
    let graine = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let g = graine.get_untracked();
        if g.trim().len() < 4 {
            return erreur.set(Some(
                "Une graine d'au moins 4 caractères, annoncée en public.".to_string(),
            ));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().scrutin_tirer(scrutin, g.trim()).await?;
            Ok("Tirage au sort effectué : il se rejoue avec la même graine.".to_string())
        });
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <p>"Une égalité touche un siège : un tirage au sort départage les candidats."</p>
            <ChampTexte id="tir-g" libelle="Graine du tirage" valeur=graine aide="Annoncée en public ; le même tirage se rejoue." requis=true/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Tirer au sort"</Bouton></div>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_et_entiers_saisis() {
        assert!(date_saisie("2026-10-02").is_ok());
        assert!(date_saisie("2 octobre").is_err());
        assert_eq!(entier_saisi(" 12 ", "Voix"), Ok(12));
        assert!(entier_saisi("-1", "Voix").is_err());
        assert!(entier_saisi("x", "Voix").is_err());
    }

    #[test]
    fn texte_college_accorde_au_pluriel() {
        assert_eq!(texte_college(3, 2, 1), "3 sièges, 2 pourvus, 1 vacant");
        assert_eq!(texte_college(1, 1, 0), "1 siège, 1 pourvu, 0 vacant");
    }

    #[test]
    fn ton_des_etats_de_scrutin() {
        assert_eq!(ton_scrutin("proclame"), TonEtat::Ok);
        assert_eq!(ton_scrutin("ecart"), TonEtat::Mal);
        assert_eq!(ton_scrutin("ouvert"), TonEtat::Info);
    }
}
