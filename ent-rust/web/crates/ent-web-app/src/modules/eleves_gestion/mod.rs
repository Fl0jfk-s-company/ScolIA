//! **Gérer un élève** (`/web/eleves/{id}/gerer`) : les gestes du secrétariat et de l'internat.
//!
//! Identité (correction, changement d'état civil, usage), identifiants et badge, régime à une date d'effet, grille de repas, responsables
//! (coordonnées et adresse du foyer), sortie, et, pour l'internat, chambre. Chaque section ne
//! s'affiche qu'à qui détient le droit correspondant ; le serveur juge ensuite chaque geste. Les
//! groupes se composent depuis `/web/referentiel/groupes`.

pub mod modele;
pub mod modele_identite;

mod etat_civil;
mod identifiants;
mod internat;
mod responsables;

use ent_types::identifiants::AjouterIdentifiantBody;
use ent_types::identite::CorrigerIdentiteBody;
use ent_types::scolarite::ChangerRegimeSiteBody;
use ent_web_api::JoursGrille;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, Case, ChampTexte, Confirmation, EnTetePage, LienBouton, Niveau,
    Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::consultations_dossier::est_motif_requis;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    champs_identite, date, jours_lisibles, libelle_regime, options, SaisieIdentite, DEROGATIONS,
    MOTIFS_CORRECTION, REGIMES,
};

/// Droits qui ouvrent au moins une section.
pub const ACTIONS_DE_GESTION: [&str; 8] = [
    "eleves.identite.modifier",
    "eleves.identifiants.gerer",
    "eleves.badge.gerer",
    "eleves.scolarite.gerer",
    "eleves.gerer",
    "repas.gerer",
    "internat.gerer",
    "personnes.gerer",
];

#[component]
pub fn PageGererEleve() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Gérer un élève"/>
        {move || match id.get() {
            Some(id) => view! { <Gestion eleve=id/> }.into_any(),
            None => view! { <AccesRefuse message="Identifiant d'élève invalide."/> }.into_any(),
        }}
    }
}

#[component]
fn Gestion(eleve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let fiche =
        LocalResource::new(move || async move { session::client().eleve_fiche(eleve).await });
    let recharger = Callback::new(move |_| fiche.refetch());
    let a = move |action: &'static str| Signal::derive(move || moteur.get().a(action));
    let identite = a("eleves.identite.modifier");
    let identifiants = a("eleves.identifiants.gerer");
    let badge = a("eleves.badge.gerer");
    let scolarite = a("eleves.scolarite.gerer");
    let repas = a("repas.gerer");
    let sortie = a("eleves.gerer");
    let personnes = a("personnes.gerer");
    let internat = a("internat.gerer");
    // `None` tant que la fiche n'est pas lue ou si elle est refusée : aucun geste proposé. Un élève
    // sorti garde les corrections (identité, responsables), sans les gestes de scolarité.
    let sorti = Memo::new(move |_| match fiche.get() {
        Some(Ok(f)) => Some(f.status == "sorti"),
        _ => None,
    });
    view! {
        {move || match fiche.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de l'élève…"/> }.into_any(),
            Some(Err(e)) if est_motif_requis(&e) => view! {
                <Alerte niveau=Niveau::Info titre="Cet élève n'est pas dans votre périmètre.">
                    <p>"Ouvrez d'abord sa fiche : elle vous demandera le motif de la consultation."</p>
                    <p><a href=format!("{}/{eleve}", navigation::ELEVES)>"Ouvrir la fiche"</a></p>
                </Alerte>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(f)) => {
                let regime = f.regime.as_deref().map_or("non renseigné", libelle_regime).to_lowercase();
                let depart = (f.status == "sorti").then(|| match f.date_sortie {
                    Some(d) => format!("Cet élève a quitté l'établissement le {}.", d.format("%d/%m/%Y")),
                    None => "Cet élève a quitté l'établissement.".to_string(),
                });
                let prevu = f.date_sortie.filter(|_| f.status != "sorti")
                    .map(|d| format!("Départ prévu le {}.", d.format("%d/%m/%Y")));
                view! {
                    <EnTetePage
                        surtitre="Élève".to_string()
                        titre=format!("Gérer {} {}", f.prenom, f.nom)
                        sous_titre=format!("{} · régime {regime}", f.classe.clone().unwrap_or_else(|| "sans classe".into()))
                    >
                        <LienBouton href=format!("{}/{eleve}", navigation::ELEVES) variante=Variante::Secondaire>
                            "Retour à la fiche"
                        </LienBouton>
                    </EnTetePage>
                    {depart.map(|t| view! {
                        <Alerte niveau=Niveau::Info titre=t>
                            <p>"Seuls l'identité et les responsables restent modifiables."</p>
                        </Alerte>
                    })}
                    {prevu.map(|t| view! { <Alerte niveau=Niveau::Info titre=t/> })}
                }.into_any()
            }
        }}
        {move || sorti.get().map(|parti| view! {
            {move || identite.get().then(|| view! { <Identite eleve=eleve recharger=recharger/> })}
            {move || identite.get().then(|| view! { <etat_civil::ChangementEtatCivil eleve=eleve recharger=recharger/> })}
            {move || identite.get().then(|| view! { <etat_civil::NomUsage eleve=eleve recharger=recharger/> })}
            {move || (identifiants.get() || badge.get()).then(|| view! { <identifiants::Identifiants eleve=eleve/> })}
            {move || identite.get().then(|| view! { <EmailEleve eleve=eleve/> })}
            {move || (!parti && scolarite.get()).then(|| view! { <Regime eleve=eleve recharger=recharger/> })}
            {move || (!parti && repas.get()).then(|| view! { <Repas eleve=eleve/> })}
            {move || (!parti && internat.get()).then(|| view! { <internat::Chambre eleve=eleve/> })}
            {move || personnes.get().then(|| view! { <responsables::Responsables eleve=eleve/> })}
            {move || (!parti && sortie.get()).then(|| view! { <Sortie eleve=eleve recharger=recharger/> })}
        })}
    }
}

#[component]
fn Identite(eleve: Uuid, recharger: Callback<()>) -> impl IntoView {
    let champ = || RwSignal::new(String::new());
    let (nom, usage, prenoms, sexe, naissance, commune) =
        (champ(), champ(), champ(), champ(), champ(), champ());
    let (motif, texte, ine) = (champ(), champ(), champ());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let corriger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let saisie = SaisieIdentite {
            nom_naissance: nom.get_untracked(),
            nom_usage: usage.get_untracked(),
            prenoms: prenoms.get_untracked(),
            sexe: sexe.get_untracked(),
            date_naissance: naissance.get_untracked(),
            commune: commune.get_untracked(),
        };
        let champs = match champs_identite(&saisie) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        let code = motif.get_untracked();
        if code.is_empty() {
            return erreur.set(Some("Choisissez le motif de la correction.".into()));
        }
        let libre = texte.get_untracked();
        let body = CorrigerIdentiteBody {
            version_id: None,
            champs,
            motif_code: code,
            motif: (!libre.trim().is_empty()).then_some(libre),
            piece_document_id: None,
            source: None,
        };
        ecriture.lancer(async move {
            session::client().corriger_identite(eleve, &body).await?;
            for s in [nom, usage, prenoms, sexe, naissance, commune, motif, texte] {
                s.set(String::new());
            }
            Ok("Identité corrigée.".to_string())
        });
    };
    let enregistrer_ine = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let valeur = ine.get_untracked().trim().to_string();
        if valeur.is_empty() {
            return erreur.set(Some("Saisissez l'INE.".into()));
        }
        let body = AjouterIdentifiantBody {
            systeme: "INE".into(),
            valeur,
            provenance: None,
            valide_du: None,
            preuve_document_id: None,
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .ajouter_identifiant_eleve(eleve, &body)
                .await?;
            ine.set(String::new());
            Ok("INE enregistré.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="g-identite">
            <h2 id="g-identite">"Corriger l'identité"</h2>
            <p class="texte-attenue">"Ne remplissez que ce qui doit changer. L'ancienne valeur reste dans l'historique."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=corriger novalidate>
                <ChampTexte id="id-nom" libelle="Nom de naissance" valeur=nom autocomplete="off"/>
                <ChampTexte id="id-usage" libelle="Nom d'usage" valeur=usage autocomplete="off"/>
                <ChampTexte id="id-prenoms" libelle="Prénoms (séparés par des virgules)" valeur=prenoms autocomplete="off"/>
                <Selection id="id-sexe" libelle="Sexe" valeur=sexe
                    options=options("Ne pas changer", &[("F", "Féminin"), ("M", "Masculin")])/>
                <ChampTexte id="id-naissance" libelle="Date de naissance" valeur=naissance genre="date"/>
                <ChampTexte id="id-commune" libelle="Commune de naissance" valeur=commune autocomplete="off"/>
                <crate::noyau::adresse::SuggestionCommune commune=commune/>
                <Selection id="id-motif" libelle="Motif" valeur=motif options=options("Choisir…", &MOTIFS_CORRECTION) requis=true/>
                <ZoneTexte id="id-precision" libelle="Précision (obligatoire pour « Autre »)" valeur=texte/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Corriger"</Bouton>
            </form>
            <form class="pile" on:submit=enregistrer_ine novalidate>
                <ChampTexte id="id-ine" libelle="INE (identifiant national)" valeur=ine autocomplete="off"/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer l'INE"
                </Bouton>
            </form>
        </section>
    }
}

/// Adresse e-mail **propre** de l'élève (coordonnée du dossier, droit `eleves.identite.modifier`) :
/// modifier = enregistrer la nouvelle, puis retirer l'ancienne (qui reste à l'historique).
#[component]
fn EmailEleve(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().coordonnees_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let adresse = RwSignal::new(String::new());
    let remplacer = RwSignal::new(true);
    let notifications = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let emails = Signal::derive(move || {
        liste
            .get()
            .and_then(Result::ok)
            .unwrap_or_default()
            .into_iter()
            .filter(|c| c.type_ == "email" && (c.statut == "active" || c.statut == "proposee"))
            .collect::<Vec<_>>()
    });
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let valeur = adresse.get_untracked().trim().to_string();
        if !valeur.contains('@') {
            return erreur.set(Some("Saisissez une adresse e-mail complète.".into()));
        }
        let usages: Vec<String> = if notifications.get_untracked() {
            vec!["notifications".into()]
        } else {
            Vec::new()
        };
        let anciennes: Vec<Uuid> = if remplacer.get_untracked() {
            emails
                .get_untracked()
                .iter()
                .filter(|c| c.statut == "active")
                .map(|c| c.id)
                .collect()
        } else {
            Vec::new()
        };
        ecriture.lancer(async move {
            let client = session::client();
            // La nouvelle d'abord : une adresse refusée ne fait pas perdre l'ancienne.
            client.ajouter_email_eleve(eleve, &valeur, &usages).await?;
            for id in anciennes {
                client.retirer_coordonnee_eleve(id, "remplacee").await?;
            }
            adresse.set(String::new());
            Ok("Adresse e-mail enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="g-email">
            <h2 id="g-email">"E-mail de l'élève"</h2>
            <p class="texte-attenue">
                "Adresse propre de l'élève (pas celle des responsables). Elle reste « non vérifiée » tant que le code envoyé n'est pas confirmé. L'identifiant de connexion du compte n'est pas modifié ici."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des coordonnées…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(_)) if emails.get().is_empty() => view! { <p>"Aucune adresse enregistrée."</p> }.into_any(),
                Some(Ok(_)) => view! {
                    <ul class="ui-liste">
                        {emails.get().into_iter().map(|c| {
                            let id = c.id;
                            let etat = if c.statut == "proposee" {
                                "proposée par la famille"
                            } else if c.verifiee_le.is_some() {
                                "vérifiée"
                            } else {
                                "non vérifiée"
                            };
                            let libelle = format!("Retirer l'adresse {}", c.valeur);
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__titre">{c.valeur.clone()}</span>
                                    <span class="texte-attenue">{etat}</span>
                                    <Bouton variante=Variante::Discret libelle_accessible=libelle
                                        desactive=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().retirer_coordonnee_eleve(id, "erreur_de_saisie").await?;
                                            Ok("Adresse retirée.".to_string())
                                        }))>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=enregistrer novalidate>
                <ChampTexte id="em-adresse" libelle="Nouvelle adresse e-mail" valeur=adresse genre="email" autocomplete="off"/>
                <Case id="em-remplacer" libelle="Remplacer l'adresse actuelle" coche=remplacer/>
                <Case id="em-notifications" libelle="Utiliser pour les notifications" coche=notifications/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer l'adresse"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Regime(eleve: Uuid, recharger: Callback<()>) -> impl IntoView {
    let regime = RwSignal::new(String::new());
    let effet = RwSignal::new(String::new());
    let derogation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let version = RwSignal::new(0u32);
    let periodes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().periodes_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        recharger.run(());
    }));
    let changer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let valeur = regime.get_untracked();
        if valeur.is_empty() {
            return erreur.set(Some("Choisissez le nouveau régime.".into()));
        }
        let date_effet = match date(&effet.get_untracked(), "la date d'effet") {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let d = derogation.get_untracked();
        let body = ChangerRegimeSiteBody {
            valeur,
            date_effet,
            derogation: (!d.is_empty()).then_some(d),
        };
        ecriture.lancer(async move {
            session::client().changer_regime_date(eleve, &body).await?;
            Ok("Régime enregistré : la cantine, l'internat et la facturation suivent à la date d'effet.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="g-regime">
            <h2 id="g-regime">"Changer de régime"</h2>
            <p class="texte-attenue">
                "Entrer à l'internat ou en sortir se fait ici. Hors des dates autorisées par l'établissement, indiquez le motif de dérogation."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || {
                let jour = aujourdhui();
                periodes.get().and_then(Result::ok).unwrap_or_default().into_iter()
                    .filter(|p| p.kind == "regime" && p.date_debut > jour)
                    .map(|p| view! {
                        <p>{format!(
                            "Changement prévu : {} à partir du {}.",
                            libelle_regime(&p.valeur).to_lowercase(),
                            p.date_debut.format("%d/%m/%Y")
                        )}</p>
                    })
                    .collect_view()
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=changer novalidate>
                <Selection id="rg-valeur" libelle="Nouveau régime" valeur=regime options=options("Choisir…", &REGIMES) requis=true/>
                <ChampTexte id="rg-date" libelle="À partir du" valeur=effet genre="date" requis=true/>
                <Selection id="rg-derogation" libelle="Dérogation" valeur=derogation options=options("Aucune", &DEROGATIONS)/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Changer le régime"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Repas(eleve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let grilles = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().grilles_repas_eleve(eleve).await }
    });
    let activites = LocalResource::new(|| async { session::client().activites_repas().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let activite = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let jours = [
        ("lun", "Lundi", RwSignal::new(false)),
        ("mar", "Mardi", RwSignal::new(false)),
        ("mer", "Mercredi", RwSignal::new(false)),
        ("jeu", "Jeudi", RwSignal::new(false)),
        ("ven", "Vendredi", RwSignal::new(false)),
    ];
    let poser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let Ok(act) = activite.get_untracked().parse::<Uuid>() else {
            return erreur.set(Some("Choisissez le repas ou l'activité.".into()));
        };
        let date_debut = match date(&debut.get_untracked(), "la date de début") {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let choix = JoursGrille {
            lun: jours[0].2.get_untracked(),
            mar: jours[1].2.get_untracked(),
            mer: jours[2].2.get_untracked(),
            jeu: jours[3].2.get_untracked(),
            ven: jours[4].2.get_untracked(),
            sam: false,
            dim: false,
        };
        ecriture.lancer(async move {
            session::client()
                .poser_grille_repas(eleve, act, choix, date_debut)
                .await?;
            Ok("Grille de repas enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="g-repas">
            <h2 id="g-repas">"Repas et activités de la semaine"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match grilles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des grilles…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| grilles.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune grille : l'élève n'a aujourd'hui aucun droit au repas."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|g| {
                            let titre = g.activite_label.clone().unwrap_or_else(|| "Repas".into());
                            let periode = match g.date_fin {
                                Some(f) => format!("du {} au {}", g.date_debut.format("%d/%m/%Y"), f.format("%d/%m/%Y")),
                                None => format!("depuis le {}", g.date_debut.format("%d/%m/%Y")),
                            };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{titre}</span>
                                        <span class="ui-liste__detail">{format!("{} · {periode}", jours_lisibles(&g.jours))}</span>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=poser novalidate>
                {move || {
                    let lues = activites.get().and_then(Result::ok);
                    let vide = lues.as_ref().is_some_and(|l| !l.iter().any(|a| a.actif));
                    let liste = lues.unwrap_or_default();
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(liste.into_iter().filter(|a| a.actif).map(|a| (a.id.to_string(), a.libelle)));
                    view! {
                        <Selection id="rp-activite" libelle="Repas ou activité" valeur=activite options=o requis=true/>
                        {vide.then(|| view! {
                            <p class="texte-attenue">"Aucun repas ni activité n'est encore défini dans l'établissement."</p>
                        })}
                        {(vide && moteur.get().peut_gerer_repas()).then(|| view! {
                            <LienBouton href=navigation::REGLAGES_RESTAURATION.to_string() variante=Variante::Secondaire>
                                "Créer les repas et activités"
                            </LienBouton>
                        })}
                    }
                }}
                <fieldset>
                    <legend>"Jours inscrits"</legend>
                    <div class="ui-actions">
                        {jours.into_iter().map(|(code, libelle, coche)| view! {
                            <Case id=format!("rp-{code}") libelle=libelle coche=coche/>
                        }).collect_view()}
                    </div>
                </fieldset>
                <ChampTexte id="rp-debut" libelle="À partir du" valeur=debut genre="date" requis=true/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer la grille"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Sortie(eleve: Uuid, recharger: Callback<()>) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(recharger);
    let demander = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        if let Err(m) = date(&jour.get_untracked(), "la date de sortie") {
            return erreur.set(Some(m));
        }
        if motif.get_untracked().trim().is_empty() {
            return erreur.set(Some("Indiquez le motif de la sortie.".into()));
        }
        ouvert.set(true);
    };
    let confirmer = Callback::new(move |_| {
        ouvert.set(false);
        let Ok(d) = date(&jour.get_untracked(), "la date de sortie") else {
            return;
        };
        let texte = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .sortir_eleve(eleve, d, texte.trim())
                .await?;
            Ok("Sortie enregistrée.".to_string())
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="g-sortie">
            <h2 id="g-sortie">"Sortie de l'établissement"</h2>
            <p class="texte-attenue">"La cantine, l'internat, les accès et les documents suivent la date de sortie."</p>
            <p>
                <a href="/web/inscriptions#ins-departs">"Ce qui reste à faire pour les départs"</a>" · "
                <a href="/web/conservation/sorties">"Fermeture des accès"</a>
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=demander novalidate>
                <ChampTexte id="so-date" libelle="Date de sortie" valeur=jour genre="date" requis=true/>
                <ChampTexte id="so-motif" libelle="Motif" valeur=motif requis=true autocomplete="off"/>
                <Bouton variante=Variante::Danger soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer la sortie"
                </Bouton>
            </form>
            <Confirmation
                ouvert=ouvert
                id="so-confirmer"
                titre="Enregistrer la sortie ?"
                message="L'élève quittera l'établissement à la date indiquée, avec toutes les conséquences sur ses services et ses accès."
                libelle_confirmer="Enregistrer la sortie"
                danger=true
                on_confirmer=confirmer
            />
        </section>
    }
}
