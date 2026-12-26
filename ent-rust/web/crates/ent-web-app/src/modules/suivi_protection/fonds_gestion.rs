//! Fonds social (SO6) : dépôt et instruction par l'assistante sociale, exercice et commission, dossiers anonymes,
//! urgence et ratification. Chaque partie ne s'affiche que si le serveur la laisse lire ; il reste seul juge.

use ent_web_api::{ApiError, BudgetFondsDto, CommissionDto, DemandeAideDto, DossierAnonymeDto};
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{libelle_nature_aide, montant_euros};
use super::modele_social::{centimes, choix, libelle, AVIS, COMPOSITIONS, NATURES, TRANCHES};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

fn options_natures() -> Vec<(String, String)> {
    NATURES
        .iter()
        .map(|c| (c.to_string(), libelle_nature_aide(c).to_string()))
        .collect()
}

#[component]
pub(super) fn FondsGestion(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let demandes = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_fonds_demandes().await }
    });
    let commissions = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_fonds_commissions().await }
    });
    let budget = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_fonds_budget().await }
    });
    view! {
        {move || match demandes.get() {
            Some(Ok(l)) => view! {
                <Depot ecriture=ecriture/>
                <Demandes liste=l ecriture=ecriture/>
            }.into_any(),
            Some(Err(ApiError::Interdit(_))) | None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
        }}
        {move || match commissions.get() {
            Some(Ok(l)) => {
                let exercices = budget.get().and_then(Result::ok).unwrap_or_default();
                view! { <Commissions liste=l exercices=exercices ecriture=ecriture version=version/> }.into_any()
            }
            Some(Err(ApiError::Interdit(_))) | None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| commissions.refetch())/> }.into_any(),
        }}
        <Urgences version=version ecriture=ecriture/>
    }
}

#[component]
fn Depot(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let nature = RwSignal::new("cantine".to_string());
    let montant = RwSignal::new(String::new());
    let deposer = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        match centimes(&montant.get_untracked()) {
            Ok(m) if m > 0 => {
                let n = nature.get_untracked();
                ecriture.lancer(async move {
                    let numero = session::client().suivi_fonds_deposer(e, &n, m).await?;
                    montant.try_set(String::new());
                    Ok(format!("Demande {numero} déposée."))
                });
            }
            Ok(_) => ecriture
                .erreur
                .set(Some("Le montant doit être positif.".into())),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <section aria-labelledby="fs-depot-titre">
            <h2 id="fs-depot-titre">"Déposer une demande pour un élève"</h2>
            <RechercheEleve id="fs-eleve" libelle="Élève" on_choisir=Callback::new(move |v| eleve.set(Some(v)))/>
            {move || eleve.get().map(|(_, n)| view! { <p>{format!("Élève : {n}")}</p> })}
            <Selection id="fs-nature" libelle="Nature" valeur=nature options=options_natures()/>
            <ChampTexte id="fs-montant" libelle="Montant demandé (euros)" valeur=montant requis=true/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(deposer)>"Déposer"</Bouton>
        </section>
    }
}

#[component]
fn Demandes(liste: Vec<DemandeAideDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <section aria-labelledby="fs-demandes-titre">
            <h2 id="fs-demandes-titre">"Demandes"</h2>
            {liste.is_empty().then(|| view! { <EtatVide titre="Aucune demande" message="Aucune demande d'aide."/> })}
            <ul class="jvs-liste">{liste.into_iter().map(|d| view! { <Demande d=d ecriture=ecriture/> }).collect_view()}</ul>
        </section>
    }
}

#[component]
fn Demande(d: DemandeAideDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let tranche = RwSignal::new("t1".to_string());
    let composition = RwSignal::new("parent_seul".to_string());
    let avis = RwSignal::new("favorable".to_string());
    let montant = RwSignal::new(String::new());
    let nature = RwSignal::new(d.nature_code.clone());
    let instruire = move |_| {
        let (t, c, a) = (
            tranche.get_untracked(),
            composition.get_untracked(),
            avis.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .suivi_fonds_instruire(id, &t, &c, &a)
                .await
                .map(|()| "Dossier instruit.".to_string())
        });
    };
    let urgence = move |_| match centimes(&montant.get_untracked()) {
        Ok(m) => {
            let n = nature.get_untracked();
            ecriture.lancer(async move {
                session::client()
                    .suivi_fonds_urgence(id, m, &n)
                    .await
                    .map(|()| "Décision d'urgence prise, à ratifier en commission.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let etat = match (d.montant_accorde_centimes, d.instruite) {
        (Some(m), _) => format!("Accordé : {}", montant_euros(m)),
        (None, true) => "Instruite, en attente de décision".to_string(),
        (None, false) => "À instruire".to_string(),
    };
    let ouverte = d.montant_accorde_centimes.is_none();
    view! {
        <li class="jvs-ligne">
            <p>{format!("{} · {} · {} demandés · {etat}", d.numero_anonyme, libelle_nature_aide(&d.nature_code), montant_euros(d.montant_demande_centimes))}</p>
            {(ouverte && !d.instruite).then(|| view! {
                <Selection id=format!("fs-t-{id}") libelle="Tranche de ressources" valeur=tranche options=choix(&TRANCHES)/>
                <Selection id=format!("fs-c-{id}") libelle="Composition du foyer" valeur=composition options=choix(&COMPOSITIONS)/>
                <Selection id=format!("fs-a-{id}") libelle="Avis social" valeur=avis options=choix(&AVIS)/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(instruire)>"Instruire"</Bouton>
            })}
            {(ouverte && d.instruite).then(|| view! {
                <details>
                    <summary>"Décision d'urgence (chef d'établissement)"</summary>
                    <ChampTexte id=format!("fs-um-{id}") libelle="Montant accordé (euros)" valeur=montant/>
                    <Selection id=format!("fs-un-{id}") libelle="Nature" valeur=nature options=options_natures()/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(urgence)>"Accorder en urgence"</Bouton>
                </details>
            })}
        </li>
    }
}

#[component]
fn Commissions(
    liste: Vec<CommissionDto>,
    exercices: Vec<BudgetFondsDto>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let cantine = RwSignal::new(String::new());
    let general = RwSignal::new(String::new());
    let exercice = RwSignal::new(
        exercices
            .first()
            .map(|e| e.exercice_id.to_string())
            .unwrap_or_default(),
    );
    let tenue = RwSignal::new(String::new());
    let choisie = RwSignal::new(liste.first().map(|c| c.id.to_string()).unwrap_or_default());
    let ouvrir = move |_| {
        let (Ok(a), Ok(c), Ok(g)) = (
            annee.get_untracked().trim().parse::<i32>(),
            centimes(&cantine.get_untracked()),
            centimes(&general.get_untracked()),
        ) else {
            ecriture.erreur.set(Some(
                "Indiquez l'année et les deux crédits en euros.".into(),
            ));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .suivi_fonds_ouvrir_exercice(a, c, g)
                .await
                .map(|()| "Exercice ouvert.".to_string())
        });
    };
    let creer = move |_| {
        let (Ok(e), Ok(le)) = (
            Uuid::parse_str(&exercice.get_untracked()),
            tenue.get_untracked().parse::<chrono::NaiveDate>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'exercice et la date.".into()));
            return;
        };
        ecriture.lancer(async move {
            let id = session::client()
                .suivi_fonds_creer_commission(e, le)
                .await?;
            choisie.try_set(id.to_string());
            Ok("Séance créée.".to_string())
        });
    };
    let options_exercices: Vec<(String, String)> = exercices
        .iter()
        .map(|e| (e.exercice_id.to_string(), e.annee.to_string()))
        .collect();
    let options_seances: Vec<(String, String)> = liste
        .iter()
        .map(|c| {
            (
                c.id.to_string(),
                format!("{} ({} dossier(s))", date_longue(c.tenue_le), c.dossiers),
            )
        })
        .collect();
    let aucune = liste.is_empty();
    view! {
        <section aria-labelledby="fs-exercice-titre">
            <h2 id="fs-exercice-titre">"Ouvrir un exercice"</h2>
            <ChampTexte id="fs-annee" libelle=format!("Année (par exemple {})", aujourdhui().format("%Y")) valeur=annee genre="number"/>
            <ChampTexte id="fs-cantine" libelle="Crédit cantine (euros)" valeur=cantine/>
            <ChampTexte id="fs-general" libelle="Crédit autres aides (euros)" valeur=general/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ouvrir)>"Ouvrir l'exercice"</Bouton>
        </section>
        <section aria-labelledby="fs-commission-titre">
            <h2 id="fs-commission-titre">"Commission"</h2>
            <Selection id="fs-com-exercice" libelle="Exercice" valeur=exercice options=options_exercices/>
            <ChampTexte id="fs-com-date" libelle="Date de la séance" valeur=tenue genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(creer)>"Créer la séance"</Bouton>
            {(!aucune).then(|| view! {
                <Selection id="fs-com-choix" libelle="Séance affichée" valeur=choisie options=options_seances/>
                {move || Uuid::parse_str(&choisie.get()).ok().map(|id| view! {
                    <Seance commission=id version=version ecriture=ecriture/>
                })}
            })}
        </section>
    }
}

#[component]
fn Seance(commission: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let dossiers = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().suivi_fonds_dossiers(commission).await }
    });
    // Pour inscrire un dossier instruit : la liste nominative n'est lisible que par l'assistante sociale.
    let candidats = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_fonds_demandes().await }
    });
    let a_inscrire = RwSignal::new(String::new());
    let inscrire = move |_| {
        let Ok(d) = Uuid::parse_str(&a_inscrire.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez le dossier.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .suivi_fonds_inscrire(commission, d)
                .await
                .map(|()| "Dossier inscrit à la séance.".to_string())
        });
    };
    view! {
        {move || match candidats.get() {
            Some(Ok(l)) => {
                let options = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(l.iter().filter(|d| d.instruite && d.montant_accorde_centimes.is_none())
                        .map(|d| (d.id.to_string(), format!("{} · {}", d.numero_anonyme, montant_euros(d.montant_demande_centimes)))))
                    .collect::<Vec<_>>();
                view! {
                    <Selection id="fs-inscrire" libelle="Inscrire un dossier instruit" valeur=a_inscrire options=options/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(inscrire)>"Inscrire"</Bouton>
                }.into_any()
            }
            _ => ().into_any(),
        }}
        {move || match dossiers.get() {
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun dossier à cette séance."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|d| view! { <Dossier commission=commission d=d ecriture=ecriture/> }).collect_view()}</ul>
            }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Les dossiers sont réservés à la commission."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
            None => ().into_any(),
        }}
    }
}

#[component]
fn Dossier(commission: Uuid, d: DossierAnonymeDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.demande_id;
    let montant = RwSignal::new(String::new());
    let nature = RwSignal::new(d.nature_code.clone());
    let decider = move |_| match centimes(&montant.get_untracked()) {
        Ok(m) => {
            let n = nature.get_untracked();
            ecriture.lancer(async move {
                session::client()
                    .suivi_fonds_decider(commission, id, m, &n)
                    .await
                    .map(|()| "Décision enregistrée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <li class="jvs-ligne">
            <p>{format!(
                "{} · {} · {} demandés · {} · {} · avis {}",
                d.numero_anonyme, libelle_nature_aide(&d.nature_code), montant_euros(d.montant_demande_centimes),
                libelle(&TRANCHES, &d.tranche_ressources_code), libelle(&COMPOSITIONS, &d.composition_code),
                libelle(&AVIS, &d.avis_ass).to_lowercase())}</p>
            {if d.decide {
                view! { <p class="texte-attenue">"Décidé."</p> }.into_any()
            } else {
                view! {
                    <ChampTexte id=format!("fs-dm-{id}") libelle="Montant accordé (euros, 0 pour refuser)" valeur=montant/>
                    <Selection id=format!("fs-dn-{id}") libelle="Nature" valeur=nature options=options_natures()/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(decider)>"Décider"</Bouton>
                }.into_any()
            }}
        </li>
    }
}

#[component]
fn Urgences(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().suivi_fonds_urgences_a_ratifier().await }
    });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="fs-urgences-titre">
                    <h2 id="fs-urgences-titre">"Urgences à ratifier"</h2>
                    <ul class="jvs-liste">{l.into_iter().map(|u| {
                        let id = u.decision_id;
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("Dossier {} : {} ({})", u.numero_anonyme, montant_euros(u.montant_accorde_centimes), libelle_nature_aide(&u.nature_code))}</p>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().suivi_fonds_ratifier(id).await.map(|()| "Décision ratifiée.".to_string())
                                }))>"Ratifier"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
