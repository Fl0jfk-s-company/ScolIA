//! Transports scolaires (socle 43, lot T0) : `/web/transports`. Lignes et arrêts, abonnements, import avec aperçu,
//! « qui monte ». Le serveur refuse les chevauchements et les arrêts inconnus ; l'écran affiche ses refus codés.

use ent_types::periscolaire::{LigneDto, ResultatImportDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::json;
use uuid::Uuid;

use super::modele::*;
use super::{libelles_eleves, nom_eleve, options};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageTransports() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Transports scolaires"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Transports scolaires".to_string()
            sous_titre="Lignes, arrêts, abonnements : qui monte à quel arrêt.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_lire_transports() => {
                view! { <AccesRefuse message="Les transports ne sont pas ouverts à votre profil."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Corps gerer=moteur.get().peut_gerer_transports()/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(gerer: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().transports_lignes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let perturbations = LocalResource::new(move || {
        let _ = liste.get();
        async { session::client().transports_perturbations().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || perturbations.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="per-section" aria-labelledby="tr-perturbations" role="status">
                <h2 id="tr-perturbations" class="vs-section-titre">"Perturbations du jour"</h2>
                <ul class="per-liste">
                    {l.into_iter().map(|p| view! {
                        <li class="per-refus">
                            {format!("{} : {} ({} élève{} abonné{})", p.ligne_libelle, libelle_perturbation(&p.nature, p.retard_minutes), p.eleves_concernes,
                                if p.eleves_concernes > 1 { "s" } else { "" }, if p.eleves_concernes > 1 { "s" } else { "" })}
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des lignes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <section class="per-section" aria-labelledby="tr-lignes">
                    <h2 id="tr-lignes" class="vs-section-titre">"Lignes"</h2>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucune ligne" message="Aucune ligne de transport n'est encore créée."/> }.into_any()
                    } else {
                        view! {
                            <ul class="per-liste">
                                {l.iter().cloned().map(|x| view! { <CarteLigne l=x gerer=gerer ecriture=ecriture/> }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </section>
                {gerer.then(|| view! { <Import ecriture=ecriture/> })}
            }.into_any(),
        }}
        {gerer.then(|| view! { <NouvelleLigne ecriture=ecriture/> })}
        <super::services::ServicesTransports gerer=gerer/>
        {gerer.then(|| view! { <super::historique::CovoiturageARegarder/> })}
    }
}

#[component]
fn CarteLigne(l: LigneDto, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    let historique = RwSignal::new(false);
    let ligne = l.id;
    let titre = l.libelle.clone();
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{l.libelle.clone()}</strong>
                <span class="texte-attenue">{libelle_organisateur(&l.organisateur)}</span>
                <Badge libelle=format!("{} abonné{}", l.abonnes, if l.abonnes > 1 { "s" } else { "" }) ton=TonEtat::Info/>
            </div>
            <ol class="per-arrets">
                {l.arrets.iter().map(|a| {
                    let h = match (a.heure_matin, a.heure_soir) {
                        (Some(m), Some(s)) => format!(" · matin {} · soir {}", heure(m), heure(s)),
                        (Some(m), None) => format!(" · matin {}", heure(m)),
                        (None, Some(s)) => format!(" · soir {}", heure(s)),
                        _ => String::new(),
                    };
                    view! { <li>{a.libelle.clone()}<span class="texte-attenue">{h}</span></li> }
                }).collect_view()}
            </ol>
            <div class="per-carte__actions">
                <Bouton
                    variante=Variante::Secondaire
                    libelle_accessible=format!("Qui monte, abonnements : {titre}")
                    on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))
                >
                    {move || if ouverte.get() { "Masquer" } else { "Qui monte et abonnements" }}
                </Bouton>
                <Bouton
                    variante=Variante::Discret
                    libelle_accessible=format!("Historique, incidents et exercices : {}", l.libelle)
                    on_click=Callback::new(move |_| historique.update(|o| *o = !*o))
                >
                    {move || if historique.get() { "Masquer l'historique" } else { "Historique et exercices" }}
                </Bouton>
            </div>
            {gerer.then(|| view! { <AvisLigne ligne=l.id ecriture=ecriture/> })}
            {move || ouverte.get().then(|| view! { <DetailLigne l=l.clone() gerer=gerer ecriture=ecriture/> })}
            {move || historique.get().then(|| view! { <super::historique::HistoriqueLigne ligne=ligne gerer=gerer/> })}
        </li>
    }
}

#[component]
fn DetailLigne(l: LigneDto, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let lid = l.id;
    let jour = RwSignal::new(aujourdhui().to_string());
    let arret = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let mut opts = vec![(String::new(), "Tous les arrêts".to_string())];
    opts.extend(
        l.arrets
            .iter()
            .map(|a| (a.id.to_string(), a.libelle.clone())),
    );
    let montees = LocalResource::new(move || {
        let (j, a, _) = (jour.get(), arret.get(), version.get());
        async move {
            let Some(d) = lire_date(&j) else {
                return Ok((Vec::new(), Default::default(), false));
            };
            let arret = Uuid::parse_str(&a).ok();
            let m = session::client()
                .transports_montees(lid, &d.to_string(), arret)
                .await?;
            let noms = libelles_eleves(m.iter().map(|x| x.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((m, noms, true))
        }
    });
    let noms_arrets: Vec<(Uuid, String)> =
        l.arrets.iter().map(|a| (a.id, a.libelle.clone())).collect();
    view! {
        <div class="per-section">
            <h3 class="vs-section-titre">"Qui monte"</h3>
            <ChampTexte id=format!("tr-jour-{lid}") libelle="Jour" valeur=jour genre="date"/>
            <Selection id=format!("tr-arret-{lid}") libelle="Arrêt de montée" valeur=arret options=opts/>
            {move || match montees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| montees.refetch())/> }.into_any(),
                Some(Ok((_, _, false))) => view! { <p class="texte-attenue">"Saisissez un jour valide."</p> }.into_any(),
                Some(Ok((m, _, _))) if m.is_empty() => view! { <EtatVide titre="Personne ne monte" message="Aucun abonnement actif ce jour-là."/> }.into_any(),
                Some(Ok((m, noms, _))) => {
                    let na = noms_arrets.clone();
                    let nom_arret = move |id: Uuid| na.iter().find(|(a, _)| *a == id).map(|(_, n)| n.clone()).unwrap_or_default();
                    view! {
                        <p role="status">{format!("{} élève{}", m.len(), if m.len() > 1 { "s" } else { "" })}</p>
                        <ul class="per-liste">
                            {m.into_iter().map(|x| view! {
                                <li class="per-ligne">
                                    <strong>{nom_eleve(&noms, x.eleve_id)}</strong>
                                    <span>{format!("{} → {}", nom_arret(x.arret_montee_id), nom_arret(x.arret_descente_id))}</span>
                                    {gerer.then(|| {
                                        let ab = x.abonnement_id;
                                        view! {
                                            <Bouton
                                                variante=Variante::Danger
                                                libelle_accessible="Signaler que cet élève n'est pas monté ce matin"
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().transports_non_monte(ab, "matin").await?;
                                                        Ok("Famille et vie scolaire prévenues (matin).".to_string())
                                                    });
                                                })
                                            >
                                                "Pas monté ce matin"
                                            </Bouton>
                                            <Bouton
                                                variante=Variante::Danger
                                                libelle_accessible="Signaler que cet élève n'est pas monté ce soir"
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().transports_non_monte(ab, "soir").await?;
                                                        Ok("Famille et vie scolaire prévenues (soir).".to_string())
                                                    });
                                                })
                                            >
                                                "Pas monté ce soir"
                                            </Bouton>
                                        }
                                    })}
                                    {gerer.then(|| {
                                        let ab = x.abonnement_id;
                                        view! {
                                            <Bouton
                                                variante=Variante::Discret
                                                libelle_accessible="Clore cet abonnement aujourd'hui"
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().transports_clore(ab, &aujourdhui().to_string()).await?;
                                                        version.update(|v| *v += 1);
                                                        Ok("Abonnement clos à la date du jour.".to_string())
                                                    });
                                                })
                                            >
                                                "Clore"
                                            </Bouton>
                                        }
                                    })}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {gerer.then(|| view! { <Abonner l=l.clone() ecriture=ecriture version=version/> })}
        </div>
    }
}

#[component]
fn Abonner(l: LigneDto, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let lid = l.id;
    let choix = RwSignal::new(None::<(Uuid, String)>);
    let montee = RwSignal::new(
        l.arrets
            .first()
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let descente = RwSignal::new(
        l.arrets
            .last()
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let du = RwSignal::new(aujourdhui().to_string());
    let opts: Vec<(String, String)> = l
        .arrets
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect();
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |_| {
        let Some((eleve, nom)) = choix.get_untracked() else {
            return;
        };
        let (Ok(m), Ok(d)) = (
            Uuid::parse_str(&montee.get_untracked()),
            Uuid::parse_str(&descente.get_untracked()),
        ) else {
            erreur.set(Some("Choisissez les deux arrêts.".into()));
            return;
        };
        let Some(debut) = lire_date(&du.get_untracked()) else {
            erreur.set(Some("Date de début invalide.".into()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let corps = json!({ "eleve_id": eleve, "arret_montee_id": m, "arret_descente_id": d, "du": debut });
            session::client().transports_abonner(lid, corps).await?;
            choix.set(None);
            version.update(|v| *v += 1);
            Ok(format!("{nom} est abonné."))
        });
    };
    view! {
        <h3 class="vs-section-titre">"Abonner un élève"</h3>
        <RechercheEleve
            id=format!("tr-recherche-{lid}")
            libelle="Rechercher un élève"
            action="Abonner"
            on_choisir=Callback::new(move |c| choix.set(Some(c)))
        />
        {move || choix.get().map(|(_, nom)| view! { <p>{format!("Élève choisi : {nom}")}</p> })}
        <Selection id=format!("tr-montee-{lid}") libelle="Monte à" valeur=montee options=opts.clone()/>
        <Selection id=format!("tr-descente-{lid}") libelle="Descend à" valeur=descente options=opts/>
        <ChampTexte id=format!("tr-du-{lid}") libelle="À partir du" valeur=du genre="date"/>
        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
        <Bouton
            variante=Variante::Primaire
            desactive=Signal::derive(move || choix.get().is_none())
            en_cours=ecriture.en_cours
            on_click=Callback::new(envoyer)
        >
            "Abonner (du lundi au vendredi)"
        </Bouton>
    }
}

#[component]
fn NouvelleLigne(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let organisateur = RwSignal::new("region".to_string());
    let arrets = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (c, l) = (code.get_untracked(), libelle.get_untracked());
        if c.trim().is_empty() || l.trim().is_empty() {
            erreur.set(Some("Le code et le libellé sont obligatoires.".into()));
            return;
        }
        match arrets_depuis_texte(&arrets.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(a) => {
                erreur.set(None);
                let corps = json!({ "code": c.trim(), "libelle": l.trim(), "organisateur": organisateur.get_untracked(), "arrets": a });
                ecriture.lancer(async move {
                    session::client().transports_creer_ligne(corps).await?;
                    Ok("Ligne créée.".to_string())
                });
            }
        }
    };
    view! {
        <section class="per-section" aria-labelledby="tr-nouvelle">
            <h2 id="tr-nouvelle" class="vs-section-titre">"Nouvelle ligne"</h2>
            <form class="per-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id="tr-code" libelle="Code (minuscules, chiffres, _)" valeur=code requis=true/>
                <ChampTexte id="tr-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <Selection id="tr-organisateur" libelle="Organisateur" valeur=organisateur options=options(&ORGANISATEURS)/>
                <ZoneTexte
                    id="tr-arrets"
                    libelle="Arrêts, un par ligne, dans l'ordre du trajet"
                    valeur=arrets
                    aide="Format : Libellé ; heure du matin ; heure du soir (heures facultatives, HH:MM). Deux arrêts au moins."
                    requis=true
                />
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <div><Bouton soumettre=true en_cours=ecriture.en_cours>"Créer la ligne"</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn Import(ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let apercu = RwSignal::new(None::<ResultatImportDto>);
    let lancer = move |sans_ecrire: bool| match lignes_import_depuis_texte(&texte.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(l) => {
            erreur.set(None);
            ecriture.lancer(async move {
                let r = session::client()
                    .transports_importer(l, sans_ecrire)
                    .await?;
                let msg = if sans_ecrire {
                    format!(
                        "Aperçu : {} acceptées, {} refusées. Rien n'est enregistré.",
                        r.acceptees, r.refusees
                    )
                } else {
                    format!(
                        "Import fait : {} abonnements créés, {} lignes refusées.",
                        r.acceptees, r.refusees
                    )
                };
                apercu.set(Some(r));
                Ok(msg)
            });
        }
    };
    view! {
        <section class="per-section" aria-labelledby="tr-import">
            <h2 id="tr-import" class="vs-section-titre">"Importer des abonnements"</h2>
            <ZoneTexte
                id="tr-import-texte"
                libelle="Une ligne par abonnement"
                valeur=texte
                aide="Format : code de ligne ; identifiant de l'élève ; ordre d'arrêt de montée ; ordre d'arrêt de descente ; début (AAAA-MM-JJ) ; fin facultative."
            />
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <div class="per-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>"Aperçu"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(false))>"Importer"</Bouton>
            </div>
            {move || apercu.get().map(|r| view! {
                <ul class="per-liste" aria-label="Résultat ligne par ligne">
                    {r.lignes.iter().filter(|x| !x.acceptee).map(|x| view! {
                        <li class="per-refus">
                            {format!("Ligne {} : {}", x.rang, libelle_refus_import(x.refus.as_deref().unwrap_or("")))}
                        </li>
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
}

const NATURES_AVIS: [(&str, &str); 5] = [
    ("annulee", "Ligne annulée"),
    ("retard", "Retard"),
    ("greve", "Grève"),
    ("intemperies", "Intempéries"),
    ("deviation", "Déviation"),
];

/// Prévenir les familles abonnées (T1) : un avis par ligne, jour et nature ; le serveur refuse un doublon.
#[component]
fn AvisLigne(ligne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("annulee".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let minutes = RwSignal::new("15".to_string());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |_| {
        let Some(j) = lire_date(&jour.get_untracked()) else {
            erreur.set(Some("Jour invalide.".into()));
            return;
        };
        let n = nature.get_untracked();
        let retard = if n == "retard" {
            match minutes.get_untracked().trim().parse::<i16>() {
                Ok(m) if (1..=480).contains(&m) => Some(m),
                _ => {
                    erreur.set(Some("Le retard doit être de 1 à 480 minutes.".into()));
                    return;
                }
            }
        } else {
            None
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let a = session::client()
                .transports_avis(ligne, &n, Some(&j.to_string()), retard)
                .await?;
            Ok(format!(
                "Avis envoyé : {} famille{} prévenue{}.",
                a.familles_prevenues,
                if a.familles_prevenues > 1 { "s" } else { "" },
                if a.familles_prevenues > 1 { "s" } else { "" }
            ))
        });
    };
    view! {
        <div class="per-section">
            <h3 class="vs-section-titre">"Prévenir les familles"</h3>
            <Selection id=format!("tr-avis-nature-{ligne}") libelle="Nature de l'avis" valeur=nature options=options(&NATURES_AVIS)/>
            <ChampTexte id=format!("tr-avis-jour-{ligne}") libelle="Jour" valeur=jour genre="date"/>
            {move || (nature.get() == "retard").then(|| view! {
                <ChampTexte id=format!("tr-avis-min-{ligne}") libelle="Retard (minutes)" valeur=minutes genre="number"/>
            })}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer l'avis"</Bouton>
        </div>
    }
}

pub(super) fn libelle_perturbation(nature: &str, minutes: Option<i16>) -> String {
    match nature {
        "annulee" => "ligne annulée".to_string(),
        "retard" => format!("retard d'environ {} min", minutes.unwrap_or(0)),
        "greve" => "grève".to_string(),
        "intemperies" => "intempéries".to_string(),
        "deviation" => "déviation".to_string(),
        _ => "perturbation".to_string(),
    }
}
