//! `/web/bourses/fonds` : fonds social et fonds des cantines (droit `bourses.gerer`, jugé par le serveur) : plafond annuel,
//! dépôt des demandes, passage en commission, accord, refus et annulation motivés par un code. La vue « commission » ne montre
//! que la référence opaque, la cible et les montants : jamais l'élève.

use chrono::NaiveDate;
use ent_web_api::{ApiError, DemandeFonds, DemandeFondsCommission, FiltreListeEleves, FondsBourse};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    centimes_borne, compte_retenu, euros, libelle_statut_fonds, options_comptes,
    pourcentage_engage, ton_statut_fonds, CIBLES_FONDS, MOTIFS_FONDS,
};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_FONDS: &str = "/web/bourses/fonds";

const PLAFOND_MAX: i64 = 100_000_000;
const DEMANDE_MAX: i64 = 5_000_000;

#[component]
pub fn PageFondsSocial() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Fonds social"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Fonds social et fonds des cantines".to_string()
            sous_titre="Plafond annuel, demandes, commission pseudonymisée et décisions. Chaque geste est gardé à l'historique.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let fonds = LocalResource::new(|| async { session::client().bourses_fonds().await });
    let choisi = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fonds.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p><a href="/web/bourses">"← Bourses nationales"</a></p>
        {move || match fonds.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des fonds…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de gérer les bourses."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fonds.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Fonds liste=l choisi=choisi ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Fonds(liste: Vec<FondsBourse>, choisi: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    if choisi.get_untracked().is_empty() {
        if let Some(f) = liste.first() {
            choisi.set(f.id.to_string());
        }
    }
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|f| {
            (
                f.id.to_string(),
                format!(
                    "{} — {} ({})",
                    f.annee_scolaire, f.libelle, f.nature_libelle
                ),
            )
        })
        .collect();
    view! {
        <section class="fgc-section" aria-labelledby="brs-fonds">
            <h2 id="brs-fonds" class="vs-section-titre">"Fonds"</h2>
            {if options.is_empty() {
                view! { <EtatVide titre="Aucun fonds" message="Créez le fonds de l'année pour recevoir des demandes."/> }.into_any()
            } else {
                view! { <Selection id="brs-fonds-choix" libelle="Fonds" valeur=choisi options=options/> }.into_any()
            }}
            <NouveauFonds ecriture=ecriture/>
        </section>
        {move || {
            let courant = liste.iter().find(|f| f.id.to_string() == choisi.get()).cloned();
            courant.map(|f| view! { <FondsCourant fonds=f ecriture=ecriture/> })
        }}
    }
}

#[component]
fn NouveauFonds(ecriture: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let nature = RwSignal::new("social".to_string());
    let libelle = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match centimes_borne(&plafond.get_untracked(), PLAFOND_MAX) {
            Err(_) => erreur.set(Some(
                "Plafond en euros, par exemple 12000 ou 12000,50 (au plus 1 000 000 €)."
                    .to_string(),
            )),
            Ok(c) => {
                erreur.set(None);
                let (a, n, l) = (
                    annee.get_untracked(),
                    nature.get_untracked(),
                    libelle.get_untracked(),
                );
                ecriture.lancer(async move {
                    let f = session::client()
                        .bourses_creer_fonds(a.trim(), &n, l.trim(), c)
                        .await?;
                    Ok(format!("{} créé.", f.nature_libelle))
                });
            }
        }
    };
    let natures = vec![
        ("social".to_string(), "Fonds social".to_string()),
        (
            "cantine".to_string(),
            "Fonds des cantines (restauration seulement)".to_string(),
        ),
    ];
    view! {
        <details>
            <summary>"Nouveau fonds"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="brs-fonds-annee" libelle="Année scolaire" valeur=annee aide="Au format 2026-2027." requis=true/>
                <Selection id="brs-fonds-nature" libelle="Nature" valeur=nature options=natures/>
                <ChampTexte id="brs-fonds-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="brs-fonds-plafond" libelle="Plafond annuel (€)" valeur=plafond inputmode="decimal" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer le fonds"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn FondsCourant(fonds: FondsBourse, ecriture: Ecriture) -> impl IntoView {
    let id = fonds.id;
    let part = pourcentage_engage(fonds.accorde_centimes, fonds.plafond_annuel_centimes);
    let vue = RwSignal::new("gestion".to_string());
    let statut = RwSignal::new(String::new());
    let liste_gestion = LocalResource::new(move || {
        let s = statut.get();
        async move { session::client().bourses_fonds_demandes(id, &s).await }
    });
    let liste_commission = LocalResource::new(move || {
        let s = statut.get();
        async move { session::client().bourses_fonds_commission(id, &s).await }
    });
    // Un geste recharge les fonds (plafond restant) : la page entière se reconstruit avec des listes fraîches.
    let ecriture_liste = ecriture;
    let vues = vec![
        ("gestion".to_string(), "Gestion (avec identité)".to_string()),
        (
            "commission".to_string(),
            "Commission (pseudonymisée)".to_string(),
        ),
    ];
    let filtres: Vec<(String, String)> = [
        ("", "Toutes"),
        ("deposee", "Déposées"),
        ("commission", "En commission"),
        ("accordee", "Accordées"),
        ("refusee", "Refusées"),
        ("annulee", "Annulées"),
    ]
    .iter()
    .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
    .collect();
    view! {
        <section class="fgc-section" aria-labelledby="brs-fonds-detail">
            <h2 id="brs-fonds-detail" class="vs-section-titre">{format!("{} {}", fonds.libelle, fonds.annee_scolaire)}</h2>
            <p>"Plafond annuel : "<strong>{euros(fonds.plafond_annuel_centimes)}</strong>
               " · accordé : "<strong>{euros(fonds.accorde_centimes)}</strong>
               " · reste : "<strong>{euros(fonds.reste_centimes)}</strong>
               " · en attente de décision : "{euros(fonds.en_attente_centimes)}</p>
            <progress max="100" value=part.to_string() aria-label="Part du plafond accordée">{format!("{part} %")}</progress>
            <Plafond fonds=fonds.clone() ecriture=ecriture_liste/>
            <Commission fonds=fonds.id ecriture=ecriture_liste/>
            <Deliberations fonds=fonds.id cantine=fonds.nature == "cantine" plafond=fonds.plafond_annuel_centimes ecriture=ecriture_liste/>
            <Deposer fonds=fonds.id cantine=fonds.nature == "cantine" ecriture=ecriture_liste/>
            <Selection id="brs-fonds-vue" libelle="Vue" valeur=vue options=vues/>
            <Selection id="brs-fonds-filtre" libelle="Afficher" valeur=statut options=filtres/>
            {move || if vue.get() == "commission" {
                match liste_commission.get() {
                    None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste_commission.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande ne correspond."/> }.into_any(),
                    Some(Ok(l)) => l.into_iter().map(|d| view! { <LigneCommission demande=d/> }).collect_view().into_any(),
                }
            } else {
                match liste_gestion.get() {
                    None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste_gestion.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande ne correspond."/> }.into_any(),
                    Some(Ok(l)) => l.into_iter().map(|d| view! { <Demande demande=d ecriture=ecriture_liste/> }).collect_view().into_any(),
                }
            }}
        </section>
    }
}

#[component]
fn Plafond(fonds: FondsBourse, ecriture: Ecriture) -> impl IntoView {
    let id = fonds.id;
    let plafond = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match centimes_borne(&plafond.get_untracked(), PLAFOND_MAX) {
            Err(_) => erreur.set(Some("Plafond en euros, au plus 1 000 000 €.".to_string())),
            Ok(c) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().bourses_plafond_fonds(id, c).await?;
                    Ok("Plafond modifié.".to_string())
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Modifier le plafond"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("brs-plafond-{id}") libelle="Nouveau plafond annuel (€)" valeur=plafond inputmode="decimal" requis=true
                    aide="Jamais en dessous du total déjà accordé."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le plafond"</Bouton>
                </div>
            </form>
        </details>
    }
}

/// Membres de la commission (comptes existants) et journal de leurs lectures : le serveur juge le droit.
#[component]
fn Commission(fonds: Uuid, ecriture: Ecriture) -> impl IntoView {
    let membres =
        LocalResource::new(
            move || async move { session::client().bourses_fonds_membres(fonds).await },
        );
    let journal = LocalResource::new(move || async move {
        session::client()
            .bourses_consultations_commission(fonds)
            .await
    });
    let recherche = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let candidats = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().bourses_chercher_comptes(&q).await
        }
    });
    // Un compte choisi dans une liste précédente ne survit pas à une nouvelle recherche.
    Effect::new(move |_| {
        recherche.track();
        compte.set(String::new());
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let affiches = candidats
            .get_untracked()
            .and_then(Result::ok)
            .unwrap_or_default();
        let Some(u) = compte_retenu(&compte.get_untracked(), &affiches) else {
            erreur.set(Some("Choisissez un compte dans la liste.".to_string()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().bourses_ajouter_membre(fonds, u).await?;
            membres.refetch();
            Ok("Membre désigné.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Membres de la commission"</summary>
            <p>"Un membre doit déjà avoir un compte. Il lit la vue pseudonymisée (jamais l'élève), sans export ; chaque lecture est journalisée."</p>
            {move || match membres.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des membres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun membre" message="Aucun membre n'est désigné pour ce fonds."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|m| {
                            let actif = m.fin.is_none();
                            let id = m.id;
                            view! {
                                <li>
                                    {format!("{} depuis le {}", m.libelle, m.debut.format("%d/%m/%Y"))}
                                    {m.fin.map(|f| format!(" — retiré le {}", f.format("%d/%m/%Y")))}
                                    {actif.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().bourses_retirer_membre(id).await?;
                                                membres.refetch();
                                                Ok("Membre retiré.".to_string())
                                            }))>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("brs-membre-q-{fonds}") libelle="Rechercher un compte" valeur=recherche aide="Au moins deux lettres du nom ou du courriel."/>
                {move || match candidats.get() {
                    Some(Ok(l)) if !l.is_empty() => {
                        let options = options_comptes(&l);
                        view! { <Selection id=format!("brs-membre-c-{fonds}") libelle="Compte" valeur=compte options=options requis=true/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Désigner le membre"</Bouton>
                </div>
            </form>
            <h3>"Lectures de la commission"</h3>
            {move || match journal.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>
                        {l.into_iter().take(20).map(|c| view! {
                            <li>{format!("{} — {} — {} demande(s) lue(s)", c.cree_le.format("%d/%m/%Y %H:%M"), c.libelle, c.nb_lignes)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </details>
    }
}

/// Délibérations du conseil d'administration : exigées avant tout accord sur le fonds des cantines (le serveur tranche).
#[component]
fn Deliberations(fonds: Uuid, cantine: bool, plafond: i64, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().bourses_fonds_deliberations(fonds).await
    });
    let numero = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let vote = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(d), Ok(c)) = (
            date.get_untracked().parse::<NaiveDate>(),
            centimes_borne(&vote.get_untracked(), PLAFOND_MAX),
        ) else {
            erreur.set(Some("Date de séance (AAAA-MM-JJ) et plafond voté en euros (au plus 1 000 000 €) à vérifier.".to_string()));
            return;
        };
        let n = numero.get_untracked();
        if n.trim().is_empty() {
            erreur.set(Some("Indiquez le numéro de la délibération.".to_string()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            let v = session::client()
                .bourses_enregistrer_deliberation(fonds, n.trim(), d, c)
                .await?;
            liste.refetch();
            Ok(format!("Délibération {} enregistrée.", v.numero))
        });
    };
    view! {
        <details open=cantine>
            <summary>"Délibérations du conseil d'administration"</summary>
            {cantine.then(|| view! {
                <p>"Le fonds des cantines n'accorde rien sans délibération votant un plafond d'au moins "
                   <strong>{euros(plafond)}</strong>"."</p>
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des délibérations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune délibération" message="Aucune délibération n'est enregistrée pour ce fonds."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|d| view! {
                            <li>{format!("{} — séance du {} — plafond voté {}", d.numero, d.seance_le.format("%d/%m/%Y"), euros(d.plafond_vote_centimes))}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("brs-delib-n-{fonds}") libelle="Numéro de la délibération" valeur=numero requis=true/>
                <ChampTexte id=format!("brs-delib-d-{fonds}") libelle="Date de la séance" valeur=date aide="Au format 2026-11-20." requis=true/>
                <ChampTexte id=format!("brs-delib-v-{fonds}") libelle="Plafond voté (€)" valeur=vote inputmode="decimal" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la délibération"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Deposer(fonds: Uuid, cantine: bool, ecriture: Ecriture) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let cible = RwSignal::new("restauration".to_string());
    let montant = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let candidats = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            let f = FiltreListeEleves {
                q,
                limite: 10,
                ..Default::default()
            };
            session::client().eleves_liste(&f).await.map(|r| r.eleves)
        }
    });
    // Une nouvelle recherche oublie l'élève choisi.
    Effect::new(move |_| {
        recherche.track();
        eleve.set(String::new());
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        match centimes_borne(&montant.get_untracked(), DEMANDE_MAX) {
            Err(_) => erreur.set(Some("Montant en euros, au plus 50 000 €.".to_string())),
            Ok(c) => {
                erreur.set(None);
                let cb = if cantine {
                    "restauration".to_string()
                } else {
                    cible.get_untracked()
                };
                ecriture.lancer(async move {
                    session::client()
                        .bourses_deposer_demande_fonds(fonds, e, &cb, c)
                        .await?;
                    Ok("Demande déposée.".to_string())
                });
            }
        }
    };
    let cibles: Vec<(String, String)> = CIBLES_FONDS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <details>
            <summary>"Déposer une demande"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="brs-fd-q" libelle="Rechercher l'élève" valeur=recherche aide="Au moins deux lettres du nom ou du prénom."/>
                {move || match candidats.get() {
                    Some(Ok(l)) if !l.is_empty() => {
                        let options = std::iter::once((String::new(), "Choisir un élève".to_string()))
                            .chain(l.into_iter().map(|e| (e.id.to_string(), format!("{} {} {}", e.prenom, e.nom, e.classe.unwrap_or_default()))))
                            .collect();
                        view! { <Selection id="brs-fd-eleve" libelle="Élève" valeur=eleve options=options requis=true/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                {if cantine {
                    view! { <p>"Le fonds des cantines ne finance que la restauration."</p> }.into_any()
                } else {
                    view! { <Selection id="brs-fd-cible" libelle="Dépense visée" valeur=cible options=cibles/> }.into_any()
                }}
                <ChampTexte id="brs-fd-montant" libelle="Montant demandé (€)" valeur=montant inputmode="decimal" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Déposer la demande"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn LigneCommission(demande: DemandeFondsCommission) -> impl IntoView {
    view! {
        <article class="pile carte">
            <h3>{demande.reference.clone()}" "<Badge libelle=libelle_statut_fonds(&demande.statut) ton=ton_statut_fonds(&demande.statut)/></h3>
            <p>{demande.cible_libelle.clone()}" · demandé : "<strong>{euros(demande.montant_demande_centimes)}</strong></p>
            {demande.montant_accorde_centimes.map(|m| view! { <p>"Accordé : "<strong>{euros(m)}</strong></p> })}
            {demande.motif_libelle.clone().map(|m| view! { <p>"Motif : "{m}</p> })}
        </article>
    }
}

#[component]
fn Demande(demande: DemandeFonds, ecriture: Ecriture) -> impl IntoView {
    let (id, version) = (demande.id, demande.version);
    let statut = demande.statut.clone();
    let ouverte = matches!(statut.as_str(), "deposee" | "commission");
    view! {
        <article class="pile carte">
            <h3>
                {format!("{} {}", demande.eleve_prenom, demande.eleve_nom)}" · "{demande.reference.clone()}" "
                <Badge libelle=libelle_statut_fonds(&statut) ton=ton_statut_fonds(&statut)/>
            </h3>
            <p>{demande.cible_libelle.clone()}" · demandé : "<strong>{euros(demande.montant_demande_centimes)}</strong></p>
            {demande.montant_accorde_centimes.map(|m| view! { <p>"Accordé : "<strong>{euros(m)}</strong></p> })}
            {demande.motif_libelle.clone().map(|m| view! { <p>"Motif : "{m}</p> })}
            {(statut == "deposee").then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().bourses_demande_en_commission(id, version).await?;
                            Ok("Demande transmise à la commission.".to_string())
                        });
                    })>"Passer en commission"</Bouton>
                </div>
            })}
            {(statut == "commission").then(|| view! { <Accord id=id version=version demande=demande.montant_demande_centimes ecriture=ecriture/> })}
            {ouverte.then(|| view! { <Motiver id=id version=version ecriture=ecriture/> })}
            <Stages id=id/>
        </article>
    }
}

/// Jours et lieux de stage, lus à la demande, pour instruire une aide aux frais.
#[component]
fn Stages(id: Uuid) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let stages = LocalResource::new(move || {
        let demandes = ouvert.get();
        async move {
            if demandes {
                session::client().bourses_demande_stages(id).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <details on:toggle=move |_| ouvert.set(true)>
            <summary>"Stages de l'élève"</summary>
            {move || match stages.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun stage sur les douze derniers mois."</p> }.into_any(),
                Some(Ok(Some(l))) => view! { <ul>{l.into_iter().map(|s| view! {
                    <li>{format!("Du {} au {} : {} jour(s){}", s.du.format("%d/%m/%Y"), s.au.format("%d/%m/%Y"), s.jours,
                        s.commune.map(|c| format!(", à {} {c}", s.code_postal.unwrap_or_default())).unwrap_or_default())}</li>
                }).collect_view()}</ul> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| stages.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </details>
    }
}

#[component]
fn Accord(id: Uuid, version: i32, demande: i64, ecriture: Ecriture) -> impl IntoView {
    let montant = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match centimes_borne(&montant.get_untracked(), demande) {
            Err(_) => erreur.set(Some(format!(
                "Montant en euros, au plus le montant demandé ({}).",
                euros(demande)
            ))),
            Ok(c) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .bourses_accorder_demande_fonds(id, version, c)
                        .await?;
                    Ok("Aide accordée.".to_string())
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Accorder"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("brs-fa-{id}") libelle="Montant accordé (€)" valeur=montant inputmode="decimal" requis=true
                    aide="Refusé si le plafond annuel du fonds serait dépassé."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Accorder l'aide"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Motiver(id: Uuid, version: i32, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new("situation_familiale".to_string());
    let lancer = move |annuler: bool| {
        let c = code.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .bourses_motiver_demande_fonds(id, annuler, version, &c)
                .await?;
            Ok(if annuler {
                "Demande annulée."
            } else {
                "Demande refusée."
            }
            .to_string())
        });
    };
    let codes: Vec<(String, String)> = MOTIFS_FONDS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <details>
            <summary>"Refuser ou annuler"</summary>
            <div class="fgc-formulaire">
                <Selection id=format!("brs-fm-{id}") libelle="Motif (code)" valeur=code options=codes
                    aide="Un code seulement : ni revenus ni éléments de santé."/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(false))>"Refuser"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>"Annuler la demande"</Bouton>
                </div>
            </div>
        </details>
    }
}
