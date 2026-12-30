//! **Attestations** (`/web/competences/attestations`, socle 22, lot C5) : savoir nager, sécurité routière (ASSR),
//! Pix, gestes de premiers secours… Enregistrer, voir qui manque, renouveler, corriger ou annuler avec motif.
//! Le serveur décide de tout ; aucun identifiant n'est affiché.

pub mod modele;

use std::collections::HashSet;

use ent_web_api::competences_c5::{Annulation, Attestation, Correction, Saisie, TypeAttestation};
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::*;

pub const ADRESSE: &str = "/web/competences/attestations";

#[derive(Clone)]
struct Donnees {
    types: Vec<TypeAttestation>,
    classes: Vec<ClasseApi>,
}

#[component]
pub fn PageAttestations() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async move {
            let c = session::client();
            let types = c.att_types().await?;
            let classes = c.classes(aujourdhui()).await.unwrap_or_default();
            Ok::<_, ApiError>(Donnees { types, classes })
        }
    });
    // Seuls les types rechargent la page : après une saisie, la classe ou l'élève choisis restent à l'écran.
    let saisie = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| saisie.update(|v| *v += 1)));
    let ecriture_types = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Attestations"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Attestations".to_string()
            sous_titre="Savoir nager, sécurité routière, Pix, secourisme…".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <RetourEcriture ecriture=ecriture_types/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des attestations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let corrige = moteur.get().a("competences.attestations_corriger");
                let gere_types = moteur.get().a("competences.referentiels_gerer");
                let d = StoredValue::new(d);
                view! {
                    {corrige.then(|| view! { <Manquantes donnees=d ecriture=ecriture saisie=saisie/> })}
                    <UnEleve donnees=d ecriture=ecriture corrige=corrige saisie=saisie/>
                    {corrige.then(|| view! { <ARenouveler saisie=saisie/> })}
                    {gere_types.then(|| view! { <Types donnees=d ecriture=ecriture_types/> })}
                }.into_any()
            }
        }}
    }
}

fn options_types(t: &[TypeAttestation]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir un type…".to_string()))
        .chain(
            t.iter()
                .filter(|x| !x.archive)
                .map(|x| (x.id.to_string(), x.libelle.clone())),
        )
        .collect()
}

#[component]
fn Manquantes(
    donnees: StoredValue<Donnees>,
    ecriture: Ecriture,
    saisie: RwSignal<u32>,
) -> impl IntoView {
    let type_id = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let statut = RwSignal::new("obtenue".to_string());
    let date = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let coches = RwSignal::new(HashSet::<Uuid>::new());
    let erreur = RwSignal::new(None::<String>);
    // Une case cochée ne suit pas un changement d'attestation ou de classe : l'élève n'est plus dans la liste affichée.
    Effect::new(move |_| {
        type_id.track();
        classe.track();
        coches.set(HashSet::new());
    });
    let liste = LocalResource::new(move || {
        saisie.track();
        let t = Uuid::parse_str(&type_id.get()).ok();
        let c = Uuid::parse_str(&classe.get()).ok();
        async move {
            match (t, c) {
                (Some(t), Some(c)) => session::client().att_manquantes(t, c).await.map(Some),
                _ => Ok(None),
            }
        }
    });
    let classes: Vec<(String, String)> = donnees.with_value(|d| {
        std::iter::once((String::new(), "Choisir une classe…".to_string()))
            .chain(
                d.classes
                    .iter()
                    .map(|c| (c.id.to_string(), c.libelle.clone())),
            )
            .collect()
    });
    let types = donnees.with_value(|d| options_types(&d.types));
    let enregistrer = move |_| {
        let Ok(t) = Uuid::parse_str(&type_id.get_untracked()) else {
            erreur.set(Some("Choisissez le type.".to_string()));
            return;
        };
        let eleves: Vec<Uuid> = coches.get_untracked().into_iter().collect();
        match lignes_saisie(&eleves, &statut.get_untracked(), &date.get_untracked(), "") {
            Err(m) => erreur.set(Some(m)),
            Ok(lignes) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let n = lignes.len();
                    session::client()
                        .att_saisir(&Saisie {
                            type_id: t,
                            origine: None,
                            lignes,
                        })
                        .await?;
                    coches.set(HashSet::new());
                    Ok(format!("{n} attestation(s) enregistrée(s)."))
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="att-manque">
            <h2 id="att-manque">"Qui ne l'a pas encore ?"</h2>
            <Selection id="att-type".to_string() libelle="Attestation".to_string() valeur=type_id options=types/>
            <Selection id="att-classe".to_string() libelle="Classe".to_string() valeur=classe options=classes/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Recherche des manquants…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez l'attestation et la classe."</p> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p>"Tous les élèves de la classe l'ont (ou en sont dispensés)."</p> }.into_any(),
                Some(Ok(Some(l))) => {
                    let tous: Vec<Uuid> = l.iter().map(|m| m.eleve_id).collect();
                    let n = l.len();
                    view! {
                        <p>{format!("{n} élève(s) sans cette attestation.")}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| coches.set(tous.iter().copied().collect()))>"Tout cocher"</Bouton>
                        <ul>
                            {l.into_iter().map(|m| {
                                let id = m.eleve_id;
                                let coche = RwSignal::new(coches.with_untracked(|s| s.contains(&id)));
                                Effect::new(move |_| coche.set(coches.with(|s| s.contains(&id))));
                                Effect::new(move |_| {
                                    let c = coche.get();
                                    if coches.with_untracked(|s| s.contains(&id)) != c {
                                        coches.update(|s| if c { s.insert(id); } else { s.remove(&id); });
                                    }
                                });
                                view! { <li><Case id=format!("att-el-{id}") libelle=format!("{} {}", m.prenom, m.nom) coche=coche/></li> }
                            }).collect_view()}
                        </ul>
                        <Selection id="att-statut".to_string() libelle="Résultat".to_string() valeur=statut options=options_statuts()/>
                        <ChampTexte id="att-date".to_string() libelle="Obtenue le".to_string() valeur=date genre="date" erreur=Signal::derive(move || erreur.get())/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer pour les élèves cochés"</Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn UnEleve(
    donnees: StoredValue<Donnees>,
    ecriture: Ecriture,
    corrige: bool,
    saisie: RwSignal<u32>,
) -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section class="classe-section" aria-labelledby="att-eleve-titre">
            <h2 id="att-eleve-titre">"Un élève"</h2>
            <RechercheEleve id="att-eleve" libelle="Élève" on_choisir=Callback::new(move |v| choisi.set(Some(v)))/>
            {move || choisi.get().map(|(id, nom)| view! {
                <h3>{nom}</h3>
                <Fiche eleve=id donnees=donnees ecriture=ecriture corrige=corrige saisie=saisie/>
            })}
        </section>
    }
}

#[component]
fn Fiche(
    eleve: Uuid,
    donnees: StoredValue<Donnees>,
    ecriture: Ecriture,
    corrige: bool,
    saisie: RwSignal<u32>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        saisie.track();
        async move { session::client().att_de_l_eleve(eleve).await }
    });
    let type_id = RwSignal::new(String::new());
    let statut = RwSignal::new("obtenue".to_string());
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let types = donnees.with_value(|d| options_types(&d.types));
    let enregistrer = move |_| {
        let Ok(t) = Uuid::parse_str(&type_id.get_untracked()) else {
            erreur.set(Some("Choisissez le type.".to_string()));
            return;
        };
        match lignes_saisie(
            &[eleve],
            &statut.get_untracked(),
            &date.get_untracked(),
            &reference.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(lignes) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .att_saisir(&Saisie {
                            type_id: t,
                            origine: None,
                            lignes,
                        })
                        .await?;
                    Ok("Attestation enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune attestation."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>
                    {l.into_iter().map(|a| view! { <li><Une a=a corrige=corrige ecriture=ecriture/></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <details>
            <summary>"Ajouter une attestation"</summary>
            <Selection id="att-u-type".to_string() libelle="Attestation".to_string() valeur=type_id options=types/>
            <Selection id="att-u-statut".to_string() libelle="Résultat".to_string() valeur=statut options=options_statuts()/>
            <ChampTexte id="att-u-date".to_string() libelle="Obtenue le".to_string() valeur=date genre="date"/>
            <ChampTexte id="att-u-ref".to_string() libelle="Référence (facultatif)".to_string() valeur=reference erreur=Signal::derive(move || erreur.get())/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Une(a: Attestation, corrige: bool, ecriture: Ecriture) -> impl IntoView {
    let annulee = a.statut == "annulee";
    let id = a.id;
    let numero = a.version;
    let statut = RwSignal::new(if annulee {
        "obtenue".to_string()
    } else {
        a.statut.clone()
    });
    let date = RwSignal::new(
        a.obtenue_le
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let motif = RwSignal::new(String::new());
    let renouvelle = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let reference = a.reference_externe.clone();
    let corriger = move |_| {
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            erreur.set(Some("Indiquez le motif.".to_string()));
            return;
        }
        match date_obtention(&statut.get_untracked(), &date.get_untracked()) {
            Err(e) => erreur.set(Some(e)),
            Ok(obtenue_le) => {
                erreur.set(None);
                let c = Correction {
                    version: numero,
                    statut: statut.get_untracked(),
                    obtenue_le,
                    reference_externe: reference.clone(),
                    motif: m,
                    renouvellement: renouvelle.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client().att_corriger(id, &c).await?;
                    Ok("Attestation corrigée.".to_string())
                });
            }
        }
    };
    let annuler = move |_| {
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            erreur.set(Some("Indiquez le motif.".to_string()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .att_annuler(
                    id,
                    &Annulation {
                        version: numero,
                        motif: m,
                    },
                )
                .await?;
            Ok("Attestation annulée.".to_string())
        });
    };
    view! {
        <span>{ligne(&a)}</span>
        {annulee.then(|| view! { <Badge libelle="Annulée".to_string() ton=TonEtat::Mal/> })}
        {(a.statut == "obtenue").then(|| view! {
            <a href=format!("/web/api/competences/attestations/{id}/document") download>"Document (PDF)"</a>
        })}
        {(corrige && !annulee).then(|| view! {
            <details>
                <summary>"Corriger, renouveler ou annuler"</summary>
                <Selection id=format!("att-c-statut-{id}") libelle="Résultat".to_string() valeur=statut options=options_statuts()/>
                <ChampTexte id=format!("att-c-date-{id}") libelle="Obtenue le".to_string() valeur=date genre="date"/>
                <Case id=format!("att-c-renouv-{id}") libelle="C'est un renouvellement" coche=renouvelle/>
                <ChampTexte id=format!("att-c-motif-{id}") libelle="Motif".to_string() valeur=motif erreur=Signal::derive(move || erreur.get())/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(corriger)>"Enregistrer la correction"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(annuler)>"Annuler l'attestation"</Bouton>
            </details>
        })}
    }
}

#[component]
fn ARenouveler(saisie: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        saisie.track();
        async move { session::client().att_a_renouveler(90).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="att-renouv">
            <h2 id="att-renouv">"À renouveler (90 jours)"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Rien à renouveler."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|a| view! {
                            <li>
                                {format!("{} {} — {}, {} le {}", a.prenom, a.nom, a.type_libelle,
                                    if a.expiree { "expirée" } else { "expire" }, jour(a.valable_au))}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Types(donnees: StoredValue<Donnees>, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let mois = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let types = donnees.with_value(|d| d.types.clone());
    let creer = move |_| match nouveau_type(
        &code.get_untracked(),
        &libelle.get_untracked(),
        &mois.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m)),
        Ok(t) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().att_creer_type(&t).await?;
                Ok("Type ajouté.".to_string())
            });
        }
    };
    view! {
        <details>
            <summary>"Les types d'attestation de l'établissement"</summary>
            {if types.is_empty() {
                view! { <EtatVide titre="Aucun type" message="Ajoutez par exemple le savoir nager ou l'ASSR."/> }.into_any()
            } else {
                view! {
                    <ul>
                        {types.into_iter().filter(|t| !t.archive).map(|t| {
                            let id = t.id;
                            let validite = t.duree_validite_mois.map(|m| format!(" (valable {m} mois)")).unwrap_or_default();
                            view! {
                                <li>
                                    {format!("{}{validite}", t.libelle)}" "
                                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Retirer le type {}", t.libelle) en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().att_archiver_type(id).await?;
                                            Ok("Type retiré des choix.".to_string())
                                        });
                                    })>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            <ChampTexte id="att-t-code".to_string() libelle="Code court".to_string() valeur=code/>
            <ChampTexte id="att-t-libelle".to_string() libelle="Libellé".to_string() valeur=libelle/>
            <ChampTexte id="att-t-mois".to_string() libelle="Valable combien de mois (vide : sans limite)".to_string() valeur=mois inputmode="numeric".to_string() erreur=Signal::derive(move || erreur.get())/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Ajouter ce type"</Bouton>
        </details>
    }
}
