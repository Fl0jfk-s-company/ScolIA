//! Comptabilité (socle 48, lot CG1b) : `/web/comptabilite/ecritures`. Entité, exercices et périodes, plan, saisie d'une opération
//! diverse en brouillard, validation, contrepassation, balance et contrôle d'intégrité.
//! L'écran n'ajoute aucune règle : droits `comptabilite.*`, équilibre, période ouverte, pièce, auteur différent du valideur et
//! immuabilité sont ceux du serveur. Montants en centimes ; aucun nom de famille ni d'élève (R-CG21).

mod annexe;
mod budget;
mod cloture;
mod ddfip;
mod etats;
mod fec;
mod immobilisations;
mod inventaire;
mod lettrage;
mod modele;
mod regimes;
mod reglementation;
mod reprise;
mod schemas;
mod ventilation;

use ent_types::comptabilite::{EcritureDto, ExerciceDto};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances::modele::{euros, lien_telechargement};
use crate::modules::internat::confirme::BoutonConfirme;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use annexe::Annexe;
use budget::Budget;
use cloture::{Cloture, JournalActes};
use ddfip::EnvoiDdfip;
use etats::Etats;
use fec::FecConserves;
use immobilisations::Immobilisations;
use inventaire::FinExercice;
use lettrage::{BalanceCabinet, DossierRevision, Lettrage};
use modele::{
    a_valider, composer_compte, composer_entite, composer_exercice, composer_motif, composer_od,
    composer_periode_faits, composer_section, contrepassable, libelle_anomalie,
    libelle_etat_periode, libelle_type_fait, ligne_ecriture, ligne_realise, phrase_archive,
    phrase_fec, phrase_integrite, phrase_liste_ecritures, phrase_non_reparti, phrase_rapport_faits,
    phrase_totaux, plus_anciens_brouillards, totaux_balance, LigneSaisie,
};
use regimes::Regimes;
use reglementation::Reglementation;
use reprise::RepriseComplements;
use schemas::Schemas;
use ventilation::Ventilation;

#[component]
pub fn PageEcritures() -> impl IntoView {
    let moteur = use_droits_moteur();
    let entite = LocalResource::new(|| async { session::client().cg_entite().await });
    let exercices = LocalResource::new(|| async { session::client().cg_exercices().await });
    let exercice = RwSignal::new(String::new());
    let etat = RwSignal::new(String::new());
    let ecritures = LocalResource::new(move || {
        let (ex, et) = (exercice.get(), etat.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => {
                    let filtre = Some(et.as_str()).filter(|e| !e.is_empty());
                    session::client().cg_ecritures(id, filtre, None).await
                }
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let balance = LocalResource::new(move || {
        let ex = exercice.get();
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_balance(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let plan = LocalResource::new(|| async { session::client().cg_plan().await });
    let axes = LocalResource::new(|| async { session::client().cg_axes().await });
    let budget_rev = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        budget_rev.update(|n| *n += 1);
        axes.refetch();
        entite.refetch();
        exercices.refetch();
        ecritures.refetch();
        balance.refetch();
        plan.refetch();
    }));
    view! {
        <Title text="Écritures comptables"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Écritures comptables".to_string()
            sous_titre="Exercices, saisie, validation et balance. Une écriture validée ne se modifie plus : on la contrepasse.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match entite.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de l'entité comptable…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! { <CreerEntite ecriture=ecriture/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| entite.refetch())/> }.into_any(),
            Some(Ok(e)) => view! {
                <p class="texte-attenue">
                    {format!("{} · {} comptes, {} journaux, {} schémas livrés.", e.raison_sociale, e.nb_comptes, e.nb_journaux, e.nb_schemas)}
                </p>
                <Exercices exercices=exercices exercice=exercice ecriture=ecriture/>
                <Ecritures exercice=exercice etat=etat ecritures=ecritures ecriture=ecriture/>
                {move || moteur.get().a("comptabilite.saisir").then(|| view! { <FaitsFinances ecriture=ecriture/> })}
                {move || moteur.get().a("comptabilite.saisir").then(|| view! { <SaisirOd axes=axes ecriture=ecriture/> })}
                <Balance exercice=exercice balance=balance ecriture=ecriture/>
                <Analytique exercice=exercice axes=axes ecriture=ecriture/>
                <Ventilation exercice=exercice axes=axes ecriture=ecriture/>
                <Regimes ecriture=ecriture/>
                <Schemas/>
                <Budget exercice=exercice rev=budget_rev ecriture=ecriture/>
                <Etats exercice=exercice/>
                <Lettrage rev=budget_rev ecriture=ecriture/>
                <BalanceCabinet exercice=exercice rev=budget_rev ecriture=ecriture/>
                <DossierRevision exercice=exercice rev=budget_rev ecriture=ecriture/>
                <FinExercice exercice=exercice rev=budget_rev ecriture=ecriture/>
                <Cloture exercice=exercice rev=budget_rev ecriture=ecriture/>
                <JournalActes rev=budget_rev/>
                <Annexe exercice=exercice rev=budget_rev ecriture=ecriture/>
                <RepriseComplements exercice=exercice ecriture=ecriture/>
                <EnvoiDdfip exercice=exercice/>
                <FecConserves exercice=exercice rev=budget_rev ecriture=ecriture/>
                <Immobilisations exercice=exercice rev=budget_rev ecriture=ecriture/>
                <Plan plan=plan ecriture=ecriture/>
                <Reglementation rev=budget_rev ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

#[component]
fn CreerEntite(ecriture: Ecriture) -> impl IntoView {
    let raison = RwSignal::new(String::new());
    let siren = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-entite">
            <h2 id="cg-entite" class="vs-section-titre">"Créer la comptabilité de l'établissement"</h2>
            <p class="texte-attenue">"Le plan de comptes ANC 2018-06, les journaux et les schémas comptables sont livrés avec l'entité."</p>
            <ChampTexte id="cg-raison" libelle="Raison sociale" valeur=raison/>
            <ChampTexte id="cg-siren" libelle="SIREN (facultatif)" valeur=siren/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_entite(&raison.get_untracked(), &siren.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_creer_entite(&b).await?;
                            Ok("Comptabilité créée.".to_string())
                        })
                    }
                }
            })>"Créer"</Bouton>
        </section>
    }
}

#[component]
fn Exercices(
    exercices: LocalResource<Result<Vec<ExerciceDto>, ApiError>>,
    exercice: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    // Sélectionne le dernier exercice tant que rien n'est choisi.
    Effect::new(move |_| {
        if let Some(Ok(l)) = exercices.get() {
            if exercice.get_untracked().is_empty() {
                if let Some(e) = l.last() {
                    exercice.set(e.id.to_string());
                }
            }
        }
    });
    view! {
        <section aria-labelledby="cg-exercices">
            <h2 id="cg-exercices" class="vs-section-titre">"Exercices et périodes"</h2>
            {move || match exercices.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des exercices…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| exercices.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun exercice" message="Ouvrez le premier exercice pour saisir des écritures."/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l
                        .iter()
                        .map(|e| (e.id.to_string(), format!("{} → {}", e.du.format("%d/%m/%Y"), e.au.format("%d/%m/%Y"))))
                        .collect();
                    let courant = l.into_iter().find(|e| e.id.to_string() == exercice.get());
                    view! {
                        <Selection id="cg-exercice" libelle="Exercice" valeur=exercice options=options/>
                        {courant.map(|e| view! {
                            <ul class="voy-liste voy-liste--simple">
                                {e.periodes.into_iter().map(|p| {
                                    let (id, ouverte) = (p.id, p.etat == "ouverte");
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{format!("{} → {} · {}", p.debut.format("%d/%m/%Y"), p.fin.format("%d/%m/%Y"), libelle_etat_periode(&p.etat))}</span>
                                            {move || (ouverte && moteur.get().a("comptabilite.valider")).then(|| view! {
                                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().cg_cloturer_periode(id).await?;
                                                        Ok("Période close.".to_string())
                                                    })
                                                })>"Clôturer la période"</Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        })}
                    }.into_any()
                }
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                <details>
                    <summary>"Ouvrir un exercice"</summary>
                    <ChampTexte id="cg-du" libelle="Début" valeur=du genre="date"/>
                    <ChampTexte id="cg-au" libelle="Fin" valeur=au genre="date"/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_exercice(&du.get_untracked(), &au.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_ouvrir_exercice(&b).await?;
                                    Ok("Exercice ouvert.".to_string())
                                })
                            }
                        }
                    })>"Ouvrir"</Bouton>
                </details>
            })}
        </section>
    }
}

#[component]
fn Ecritures(
    exercice: RwSignal<String>,
    etat: RwSignal<String>,
    ecritures: LocalResource<Result<Vec<EcritureDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let cochees = RwSignal::new(Vec::<Uuid>::new());
    // La liste d'un exercice complet compte des milliers d'écritures : on en montre cent à la fois.
    let affichees = RwSignal::new(100usize);
    let etats = vec![
        (String::new(), "Tous les états".to_string()),
        ("brouillard".to_string(), "Brouillard".to_string()),
        ("validee".to_string(), "Validées".to_string()),
    ];
    view! {
        <section aria-labelledby="cg-ecritures">
            <h2 id="cg-ecritures" class="vs-section-titre">"Écritures"</h2>
            <Selection id="cg-etat" libelle="État" valeur=etat options=etats/>
            {move || match ecritures.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des écritures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecritures.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune écriture" message="Saisissez une opération diverse ou attendez la comptabilisation des faits."/> }.into_any(),
                Some(Ok(l)) => {
                    let valider = moteur.get().a("comptabilite.valider");
                    let liste = l.clone();
                    let l_tout = l.clone();
                    let total = l.len();
                    view! {
                        <p class="texte-attenue" role="status">{move || phrase_liste_ecritures(affichees.get(), total)}</p>
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().take(affichees.get()).map(|e| {
                                let (id, texte, brouillard, contre) = (e.id, ligne_ecriture(&e), e.etat == "brouillard", contrepassable(&e));
                                // La liste est redessinée par « Afficher la suite » : les cases déjà cochées le restent.
                                let coche = RwSignal::new(cochees.with_untracked(|v| v.contains(&id)));
                                Effect::new(move |_| {
                                    let c = coche.get();
                                    cochees.update(|v| {
                                        v.retain(|x| *x != id);
                                        if c { v.push(id); }
                                    });
                                });
                                view! {
                                    <li class="voy-ligne">
                                        {(valider && brouillard).then(|| view! { <Case id=format!("cg-sel-{id}") libelle="Sélectionner" coche=coche/> })}
                                        <span>{texte}</span>
                                        {(valider && contre).then(|| view! { <Contrepasser id=id ecriture=ecriture/> })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {move || (affichees.get() < total).then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| affichees.update(|n| *n += 200))>"Afficher la suite"</Bouton>
                        })}
                        {valider.then(|| view! {
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let ids = a_valider(&liste, &cochees.get_untracked());
                                if ids.is_empty() { return; }
                                ecriture.lancer(async move {
                                    let n = ids.len();
                                    session::client().cg_valider(ids).await?;
                                    Ok(format!("{n} écriture(s) validée(s)."))
                                })
                            })>"Valider la sélection"</Bouton>
                        })}
                        // Seulement sous le filtre « Brouillard » : sans lui, la liste s'arrête aux écritures les plus récentes.
                        {(valider && etat.get_untracked() == "brouillard").then(|| {
                            let ids = plus_anciens_brouillards(&l_tout);
                            let n = ids.len();
                            view! {
                                <BoutonConfirme id="cg-valider-lot" libelle=format!("Valider les {n} plus anciens brouillards")
                                    titre="Valider ces écritures ?"
                                    message=format!("{n} écriture(s) seront numérotées et définitives : une erreur ne se corrige plus que par contre-passation.")
                                    desactive=ecriture.en_cours
                                    on_confirmer=Callback::new(move |_| {
                                        let ids = ids.clone();
                                        ecriture.lancer(async move {
                                            session::client().cg_valider(ids).await?;
                                            Ok(format!("{n} brouillard(s) validé(s), les plus anciens d'abord. Recommencez s'il en reste."))
                                        })
                                    })/>
                            }
                        })}
                    }.into_any()
                }
            }}
            {move || exercice.get().is_empty().then(|| view! { <p class="texte-attenue">"Choisissez un exercice."</p> })}
        </section>
    }
}

#[component]
fn FaitsFinances(ecriture: Ecriture) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let rapport = RwSignal::new(None::<ent_types::comptabilite::RapportFaitsDto>);
    view! {
        <section aria-labelledby="cg-faits">
            <h2 id="cg-faits" class="vs-section-titre">"Comptabiliser les faits de la facturation"</h2>
            <p class="texte-attenue">"Les factures, avoirs, règlements et rejets émis par la facturation deviennent des écritures en brouillard, une seule fois. Rejouer ne change rien."</p>
            <ChampTexte id="cg-faits-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="cg-faits-au" libelle="Au" valeur=au genre="date"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_periode_faits(&du.get_untracked(), &au.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok((d, a)) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().cg_comptabiliser_finances(d, a).await?;
                            let phrase = phrase_rapport_faits(&r);
                            rapport.set(Some(r));
                            Ok(phrase)
                        })
                    }
                }
            })>"Comptabiliser la période"</Bouton>
            {move || rapport.get().filter(|r| !r.refuses.is_empty()).map(|r| view! {
                <p>"Faits à traiter (rien n'est écrit pour eux) :"</p>
                <ul class="voy-liste voy-liste--simple">
                    {r.refuses.into_iter().map(|f| view! {
                        <li class="voy-ligne">{format!("{} {} : {}", libelle_type_fait(&f.type_fait), f.piece, f.motif)}</li>
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
}

#[component]
fn Contrepasser(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Contrepasser"</summary>
            <ChampTexte id=format!("cg-motif-{id}") libelle="Motif (3 à 120 caractères)" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_motif(&motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(m) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_contrepasser(id, &m).await?;
                            Ok("Écriture contrepassée.".to_string())
                        })
                    }
                }
            })>"Contrepasser"</Bouton>
        </details>
    }
}

/// Compte, débit, crédit et section d'activité (facultative) d'une ligne en cours de saisie.
type ChampsLigne = (
    RwSignal<String>,
    RwSignal<String>,
    RwSignal<String>,
    RwSignal<String>,
);

fn nouvelle_ligne() -> ChampsLigne {
    (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    )
}

#[component]
fn SaisirOd(
    axes: LocalResource<Result<Vec<ent_types::comptabilite::AxeDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let journal = RwSignal::new("OD".to_string());
    let jour = RwSignal::new(
        crate::noyau::temps::aujourdhui()
            .format("%Y-%m-%d")
            .to_string(),
    );
    let piece = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let champs = RwSignal::new(vec![nouvelle_ligne(), nouvelle_ligne()]);
    let lignes = move || -> Vec<LigneSaisie> {
        champs
            .get()
            .into_iter()
            .map(|(c, d, k, s)| LigneSaisie {
                compte: c.get(),
                section: s.get(),
                debit: d.get(),
                credit: k.get(),
            })
            .collect()
    };
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-od">
            <h2 id="cg-od" class="vs-section-titre">"Saisir une opération diverse"</h2>
            <p class="texte-attenue">"L'écriture est créée en brouillard. Une pièce est obligatoire ; une opération sensible ou importante se valide par une autre personne."</p>
            <ChampTexte id="cg-od-journal" libelle="Journal" valeur=journal/>
            <ChampTexte id="cg-od-jour" libelle="Date de l'écriture" valeur=jour genre="date"/>
            <ChampTexte id="cg-od-piece" libelle="Pièce justificative (référence)" valeur=piece/>
            <ChampTexte id="cg-od-libelle" libelle="Libellé" valeur=libelle/>
            {move || {
                let activites: Vec<(String, String)> = std::iter::once((String::new(), "Aucune".to_string()))
                    .chain(
                        axes.get()
                            .and_then(Result::ok)
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|a| a.code == "activite")
                            .flat_map(|a| a.sections)
                            .filter(|s| s.actif)
                            .map(|s| (s.id.to_string(), s.libelle)),
                    )
                    .collect();
                champs.get().into_iter().enumerate().map(|(i, (compte, debit, credit, section))| view! {
                    <div class="voy-ligne">
                        <ChampTexte id=format!("cg-od-compte-{i}") libelle=format!("Ligne {} · compte", i + 1) valeur=compte/>
                        <ChampTexte id=format!("cg-od-debit-{i}") libelle="Débit" valeur=debit/>
                        <ChampTexte id=format!("cg-od-credit-{i}") libelle="Crédit" valeur=credit/>
                        <Selection id=format!("cg-od-section-{i}") libelle="Activité (charges et produits)" valeur=section options=activites.clone()/>
                    </div>
                }).collect_view()
            }}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| champs.update(|v| v.push(nouvelle_ligne())))>"Ajouter une ligne"</Bouton>
            <p aria-live="polite">{move || phrase_totaux(&lignes())}</p>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_od(&journal.get_untracked(), &jour.get_untracked(), &piece.get_untracked(), &libelle.get_untracked(), &lignes()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_saisir_od(&b).await?;
                            Ok("Brouillon enregistré.".to_string())
                        })
                    }
                }
            })>"Enregistrer en brouillard"</Bouton>
        </section>
    }
}

#[component]
fn Balance(
    exercice: RwSignal<String>,
    balance: LocalResource<Result<Vec<ent_types::comptabilite::BalanceLigneDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <section aria-labelledby="cg-balance">
            <h2 id="cg-balance" class="vs-section-titre">"Balance des écritures validées"</h2>
            {move || match balance.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la balance…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| balance.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune écriture validée."</p> }.into_any(),
                Some(Ok(l)) => {
                    let (d, c) = totaux_balance(&l);
                    view! {
                        <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Balance des écritures validées"</caption>
                            <thead><tr><th scope="col">"Compte"</th><th scope="col">"Libellé"</th><th scope="col">"Débit"</th><th scope="col">"Crédit"</th></tr></thead>
                            <tbody>
                                {l.into_iter().map(|x| view! {
                                    <tr>
                                        <th scope="row">{x.compte_numero}</th>
                                        <td>{x.compte_libelle}</td>
                                        <td class="fin-nombre">{euros(x.debit_centimes)}</td>
                                        <td class="fin-nombre">{euros(x.credit_centimes)}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                            <tfoot><tr>
                                <th scope="row" colspan="2">"Total"</th>
                                <td class="fin-nombre">{euros(d)}</td>
                                <td class="fin-nombre">{euros(c)}</td>
                            </tr></tfoot>
                        </table></div>
                    }.into_any()
                }
            }}
            <Controle exercice=exercice ecriture=ecriture/>
            {move || moteur.get().a("comptabilite.exporter").then(|| view! { <Fec exercice=exercice ecriture=ecriture/> })}
            {move || moteur.get().a("comptabilite.exporter").then(|| view! { <Archive exercice=exercice ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn Fec(exercice: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let resultat = RwSignal::new(None::<ent_types::comptabilite::FecDto>);
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let Ok(id) = Uuid::parse_str(&exercice.get_untracked()) else { return };
            ecriture.lancer(async move {
                let f = session::client().cg_fec(id).await?;
                let phrase = phrase_fec(&f);
                resultat.set(Some(f));
                Ok(phrase)
            })
        })>"Produire le fichier des écritures (FEC)"</Bouton>
        {move || resultat.get().map(|f| {
            let lien = lien_telechargement(&f.contenu, "text/plain");
            view! {
                <p>{phrase_fec(&f)}</p>
                <ul>
                    {f.controles.iter().map(|c| view! { <li>{c.clone()}</li> }).collect_view()}
                </ul>
                <p><a href=lien download=f.nom_fichier.clone()>{format!("Enregistrer {}", f.nom_fichier)}</a></p>
            }
        })}
    }
}

/// Archive d'un exercice (CG16b) : fichier JSON à conserver, vérifiable hors ligne.
#[component]
fn Archive(exercice: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let resultat = RwSignal::new(None::<(String, String, String)>);
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let Ok(id) = Uuid::parse_str(&exercice.get_untracked()) else { return };
            ecriture.lancer(async move {
                let a = session::client().cg_archive(id).await?;
                let phrase = phrase_archive(&a);
                let contenu = serde_json::to_string(&a).map_err(|e| ent_web_api::ApiError::Decodage(e.to_string()))?;
                resultat.set(Some((
                    lien_telechargement(&contenu, "application/json"),
                    format!("archive-exercice-{}-{}.json", a.du.format("%Y%m%d"), a.au.format("%Y%m%d")),
                    phrase.clone(),
                )));
                Ok(phrase)
            })
        })>"Archiver l'exercice (fichier vérifiable)"</Bouton>
        {move || resultat.get().map(|(lien, nom, phrase)| view! {
            <p>{phrase}</p>
            <p><a href=lien download=nom.clone()>{format!("Enregistrer {nom}")}</a></p>
        })}
    }
}

#[component]
fn Controle(exercice: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let resultat = RwSignal::new(None::<ent_types::comptabilite::IntegriteDto>);
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let Ok(id) = Uuid::parse_str(&exercice.get_untracked()) else { return };
            ecriture.lancer(async move {
                let r = session::client().cg_integrite(id).await?;
                let phrase = phrase_integrite(&r);
                resultat.set(Some(r));
                Ok(phrase)
            })
        })>"Contrôler l'intégrité de l'exercice"</Bouton>
        {move || resultat.get().map(|r| view! {
            <p>{phrase_integrite(&r)}</p>
            <ul>
                {r.anomalies.into_iter().map(|a| view! {
                    <li>{format!("{} · journal {}{}", libelle_anomalie(&a.code), a.journal_code, a.numero.map(|n| format!(" · n° {n}")).unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn Analytique(
    exercice: RwSignal<String>,
    axes: LocalResource<Result<Vec<ent_types::comptabilite::AxeDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let axe = RwSignal::new("activite".to_string());
    let realise = LocalResource::new(move || {
        let (ex, a) = (exercice.get(), axe.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_realise(id, &a).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-analytique">
            <h2 id="cg-analytique" class="vs-section-titre">"Analytique"</h2>
            <p class="texte-attenue">"Quatre axes fixes : activité, séjour, pôle ou discipline, site. Une charge ou un produit se répartit entre les sections d'un axe, en brouillard ; le réalisé se lit sur les écritures validées."</p>
            {move || match axes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des axes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| axes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"L'analytique n'est pas encore posée sur cette comptabilité."</p>
                    {moteur.get().a("comptabilite.parametrer").then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cg_analytique_initialiser().await?;
                                Ok("Axes analytiques posés.".to_string())
                            })
                        })>"Poser les axes"</Bouton>
                    })}
                }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l.iter().map(|a| (a.code.clone(), a.libelle.clone())).collect();
                    let courant = l.into_iter().find(|a| a.code == axe.get());
                    view! {
                        <Selection id="cg-axe" libelle="Axe" valeur=axe options=options/>
                        {move || match realise.get() {
                            None => view! { <Squelette lignes=2 libelle="Chargement du réalisé…"/> }.into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| realise.refetch())/> }.into_any(),
                            Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                            Some(Ok(Some(r))) => {
                                let non = phrase_non_reparti(&r);
                                view! {
                                    <ul class="voy-liste voy-liste--simple">
                                        {r.sections.iter().map(|s| view! { <li class="voy-ligne">{ligne_realise(s)}</li> }).collect_view()}
                                    </ul>
                                    {non.map(|n| view! { <p class="texte-attenue">{n}</p> })}
                                }.into_any()
                            }
                        }}
                        {courant.map(|a| view! {
                            <ul class="voy-liste voy-liste--simple">
                                {a.sections.into_iter().map(|s| {
                                    let (id, actif) = (s.id, s.actif);
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{format!("{}{}", s.libelle, if actif { "" } else { " (masquée)" })}</span>
                                            {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().cg_activer_section(id, !actif).await?;
                                                        Ok(if actif { "Section masquée." } else { "Section réactivée." }.to_string())
                                                    })
                                                })>{if actif { "Masquer" } else { "Réactiver" }}</Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        })}
                    }.into_any()
                }
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                <details>
                    <summary>"Ajouter une section à cet axe"</summary>
                    <ChampTexte id="cg-section-code" libelle="Code (minuscules, chiffres, tiret bas)" valeur=code/>
                    <ChampTexte id="cg-section-libelle" libelle="Libellé" valeur=libelle/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_section(&axe.get_untracked(), &code.get_untracked(), &libelle.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_creer_section(&b).await?;
                                    Ok("Section ajoutée.".to_string())
                                })
                            }
                        }
                    })>"Ajouter"</Bouton>
                </details>
            })}
        </section>
    }
}

#[component]
fn Plan(
    plan: LocalResource<Result<Vec<ent_types::comptabilite::CompteDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let numero = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let filtre = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-plan">
            <h2 id="cg-plan" class="vs-section-titre">"Plan de comptes"</h2>
            <ChampTexte id="cg-plan-filtre" libelle="Chercher un compte (numéro ou libellé)" valeur=filtre/>
            {move || match plan.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du plan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let f = filtre.get().trim().to_lowercase();
                    let gerer = moteur.get().a("comptabilite.parametrer");
                    view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter()
                                .filter(|c| f.is_empty() || c.numero.starts_with(&f) || c.libelle.to_lowercase().contains(&f))
                                .take(200)
                                .map(|c| {
                                    let (n, actif) = (c.numero.clone(), c.actif);
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{format!("{} · {}{}", c.numero, c.libelle, if c.actif { "" } else { " (masqué)" })}</span>
                                            {gerer.then(|| view! {
                                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new({
                                                    let n = n.clone();
                                                    move |_| {
                                                        let n = n.clone();
                                                        ecriture.lancer(async move {
                                                            session::client().cg_activer_compte(&n, !actif).await?;
                                                            Ok(if actif { "Compte masqué." } else { "Compte réactivé." }.to_string())
                                                        })
                                                    }
                                                })>{if actif { "Masquer" } else { "Réactiver" }}</Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                <details>
                    <summary>"Ajouter un sous-compte"</summary>
                    <p class="texte-attenue">"Le plan est livré ; l'établissement n'ajoute que des sous-comptes, dont le numéro prolonge un compte existant."</p>
                    <ChampTexte id="cg-compte-numero" libelle="Numéro" valeur=numero/>
                    <ChampTexte id="cg-compte-libelle" libelle="Libellé" valeur=libelle/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_compte(&numero.get_untracked(), &libelle.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_ajouter_compte(&b).await?;
                                    Ok("Sous-compte ajouté.".to_string())
                                })
                            }
                        }
                    })>"Ajouter"</Bouton>
                </details>
            })}
        </section>
    }
}
