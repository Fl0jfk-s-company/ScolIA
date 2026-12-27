//! Socle 43, PS5 et PS10, côté personnel et fil des familles : transport adapté, dernier car, export pour l'autorité
//! organisatrice, fil d'information, indicateurs. Le serveur décide ; l'écran affiche et relie les actions.

use ent_types::periscolaire_services::{
    InfoServiceBody, PrevenirDernierCarBody, TransportAdapteBody,
};
use ent_web_api::adresse_export_autorite;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;

use super::modele::{heure, libelle_jours, libelle_organisateur, lire_date, ORGANISATEURS};
use super::options;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete};

const VEHICULES: [(&str, &str); 4] = [
    ("taxi", "Taxi"),
    ("vehicule_adapte", "Véhicule adapté"),
    ("famille_indemnisee", "Famille indemnisée"),
    ("autre", "Autre"),
];
const NOMS_JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

/// Jours ISO cochés (la case d'indice 0 est le lundi).
pub(crate) fn jours_choisis(cases: &[bool]) -> Vec<i16> {
    (1..=7)
        .zip(cases)
        .filter(|(_, c)| **c)
        .map(|(j, _)| j)
        .collect()
}

/// Sept cases, du lundi au vendredi cochées au départ.
pub(crate) fn cases_jours() -> [RwSignal<bool>; 7] {
    std::array::from_fn(|i| RwSignal::new(i < 5))
}

pub(crate) fn lire_jours(cases: &[RwSignal<bool>; 7]) -> Vec<i16> {
    jours_choisis(&(*cases).map(|c| c.get_untracked()))
}

#[component]
pub(crate) fn ChoixJours(prefixe: &'static str, cases: [RwSignal<bool>; 7]) -> impl IntoView {
    view! {
        <fieldset class="per-jours">
            <legend>"Jours"</legend>
            {cases.into_iter().enumerate().map(|(i, c)| view! {
                <Case id=format!("{prefixe}-jour-{i}") libelle=NOMS_JOURS[i] coche=c/>
            }).collect_view()}
        </fieldset>
    }
}

/// « 16:30 » ; vide = pas d'heure.
pub(crate) fn lire_heure_facultative(s: &str) -> Result<Option<chrono::NaiveTime>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    chrono::NaiveTime::parse_from_str(s, "%H:%M")
        .map(Some)
        .map_err(|_| ())
}

#[component]
pub fn ServicesTransports(gerer: bool) -> impl IntoView {
    view! {
        <DernierCar gerer=gerer/>
        <Adaptes gerer=gerer/>
        {gerer.then(|| view! { <ExportAutorite/> })}
        <FilService gerer=gerer service="transport"/>
    }
}

#[component]
fn DernierCar(gerer: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().transports_dernier_car().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="per-section" aria-labelledby="tr-dernier-car">
            <h2 id="tr-dernier-car" class="vs-section-titre">"Fin de journée après le dernier car (aujourd'hui)"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève ne risque de manquer son car."</p> }.into_any(),
                Some(Ok(l)) => {
                    let a_prevenir: Vec<_> = l.iter().filter(|x| !x.famille_prevenue).map(|x| x.eleve_id).collect();
                    let n = a_prevenir.len();
                    view! {
                        <ul class="per-liste">
                            {l.into_iter().map(|x| view! {
                                <li class="per-ligne">
                                    <strong>{x.eleve_libelle}</strong>
                                    <span>{format!(
                                        "{} : départ {}, fin {} à {}",
                                        x.ligne_libelle, heure(x.depart),
                                        if x.source == "cours" { "des cours" } else { "de l'activité" }, heure(x.fin)
                                    )}</span>
                                    {x.famille_prevenue.then(|| view! { <Badge libelle="Famille prévenue".to_string() ton=TonEtat::Ok/> })}
                                </li>
                            }).collect_view()}
                        </ul>
                        {(gerer && n > 0).then(|| view! {
                            <Bouton
                                variante=Variante::Secondaire
                                en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| {
                                    let b = PrevenirDernierCarBody { jour: aujourdhui(), eleve_ids: a_prevenir.clone() };
                                    ecriture.lancer(async move {
                                        let r = session::client().transports_prevenir_dernier_car(&b).await?;
                                        Ok(format!("{} famille(s) prévenue(s).", r.familles_prevenues))
                                    });
                                })
                            >
                                {format!("Prévenir les familles ({n} élève{})", if n > 1 { "s" } else { "" })}
                            </Bouton>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Adaptes(gerer: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().transports_adaptes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="per-section" aria-labelledby="tr-adaptes">
            <h2 id="tr-adaptes" class="vs-section-titre">"Transport adapté"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun transport adapté" message="Aucun élève n'a de transport adapté en cours."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="per-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let nom = x.eleve_libelle.clone();
                            let details = [
                                libelle_jours(&x.jours),
                                libelle_organisateur(&x.organisateur).to_string(),
                                x.transporteur.clone(),
                                x.telephone.clone(),
                                x.heure_arrivee.map(|h| format!("arrivée {}", heure(h))).unwrap_or_default(),
                                x.heure_depart.map(|h| format!("départ {}", heure(h))).unwrap_or_default(),
                                if x.fauteuil { "fauteuil".into() } else { String::new() },
                                if x.accompagnateur { "accompagnateur".into() } else { String::new() },
                            ].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                            view! {
                                <li class="per-ligne">
                                    <strong>{x.eleve_libelle}</strong>
                                    <span>{details}</span>
                                    {gerer.then(|| view! {
                                        <Bouton
                                            variante=Variante::Discret
                                            libelle_accessible=format!("Clore le transport adapté : {nom}")
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().transports_clore_adapte(id).await?;
                                                    Ok("Transport adapté clos à la date du jour.".to_string())
                                                });
                                            })
                                        >
                                            "Clore"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {gerer.then(|| view! { <NouvelAdapte ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn NouvelAdapte(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(uuid::Uuid, String)>);
    let organisateur = RwSignal::new("departement".to_string());
    let vehicule = RwSignal::new("taxi".to_string());
    let (transporteur, telephone, reference) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (arrivee, depart) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let du = RwSignal::new(aujourdhui().to_string());
    let (fauteuil, accompagnateur) = (RwSignal::new(false), RwSignal::new(false));
    let jours = cases_jours();
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some((eleve_id, _)), Some(debut)) =
            (eleve.get_untracked(), lire_date(&du.get_untracked()))
        else {
            erreur.set(Some("Choisissez un élève et une date de début.".into()));
            return;
        };
        let (Ok(heure_arrivee), Ok(heure_depart)) = (
            lire_heure_facultative(&arrivee.get_untracked()),
            lire_heure_facultative(&depart.get_untracked()),
        ) else {
            erreur.set(Some("Heures au format HH:MM.".into()));
            return;
        };
        erreur.set(None);
        let b = TransportAdapteBody {
            eleve_id,
            organisateur: organisateur.get_untracked(),
            vehicule: vehicule.get_untracked(),
            transporteur: transporteur.get_untracked(),
            telephone: telephone.get_untracked(),
            reference_decision: reference.get_untracked(),
            jours: lire_jours(&jours),
            heure_arrivee,
            heure_depart,
            fauteuil: fauteuil.get_untracked(),
            accompagnateur: accompagnateur.get_untracked(),
            du: debut,
            au: None,
        };
        ecriture.lancer(async move {
            session::client().transports_creer_adapte(&b).await?;
            eleve.set(None);
            Ok("Transport adapté enregistré.".to_string())
        });
    };
    view! {
        <h3 class="vs-section-titre">"Nouveau transport adapté"</h3>
        <RechercheEleve id="ad-recherche" libelle="Rechercher un élève" action="Choisir" on_choisir=Callback::new(move |c| eleve.set(Some(c)))/>
        {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève choisi : {nom}")}</p> })}
        <form class="per-formulaire" on:submit=envoyer novalidate>
            <Selection id="ad-organisateur" libelle="Autorité organisatrice" valeur=organisateur options=options(&ORGANISATEURS)/>
            <Selection id="ad-vehicule" libelle="Véhicule" valeur=vehicule options=options(&VEHICULES)/>
            <ChampTexte id="ad-transporteur" libelle="Transporteur" valeur=transporteur/>
            <ChampTexte id="ad-telephone" libelle="Téléphone du transporteur" valeur=telephone genre="tel"/>
            <ChampTexte id="ad-reference" libelle="Référence de la décision (aucun motif médical)" valeur=reference/>
            <ChoixJours prefixe="ad" cases=jours/>
            <ChampTexte id="ad-arrivee" libelle="Heure d'arrivée (HH:MM)" valeur=arrivee/>
            <ChampTexte id="ad-depart" libelle="Heure de départ (HH:MM)" valeur=depart/>
            <ChampTexte id="ad-du" libelle="À partir du" valeur=du genre="date"/>
            <Case id="ad-fauteuil" libelle="Fauteuil roulant" coche=fauteuil/>
            <Case id="ad-accompagnateur" libelle="Accompagnateur nécessaire" coche=accompagnateur/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <div><Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton></div>
        </form>
    }
}

#[component]
fn ExportAutorite() -> impl IntoView {
    let organisateur = RwSignal::new("region".to_string());
    view! {
        <section class="per-section" aria-labelledby="tr-export">
            <h2 id="tr-export" class="vs-section-titre">"Fichier pour l'autorité organisatrice"</h2>
            <p class="texte-attenue">"Données d'élèves : à transmettre seulement à l'autorité choisie. Chaque export est journalisé."</p>
            <Selection id="tr-export-organisateur" libelle="Autorité organisatrice" valeur=organisateur options=options(&ORGANISATEURS)/>
            <p><a href=move || adresse_export_autorite(&organisateur.get()) download="transports.csv">"Télécharger le fichier des abonnés"</a></p>
        </section>
    }
}

/// Fil d'information d'un service, côté personnel.
#[component]
pub fn FilService(gerer: bool, service: &'static str) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().services_infos().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let titre = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    let jusquau = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(fin) = lire_date(&jusquau.get_untracked()) else {
            erreur.set(Some(
                "Indiquez jusqu'à quand l'information reste affichée.".into(),
            ));
            return;
        };
        erreur.set(None);
        let b = InfoServiceBody {
            service: service.to_string(),
            titre: titre.get_untracked(),
            corps: corps.get_untracked(),
            jusquau: fin,
        };
        ecriture.lancer(async move {
            session::client().services_publier_info(&b).await?;
            titre.set(String::new());
            corps.set(String::new());
            Ok("Information publiée.".to_string())
        });
    };
    view! {
        <section class="per-section" aria-labelledby="tr-fil">
            <h2 id="tr-fil" class="vs-section-titre">"Fil d'information"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || liste.get().and_then(|r| r.ok()).map(|l| view! {
                <ul class="per-liste">
                    {l.into_iter().filter(|i| i.service == service).map(|i| {
                        let id = i.id;
                        let t = i.titre.clone();
                        view! {
                            <li class="per-carte">
                                <strong>{i.titre}</strong>
                                <p>{i.corps}</p>
                                <p class="texte-attenue">{format!("Affichée jusqu'au {}", date_complete(i.jusquau))}</p>
                                {gerer.then(|| view! {
                                    <Bouton
                                        variante=Variante::Discret
                                        libelle_accessible=format!("Retirer : {t}")
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().services_retirer_info(id).await?;
                                                Ok("Information retirée.".to_string())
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
            })}
            {gerer.then(|| view! {
                <form class="per-formulaire" on:submit=envoyer novalidate>
                    <ChampTexte id="fil-titre" libelle="Titre" valeur=titre requis=true/>
                    <ZoneTexte id="fil-corps" libelle="Message aux familles (sans nom d'élève)" valeur=corps requis=true/>
                    <ChampTexte id="fil-jusquau" libelle="Afficher jusqu'au" valeur=jusquau genre="date" requis=true/>
                    {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    <div><Bouton soumettre=true en_cours=ecriture.en_cours>"Publier"</Bouton></div>
                </form>
            })}
        </section>
    }
}

/// Le fil vu par les familles (rien n'est affiché s'il est vide).
#[component]
pub fn InfosFamille() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().famille_infos_services().await });
    view! {
        {move || liste.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="per-section" aria-labelledby="fam-infos">
                <h2 id="fam-infos" class="vs-section-titre">"Informations des services"</h2>
                <ul class="per-liste">
                    {l.into_iter().map(|i| view! {
                        <li class="per-carte"><strong>{i.titre}</strong><p>{i.corps}</p></li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
pub fn IndicateursServices() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().services_indicateurs().await });
    view! {
        {move || donnees.get().and_then(|r| r.ok()).map(|i| {
            let lignes = [
                ("Activités ouvertes", i.activites_ouvertes.to_string()),
                ("Inscrits / places offertes", format!("{} / {}", i.inscrits, i.places_offertes)),
                ("En liste d'attente", i.en_attente.to_string()),
                ("Séances tenues / annulées", format!("{} / {}", i.seances_tenues, i.seances_annulees)),
                ("Présence aux séances", i.assiduite_pct.map(|p| format!("{p} %")).unwrap_or_else(|| "—".into())),
                ("Abonnés aux transports", i.abonnes_transport.to_string()),
                ("Transports adaptés", i.transports_adaptes.to_string()),
                ("Avis de perturbation (30 jours)", i.avis_30_jours.to_string()),
                ("Annonces de covoiturage / accords", format!("{} / {}", i.covoit_annonces, i.covoit_accords)),
            ];
            view! {
                <section class="per-section" aria-labelledby="per-indicateurs">
                    <h2 id="per-indicateurs" class="vs-section-titre">"Indicateurs"</h2>
                    <dl>{lignes.into_iter().map(|(l, v)| view! { <dt>{l}</dt><dd>{v}</dd> }).collect_view()}</dl>
                </section>
            }
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jours_et_heures() {
        assert_eq!(
            jours_choisis(&[true, false, true, false, false, false, true]),
            vec![1, 3, 7]
        );
        assert_eq!(lire_heure_facultative(" "), Ok(None));
        assert_eq!(
            lire_heure_facultative("16:45"),
            Ok(chrono::NaiveTime::from_hms_opt(16, 45, 0))
        );
        assert!(lire_heure_facultative("16h").is_err());
    }
}
