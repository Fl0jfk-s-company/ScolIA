//! Changement d'enseignement ou de classe (socle 5, STR-100 et STR-108).
//! `/web/referentiel/demandes-changement` : avis du professeur principal et décision de la direction.
//! `/web/changement-enseignement` : la famille ou l'élève majeur dépose et suit sa demande. Droits et règles de choix
//! sont décidés par le serveur.

use ent_types::structure_demandes::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn libelle_etat(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "acceptee" => ("Acceptée", TonEtat::Ok),
        "refusee" => ("Refusée", TonEtat::Mal),
        "retiree" => ("Retirée", TonEtat::Neutre),
        _ => ("En attente", TonEtat::Avertissement),
    }
}

fn libelle_objet(d: &DemandeStructureDto) -> String {
    if d.nature == "classe" {
        return "Changement de classe".into();
    }
    match (&d.offre_retrait, &d.offre_ajout) {
        (Some(r), Some(a)) => format!("Arrêter {r} et suivre {a}"),
        (Some(r), None) => format!("Arrêter {r}"),
        (None, Some(a)) => format!("Suivre {a}"),
        (None, None) => "Changement d'enseignement".into(),
    }
}

fn libelle_avis(a: &str) -> &'static str {
    match a {
        "favorable" => "Avis favorable",
        "defavorable" => "Avis défavorable",
        _ => "Avis réservé",
    }
}

#[component]
fn Fiche(d: DemandeStructureDto, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    let (etat, ton) = libelle_etat(&d.etat);
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__titre">{format!("{} : {}", d.eleve_nom, libelle_objet(&d))}</span>
            <Badge libelle=etat ton=ton/>
            <span class="texte-attenue">{format!("Demandé le {} : {}", d.cree_le.format("%d/%m/%Y"), d.motif)}</span>
            {d.avis.as_deref().map(|a| view! { <span class="texte-attenue">{format!("{}{}", libelle_avis(a), d.avis_texte.as_deref().map(|t| format!(" : {t}")).unwrap_or_default())}</span> })}
            {d.decision_motif.clone().map(|m| view! { <span class="texte-attenue">{format!("Motif de la décision : {m}")}</span> })}
            {d.effet.map(|j| view! { <span class="texte-attenue">{format!("Prend effet le {}", j.format("%d/%m/%Y"))}</span> })}
            {children.map(|c| c())}
        </li>
    }
}

// ───────────────────────── Personnel ─────────────────────────

#[component]
pub fn PageDemandesStructure() -> impl IntoView {
    let demandes =
        LocalResource::new(|| async { session::client().demandes_structure(None).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| demandes.refetch()));
    let moteur = use_droits_moteur();
    let decide = Signal::derive(move || moteur.get().peut_gerer_referentiel());
    view! {
        <Title text="Demandes de changement"/>
        <EnTetePage
            surtitre="Scolarité".to_string()
            titre="Demandes de changement".to_string()
            sous_titre="Changements d'enseignement ou de classe demandés par les familles et les élèves majeurs.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande pour l'année en cours."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|d| {
                        let attente = d.etat == "deposee";
                        let id = d.id;
                        let de_classe = d.nature == "classe";
                        view! { <Fiche d=d>{attente.then(|| view! { <Traiter id=id de_classe=de_classe ecriture=ecriture decide=decide recharger=Callback::new(move |_| demandes.refetch())/> })}</Fiche> }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Traiter(
    id: Uuid,
    de_classe: bool,
    ecriture: Ecriture,
    decide: Signal<bool>,
    recharger: Callback<()>,
) -> impl IntoView {
    // Un refus des règles ou un aperçu n'écrivent rien : la liste n'est pas rechargée, sinon la réponse disparaît.
    let essai = Ecriture::nouveau(Callback::new(|_| {}));
    let avis = RwSignal::new("favorable".to_string());
    let avis_texte = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let effet = RwSignal::new(String::new());
    let blocages = RwSignal::new(Vec::<String>::new());
    let donner_avis = Callback::new(move |_| {
        let s = DemandeStructureAvisSaisie {
            avis: avis.get_untracked(),
            texte: Some(avis_texte.get_untracked()).filter(|t| !t.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().demande_structure_avis(id, &s).await?;
            Ok("Avis enregistré.".to_string())
        });
    });
    let decider = move |choix: &'static str| {
        let s = DemandeStructureDecisionSaisie {
            decision: choix.to_string(),
            motif: Some(motif.get_untracked()).filter(|t| !t.trim().is_empty()),
            effet: chrono::NaiveDate::parse_from_str(effet.get_untracked().trim(), "%Y-%m-%d").ok(),
            classe_id: None,
            apercu: false,
            entrer_dans: Vec::new(),
        };
        blocages.set(Vec::new());
        essai.lancer(async move {
            let r = session::client().demande_structure_decider(id, &s).await?;
            if !r.decidee {
                blocages.set(r.blocages);
                return Ok(
                    "La demande reste en attente : une règle de choix s'y oppose.".to_string(),
                );
            }
            recharger.run(());
            Ok("Décision enregistrée.".to_string())
        });
    };
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    view! {
        <div class="ra-actions">
            <Selection id=format!("dem-avis-{id}") libelle="Avis" valeur=avis
                options=vec![("favorable".to_string(), "Favorable".to_string()), ("reserve".to_string(), "Réservé".to_string()), ("defavorable".to_string(), "Défavorable".to_string())]/>
            <ChampTexte id=format!("dem-avist-{id}") libelle="Remarque (facultative)" valeur=avis_texte/>
            <Bouton variante=Variante::Secondaire desactive=occupe on_click=donner_avis>"Donner l'avis"</Bouton>
        </div>
        {move || decide.get().then(|| view! {
            <div class="ra-actions">
                <ChampTexte id=format!("dem-motif-{id}") libelle="Motif (obligatoire pour refuser)" valeur=motif/>
                <ChampTexte id=format!("dem-effet-{id}") libelle="Effet à partir du (vide : aujourd'hui)" valeur=effet genre="date"/>
                {(!de_classe).then(|| view! { <Bouton desactive=occupe on_click=Callback::new(move |_| decider("accepter"))>"Accepter"</Bouton> })}
                <Bouton variante=Variante::Discret desactive=Signal::derive(move || occupe.get() || motif.get().trim().is_empty())
                    on_click=Callback::new(move |_| decider("refuser"))>"Refuser"</Bouton>
            </div>
        })}
        {move || (de_classe && decide.get()).then(|| view! { <ChangerDeClasse id=id effet=effet motif=motif ecriture=ecriture essai=essai/> })}
        <RetourEcriture ecriture=essai/>
        {move || (!blocages.get().is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Règle de choix">{blocages.get().join(" ")}</Alerte>
        })}
    }
}

/// Changement de classe accepté : la classe, l'aperçu des conséquences, puis la confirmation qui l'applique.
#[component]
fn ChangerDeClasse(
    id: Uuid,
    effet: RwSignal<String>,
    motif: RwSignal<String>,
    ecriture: Ecriture,
    essai: Ecriture,
) -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<ApercuDemandeClasseDto>);
    let entrer = RwSignal::new(Vec::<Uuid>::new());
    // Changer de classe ou de date rend l'aperçu périmé : on ne confirme que ce qu'on a vu.
    Effect::new(move |_| {
        classe.track();
        effet.track();
        apercu.set(None);
    });
    let saisie = move |voir: bool| {
        Uuid::parse_str(&classe.get_untracked())
            .ok()
            .map(|classe_id| DemandeStructureDecisionSaisie {
                decision: "accepter".to_string(),
                motif: Some(motif.get_untracked()).filter(|t| !t.trim().is_empty()),
                effet: chrono::NaiveDate::parse_from_str(effet.get_untracked().trim(), "%Y-%m-%d")
                    .ok(),
                classe_id: Some(classe_id),
                apercu: voir,
                entrer_dans: if voir {
                    Vec::new()
                } else {
                    entrer.get_untracked()
                },
            })
    };
    let voir = Callback::new(move |_| {
        let Some(s) = saisie(true) else { return };
        essai.lancer(async move {
            let r = session::client().demande_structure_decider(id, &s).await?;
            if let Some(a) = r.apercu {
                entrer.set(a.groupes_proposes.iter().map(|g| g.id).collect());
                apercu.set(Some(a));
            }
            Ok("Vérifiez les conséquences, puis confirmez.".to_string())
        });
    });
    let confirmer = Callback::new(move |_| {
        let Some(s) = saisie(false) else { return };
        ecriture.lancer(async move {
            session::client().demande_structure_decider(id, &s).await?;
            Ok("Changement de classe appliqué.".to_string())
        });
    });
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    view! {
        <div class="ra-actions">
            {move || match classes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.into_iter().map(|c| (c.id.to_string(), c.libelle)))
                        .collect::<Vec<_>>();
                    view! { <Selection id=format!("dem-classe-{id}") libelle="Nouvelle classe" valeur=classe options=options/> }.into_any()
                }
            }}
            <Bouton desactive=occupe on_click=voir>"Voir les conséquences"</Bouton>
        </div>
        {move || apercu.get().map(|a| {
            let coche = |g: DemandeStructureOffreDto| view! {
                <label class="ui-case">
                    <input type="checkbox" prop:checked=move || entrer.get().contains(&g.id) on:change=move |ev| {
                        let oui = event_target_checked(&ev);
                        entrer.update(|l| { l.retain(|x| *x != g.id); if oui { l.push(g.id); } });
                    }/>
                    {format!(" Rejoindre {}", g.libelle)}
                </label>
            };
            view! {
                <div class="ui-carte">
                    <p>{format!("{} → {}", a.classe_avant.clone().unwrap_or_else(|| "Sans classe".into()), a.classe_apres)}</p>
                    <p>{format!("{} cours quitté(s), {} rejoint(s).", a.cours_quittes, a.cours_rejoints)}</p>
                    {(!a.groupes_quittes.is_empty()).then(|| view! { <p>{format!("Groupes quittés : {}.", a.groupes_quittes.join(", "))}</p> })}
                    {a.groupes_proposes.clone().into_iter().map(coche).collect_view()}
                    {a.groupes_a_choisir.clone().into_iter().map(|l| view! {
                        <p>"Un groupe au plus parmi :"</p>
                        {l.into_iter().map(coche).collect_view()}
                    }).collect_view()}
                    {a.avertissements.iter().any(|x| x == "retroactif").then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Date passée">"Le changement prend effet à une date passée."</Alerte>
                    })}
                    <Bouton desactive=occupe on_click=confirmer>"Confirmer le changement de classe"</Bouton>
                </div>
            }
        })}
    }
}

// ───────────────────────── Famille et élève majeur ─────────────────────────

#[component]
pub fn PageChangementEnseignement() -> impl IntoView {
    let ctx = session::use_session();
    view! {
        <Title text="Changer d'enseignement"/>
        <EnTetePage
            surtitre="Scolarité".to_string()
            titre="Changer d'enseignement ou de classe".to_string()
            sous_titre="Votre demande est étudiée par le professeur principal puis décidée par la direction.".to_string()
        />
        {move || match ctx.securite.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(m) if m.role == "parent" => view! { <Enfants/> }.into_any(),
            Some(m) => match m.eleve_id {
                Some(id) => view! { <DossierEleve eleve=id/> }.into_any(),
                None => view! { <EtatVide titre="Rien à afficher" message="Aucun dossier d'élève n'est rattaché à ce compte."/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Enfants() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! {
                <section class="fgc-section">
                    <h2 class="vs-section-titre">{format!("{} {}", e.prenom, e.nom)}</h2>
                    <DossierEleve eleve=e.id/>
                </section>
            }).collect_view().into_any(),
        }}
    }
}

#[component]
fn DossierEleve(eleve: Uuid) -> impl IntoView {
    let demandes = LocalResource::new(move || async move {
        session::client().demandes_structure(Some(eleve)).await
    });
    let contexte = LocalResource::new(move || async move {
        session::client().demande_structure_contexte(eleve).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        demandes.refetch();
        contexte.refetch();
    }));
    let nature = RwSignal::new("enseignement".to_string());
    let ajout = RwSignal::new(String::new());
    let retrait = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let deposer = Callback::new(move |_| {
        let classe = nature.get_untracked() == "classe";
        let s = DemandeStructureSaisie {
            eleve_id: eleve,
            nature: nature.get_untracked(),
            offre_ajout_id: (!classe)
                .then(|| Uuid::parse_str(&ajout.get_untracked()).ok())
                .flatten(),
            offre_retrait_id: (!classe)
                .then(|| Uuid::parse_str(&retrait.get_untracked()).ok())
                .flatten(),
            motif: motif.get_untracked(),
        };
        ecriture.lancer_unique(
            "Vérifiez la liste avant de redéposer la demande.",
            async move {
                session::client().demande_structure_deposer(&s).await?;
                motif.set(String::new());
                Ok("Demande envoyée.".to_string())
            },
        );
    });
    let options = |l: Vec<DemandeStructureOffreDto>| {
        std::iter::once((String::new(), "Aucun".to_string()))
            .chain(l.into_iter().map(|o| (o.id.to_string(), o.libelle)))
            .collect::<Vec<_>>()
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            // Un majeur gère seul son dossier : les parents ne voient pas le formulaire.
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let attente = l.iter().filter(|d| d.etat == "deposee").count();
                view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|d| {
                            let (attente, id) = (d.etat == "deposee", d.id);
                            view! { <Fiche d=d>{attente.then(|| view! {
                                <Bouton variante=Variante::Discret desactive=Signal::derive(move || ecriture.en_cours.get())
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().demande_structure_retirer(id).await?;
                                        Ok("Demande retirée.".to_string())
                                    }))>"Retirer ma demande"</Bouton>
                            })}</Fiche> }
                        }).collect_view()}
                    </ul>
                    {(attente < 2).then(|| view! {
                        <div class="ra-actions">
                            <Selection id=format!("dem-nature-{eleve}") libelle="Je demande" valeur=nature
                                options=vec![("enseignement".to_string(), "Un changement d'enseignement".to_string()), ("classe".to_string(), "Un changement de classe".to_string())]/>
                        </div>
                        {move || (nature.get() == "enseignement").then(|| match contexte.get() {
                            None => view! { <Squelette lignes=1 libelle="Chargement des enseignements…"/> }.into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contexte.refetch())/> }.into_any(),
                            Some(Ok(c)) => view! {
                                <div class="ra-actions">
                                    <Selection id=format!("dem-retrait-{eleve}") libelle="Arrêter" valeur=retrait options=options(c.suivis)/>
                                    <Selection id=format!("dem-ajout-{eleve}") libelle="Suivre" valeur=ajout options=options(c.offres)/>
                                </div>
                            }.into_any(),
                        })}
                        <ChampTexte id=format!("dem-raison-{eleve}") libelle="Pourquoi ce changement ?" valeur=motif/>
                        <Bouton desactive=Signal::derive(move || ecriture.en_cours.get() || motif.get().trim().is_empty())
                            on_click=deposer>"Envoyer la demande"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}
