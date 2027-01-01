//! `/web/bourses` : gestion des bourses par le personnel (droit `bourses.gerer`, jugé par le serveur) : campagnes, dossiers,
//! instruction, accord (échelon, montant annuel, mode de versement), refus et annulation motivés.

use chrono::NaiveDate;
use ent_web_api::{
    ApiError, CampagneBourse, DossierBourse, EcheanceBourse, FiltreListeEleves, LigneBaremeBourse,
    ReglageMontantsBourse,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::bareme::{BaremeCampagne, Relances};
use super::modele::{
    centimes_borne, centimes_depuis, echelon_max, euros, libelle_cycle, libelle_mode,
    libelle_statut_echeance, libelle_statut_personnel, montant_du_bareme, options,
    options_echelons, saisie_euros, ton_echeance, ton_statut, CYCLES, MOTIFS_CODES,
    NOMS_TRIMESTRES,
};
use super::pieces::PiecesDossier;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_BOURSES: &str = "/web/bourses";

#[component]
pub fn PageBoursesPersonnel() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Bourses"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Bourses".to_string()
            sous_titre="Campagnes, dossiers, instruction et décisions. Chaque geste est gardé à l'historique.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

/// Qui voit les montants, côté famille. Absent si la personne n'a pas le droit de gérer les bourses.
#[component]
fn MontantsAuxFamilles(ecriture: Ecriture) -> impl IntoView {
    let reglage =
        LocalResource::new(|| async { session::client().bourses_reglage_famille().await });
    view! {
        {move || reglage.get().and_then(Result::ok).map(|r| {
            let coche = RwSignal::new(r.montants_aux_titulaires);
            view! {
                <form class="fgc-section" aria-labelledby="brs-montants" on:submit=move |ev| {
                    ev.prevent_default();
                    let voulu = ReglageMontantsBourse { montants_aux_titulaires: coche.get_untracked() };
                    ecriture.lancer(async move {
                        session::client().bourses_regler_famille(voulu).await?;
                        Ok("Réglage enregistré.".to_string())
                    });
                }>
                    <h2 id="brs-montants" class="vs-section-titre">"Montants montrés aux familles"</h2>
                    <p>"Par défaut, seul le payeur voit l'échelon et les montants. Si deux foyers paient pour l'enfant, aucun parent ne les voit : ils diraient à l'un les ressources de l'autre."</p>
                    <Case id="brs-montants-titulaires" libelle="Montrer les montants à tous les payeurs et titulaires de l'autorité parentale" coche=coche desactive=Signal::derive(move || ecriture.en_cours.get())/>
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer"</Bouton>
                </form>
            }
        })}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let campagnes = LocalResource::new(|| async { session::client().bourses_campagnes().await });
    let choisie = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| campagnes.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p><a href=super::ADRESSE_VERSEMENTS>"Versements à faire, tous dossiers →"</a></p>
        <p><a href=super::ADRESSE_FONDS>"Fonds social et fonds des cantines →"</a></p>
        <p><a href=super::ADRESSE_AIDES>"Aides locales, quotient familial et pilotage →"</a></p>
        <MontantsAuxFamilles ecriture=ecriture/>
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de gérer les bourses."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Campagnes liste=l choisie=choisie ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Campagnes(
    liste: Vec<CampagneBourse>,
    choisie: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    if choisie.get_untracked().is_empty() {
        if let Some(c) = liste.first() {
            choisie.set(c.id.to_string());
        }
    }
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|c| {
            (
                c.id.to_string(),
                format!(
                    "{} — {}{}",
                    c.annee_scolaire,
                    c.libelle,
                    if c.close { " (close)" } else { "" }
                ),
            )
        })
        .collect();
    let active = liste
        .iter()
        .find(|c| c.id.to_string() == choisie.get_untracked())
        .cloned();
    view! {
        <section class="fgc-section" aria-labelledby="brs-campagnes">
            <h2 id="brs-campagnes" class="vs-section-titre">"Campagnes"</h2>
            {if options.is_empty() {
                view! { <EtatVide titre="Aucune campagne" message="Créez la campagne de l'année pour ouvrir des dossiers."/> }.into_any()
            } else {
                view! { <Selection id="brs-campagne" libelle="Campagne" valeur=choisie options=options/> }.into_any()
            }}
            <NouvelleCampagne ecriture=ecriture/>
        </section>
        {move || {
            let courante = liste.iter().find(|c| c.id.to_string() == choisie.get()).cloned().or_else(|| active.clone());
            courante.map(|c| view! { <Dossiers campagne=c ecriture=ecriture/> })
        }}
    }
}

#[component]
fn NouvelleCampagne(ecriture: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let ouverture = RwSignal::new(String::new());
    let cloture = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (o, c) = (
            ouverture.get_untracked().parse::<NaiveDate>(),
            cloture.get_untracked().parse::<NaiveDate>(),
        );
        let (Ok(o), Ok(c)) = (o, c) else {
            erreur.set(Some("Dates au format AAAA-MM-JJ.".to_string()));
            return;
        };
        erreur.set(None);
        let (a, l) = (annee.get_untracked(), libelle.get_untracked());
        ecriture.lancer(async move {
            let v = session::client()
                .bourses_creer_campagne(a.trim(), l.trim(), o, c)
                .await?;
            Ok(format!("Campagne {} créée.", v.annee_scolaire))
        });
    };
    view! {
        <details>
            <summary>"Nouvelle campagne"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="brs-annee" libelle="Année scolaire" valeur=annee aide="Au format 2026-2027." requis=true/>
                <ChampTexte id="brs-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="brs-ouverture" libelle="Ouverture" valeur=ouverture aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id="brs-cloture" libelle="Clôture prévue" valeur=cloture aide="AAAA-MM-JJ" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer la campagne"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Dossiers(campagne: CampagneBourse, ecriture: Ecriture) -> impl IntoView {
    let statut = RwSignal::new(String::new());
    let id = campagne.id;
    let liste = LocalResource::new(move || {
        let s = statut.get();
        async move { session::client().bourses_dossiers(id, &s).await }
    });
    let ecriture_liste = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let bareme =
        LocalResource::new(move || async move { session::client().bourses_bareme(id).await });
    let ecriture_bareme = Ecriture::nouveau(Callback::new(move |_| bareme.refetch()));
    let filtres: Vec<(String, String)> = [
        ("", "Tous"),
        ("demande", "Demandes"),
        ("instruction", "En instruction"),
        ("accordee", "Accordées"),
        ("refusee", "Refusées"),
        ("annulee", "Annulées"),
    ]
    .iter()
    .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
    .collect();
    let close = campagne.close;
    view! {
        <RetourEcriture ecriture=ecriture_liste/>
        <RetourEcriture ecriture=ecriture_bareme/>
        {move || bareme.get().and_then(|r| r.ok()).map(|l| view! {
            <BaremeCampagne campagne=id close=close lignes=l ecriture=ecriture_bareme/>
        })}
        {(!close).then(|| view! { <Relances campagne=id/> })}
        <section class="fgc-section" aria-labelledby="brs-dossiers">
            <h2 id="brs-dossiers" class="vs-section-titre">{format!("Dossiers {}", campagne.annee_scolaire)}</h2>
            {if close {
                view! { <Alerte niveau=Niveau::Info titre="Campagne close : plus de nouveau dossier, les dossiers en cours se décident."/> }.into_any()
            } else {
                view! {
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().bourses_clore_campagne(id).await?;
                                Ok("Campagne close.".to_string())
                            });
                        })>"Clore la campagne"</Bouton>
                    </div>
                    <OuvrirDossier campagne=id ecriture=ecriture_liste/>
                }.into_any()
            }}
            <Selection id="brs-filtre" libelle="Afficher" valeur=statut options=filtres/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun dossier" message="Aucun dossier ne correspond."/> }.into_any(),
                Some(Ok(l)) => {
                    let lignes = bareme.get().and_then(|r| r.ok()).unwrap_or_default();
                    l.into_iter().map(|d| view! { <Dossier dossier=d bareme=lignes.clone() ecriture=ecriture_liste/> }).collect_view().into_any()
                }
            }}
        </section>
    }
}

#[component]
fn OuvrirDossier(campagne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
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
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        let r = reference.get_untracked();
        ecriture.lancer(async move {
            let r = r.trim().to_string();
            session::client()
                .bourses_ouvrir_dossier(campagne, e, (!r.is_empty()).then_some(r.as_str()))
                .await?;
            Ok("Dossier ouvert.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ouvrir un dossier"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="brs-eleve-q" libelle="Rechercher l'élève" valeur=recherche aide="Au moins deux lettres du nom ou du prénom."/>
                {move || match candidats.get() {
                    Some(Ok(l)) if !l.is_empty() => {
                        let options = l.into_iter().map(|e| (e.id.to_string(), format!("{} {} {}", e.prenom, e.nom, e.classe.unwrap_or_default()))).collect();
                        view! { <Selection id="brs-eleve" libelle="Élève" valeur=eleve options=options requis=true/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                <ChampTexte id="brs-reference" libelle="Numéro de dossier de l'administration" valeur=reference aide="Facultatif."/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ouvrir le dossier"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Dossier(
    dossier: DossierBourse,
    bareme: Vec<LigneBaremeBourse>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ton = ton_statut(&dossier.statut);
    let (id, version) = (dossier.id, dossier.version);
    let ouvert = matches!(dossier.statut.as_str(), "demande" | "instruction");
    let annulable = ouvert || dossier.statut == "accordee";
    let instruire = dossier.statut == "demande";
    view! {
        <article class="pile carte">
            <h3>
                {dossier.reference_externe.clone().unwrap_or_else(|| format!("Dossier {}", &dossier.id.to_string()[..8]))}
                " "<Badge libelle=libelle_statut_personnel(&dossier.statut) ton=ton/>
            </h3>
            {dossier.cycle.as_deref().map(|c| view! { <p>"Cycle : "<strong>{libelle_cycle(c)}</strong></p> })}
            {dossier.echelon.map(|e| view! { <p>"Échelon "<strong>{e}</strong></p> })}
            {dossier.montant_annuel_centimes.map(|m| view! { <p>"Montant annuel : "<strong>{euros(m)}</strong></p> })}
            {dossier.mode_versement.as_deref().map(|m| view! { <p>{libelle_mode(m)}</p> })}
            {dossier.motif.clone().map(|m| view! { <p>"Motif : "{m}</p> })}
            <div class="fgc-actions">
                {instruire.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().bourses_instruire(id, version).await?;
                            Ok("Dossier en instruction.".to_string())
                        });
                    })>"Passer en instruction"</Bouton>
                })}
            </div>
            <PiecesDossier dossier=id ouvert=ouvert || dossier.statut == "accordee"/>
            {(dossier.statut == "accordee" && dossier.mode_versement.as_deref() == Some("famille"))
                .then(|| view! { <Echeances dossier=id/> })}
            {ouvert.then(|| view! { <Accord id=id version=version bareme=bareme.clone() ecriture=ecriture/> })}
            {(dossier.statut == "accordee").then(|| view! { <Primes dossier=id ecriture=ecriture/> })}
            {(dossier.statut == "refusee").then(|| view! { <Recours dossier=id ecriture=ecriture/> })}
            {(ouvert || annulable).then(|| view! { <Motiver id=id version=version annulable=dossier.statut == "accordee" ecriture=ecriture/> })}
        </article>
    }
}

#[component]
fn Accord(
    id: Uuid,
    version: i32,
    bareme: Vec<LigneBaremeBourse>,
    ecriture: Ecriture,
) -> impl IntoView {
    let cycle = RwSignal::new(String::new());
    let echelon = RwSignal::new("1".to_string());
    let montant = RwSignal::new(String::new());
    let mode = RwSignal::new("famille".to_string());
    let erreur = RwSignal::new(None::<String>);
    let bareme = StoredValue::new(bareme);
    // Montant du barème pour le cycle et l'échelon choisis (rien tant qu'aucun cycle n'est choisi).
    let propose = Memo::new(move |_| {
        let (c, e) = (cycle.get(), echelon.get().parse::<i16>().unwrap_or(0));
        if c.is_empty() {
            None
        } else {
            bareme.with_value(|l| montant_du_bareme(l, &c, e))
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = echelon.get_untracked().parse::<i16>() else {
            ecriture.manque("Choisissez l'échelon.");
            return;
        };
        let c = cycle.get_untracked();
        if !c.is_empty() && e > echelon_max(&c) {
            erreur.set(Some("Le collège compte trois échelons.".to_string()));
            return;
        }
        match centimes_depuis(&montant.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(cts) => {
                erreur.set(None);
                let m = mode.get_untracked();
                ecriture.lancer(async move {
                    let cycle = (!c.is_empty()).then_some(c.as_str());
                    session::client()
                        .bourses_accorder(id, version, e, cts, &m, cycle)
                        .await?;
                    Ok("Bourse accordée.".to_string())
                });
            }
        }
    };
    let echelons = options_echelons("");
    let mut cycles = vec![(String::new(), "Sans cycle (saisie libre)".to_string())];
    cycles.extend(options(&CYCLES));
    let modes = vec![
        ("famille".to_string(), "Versée à la famille".to_string()),
        ("deduction".to_string(), "Déduite de la facture".to_string()),
    ];
    view! {
        <details>
            <summary>"Accorder"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id=format!("brs-cyc-{id}") libelle="Cycle" valeur=cycle options=cycles aide="Avec un cycle, le serveur contrôle l'échelon (collège 1 à 3, lycée 1 à 6) et le montant du barème."/>
                <Selection id=format!("brs-ech-{id}") libelle="Échelon" valeur=echelon options=echelons/>
                <ChampTexte id=format!("brs-mt-{id}") libelle="Montant annuel (€)" valeur=montant inputmode="decimal" requis=true aide="Réparti en trois versements trimestriels."/>
                {move || match (cycle.get().is_empty(), propose.get()) {
                    (true, _) => ().into_any(),
                    (false, Some(c)) => view! {
                        <p>
                            "Barème : "<strong>{euros(c)}</strong>" "
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| montant.set(saisie_euros(c)))>"Reprendre ce montant"</Bouton>
                        </p>
                    }.into_any(),
                    (false, None) => view! { <p>"Aucune ligne du barème pour ce cycle et cet échelon : montant libre."</p> }.into_any(),
                }}
                <Selection id=format!("brs-mode-{id}") libelle="Versement" valeur=mode options=modes/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Accorder la bourse"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Motiver(id: Uuid, version: i32, annulable: bool, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let lancer = move |annuler: bool| {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            erreur.set(Some(
                "Le motif est obligatoire (une ligne, 300 caractères au plus).".to_string(),
            ));
            return;
        }
        erreur.set(None);
        let c = code.get_untracked();
        ecriture.lancer(async move {
            let code = (!c.is_empty()).then_some(c.as_str());
            session::client()
                .bourses_motiver(id, annuler, version, m.trim(), code)
                .await?;
            Ok(if annuler {
                "Dossier annulé."
            } else {
                "Dossier refusé."
            }
            .to_string())
        });
    };
    let codes: Vec<(String, String)> = MOTIFS_CODES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <details>
            <summary>{if annulable { "Annuler" } else { "Refuser ou annuler" }}</summary>
            <div class="fgc-formulaire">
                <ChampTexte id=format!("brs-motif-{id}") libelle="Motif (réservé au personnel)" valeur=motif requis=true
                    aide="Ni revenus ni éléments de santé : la famille ne lit que le motif codé."/>
                <Selection id=format!("brs-code-{id}") libelle="Motif lu par la famille" valeur=code options=codes/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    {(!annulable).then(|| view! {
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(false))>"Refuser"</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>"Annuler le dossier"</Bouton>
                </div>
            </div>
        </details>
    }
}

/// Échéances de versement d'un accord versé à la famille : génération (une fois), puis versement daté avec référence.
#[component]
fn Echeances(dossier: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().bourses_echeances(dossier).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="pile" aria-label="Versements à la famille">
            <h4>"Versements à la famille"</h4>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des versements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p>"Les trois versements trimestriels ne sont pas encore générés."</p>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().bourses_generer_echeances(dossier).await?;
                                Ok("Versements générés.".to_string())
                            });
                        })>"Générer les trois versements"</Bouton>
                    </div>
                }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|e| view! { <Echeance echeance=e ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
pub(super) fn Echeance(echeance: EcheanceBourse, ecriture: Ecriture) -> impl IntoView {
    let id = echeance.id;
    let nom = NOMS_TRIMESTRES
        .get((echeance.trimestre.max(1) - 1) as usize)
        .copied()
        .unwrap_or("Trimestre");
    let a_verser = echeance.statut == "prevue";
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let r = reference.get_untracked();
        let Ok(d) = date.get_untracked().parse::<NaiveDate>() else {
            erreur.set(Some("Date au format AAAA-MM-JJ.".to_string()));
            return;
        };
        if r.trim().is_empty() {
            erreur.set(Some(
                "La référence du versement est obligatoire (virement, chèque).".to_string(),
            ));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .bourses_verser_echeance(id, d, r.trim())
                .await?;
            Ok("Versement enregistré.".to_string())
        });
    };
    view! {
        <div class="carte">
            <p>
                <strong>{nom}</strong>" : "{euros(echeance.montant_centimes)}" "
                <Badge libelle=libelle_statut_echeance(&echeance.statut) ton=ton_echeance(&echeance.statut)/>
            </p>
            {echeance.versee_le.map(|d| view! {
                <p>"Versée le "{d.format("%d/%m/%Y").to_string()}{echeance.reference_versement.clone().map(|r| format!(" — {r}"))}</p>
            })}
            {a_verser.then(|| view! {
                <details>
                    <summary>"Enregistrer le versement"</summary>
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        <ChampTexte id=format!("brs-vdate-{id}") libelle="Date du versement" valeur=date aide="AAAA-MM-JJ" requis=true/>
                        <ChampTexte id=format!("brs-vref-{id}") libelle="Référence (virement, chèque)" valeur=reference requis=true/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                        </div>
                    </form>
                </details>
            })}
        </div>
    }
}

#[component]
fn Primes(dossier: Uuid, ecriture: Ecriture) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bourses_primes(dossier).await });
    let nature = RwSignal::new("internat".to_string());
    let montant = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match centimes_borne(&montant.get_untracked(), 200_000) {
            Err(_) => erreur.set(Some(
                "Montant en euros, au plus 2 000 € (cumul avec la bourse sous 4 000 €)."
                    .to_string(),
            )),
            Ok(c) => {
                erreur.set(None);
                let n = nature.get_untracked();
                ecriture.lancer(async move {
                    session::client()
                        .bourses_attribuer_prime(dossier, &n, c)
                        .await?;
                    Ok("Prime accordée.".to_string())
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Primes"</summary>
            {move || match liste.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>{l.into_iter().map(|p| {
                        let (pid, active) = (p.id, p.statut == "accordee");
                        view! {
                            <li>
                                {p.nature_libelle.clone()}" : "<strong>{euros(p.montant_centimes)}</strong>
                                {p.motif_libelle.clone().map(|m| format!(" — annulée ({m})"))}
                                {active.then(|| view! {
                                    " "<Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().bourses_annuler_prime(pid, "erreur_de_saisie").await?;
                                            Ok("Prime annulée (erreur de saisie).".to_string())
                                        });
                                    })>"Annuler (erreur de saisie)"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id=format!("brs-pn-{dossier}") libelle="Prime" valeur=nature options=super::modele::options(&super::modele::PRIMES)/>
                <ChampTexte id=format!("brs-pm-{dossier}") libelle="Montant (€)" valeur=montant inputmode="decimal" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Accorder la prime"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Recours(dossier: Uuid, ecriture: Ecriture) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bourses_recours(dossier).await });
    let nature = RwSignal::new("contestation".to_string());
    let motif = RwSignal::new("pieces_nouvelles".to_string());
    let natures = vec![
        (
            "contestation".to_string(),
            "Contestation du refus".to_string(),
        ),
        (
            "changement_de_situation".to_string(),
            "Changement de situation".to_string(),
        ),
    ];
    view! {
        <details>
            <summary>"Recours"</summary>
            {move || match liste.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>{l.into_iter().map(|r| {
                        let (rid, version, ouvert) = (r.id, r.version, r.statut == "depose");
                        view! {
                            <li>
                                {format!("{} — {}", r.motif_libelle, match r.statut.as_str() {
                                    "depose" => "en cours",
                                    "accepte" => "accepté, nouveau dossier ouvert",
                                    _ => "rejeté",
                                })}
                                {ouvert.then(|| view! {
                                    " "<Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().bourses_decider_recours(rid, version, true).await?;
                                            Ok("Recours accepté : un nouveau dossier est ouvert.".to_string())
                                        });
                                    })>"Accepter"</Bouton>
                                    " "<Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().bourses_decider_recours(rid, version, false).await?;
                                            Ok("Recours rejeté.".to_string())
                                        });
                                    })>"Rejeter"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            <div class="fgc-formulaire">
                <Selection id=format!("brs-rn-{dossier}") libelle="Nature" valeur=nature options=natures/>
                <Selection id=format!("brs-rm-{dossier}") libelle="Motif" valeur=motif options=super::modele::options(&super::modele::MOTIFS_RECOURS)/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (n, m) = (nature.get_untracked(), motif.get_untracked());
                        ecriture.lancer(async move {
                            session::client().bourses_deposer_recours(dossier, &n, &m).await?;
                            Ok("Recours déposé.".to_string())
                        });
                    })>"Déposer un recours"</Bouton>
                </div>
            </div>
        </details>
    }
}
