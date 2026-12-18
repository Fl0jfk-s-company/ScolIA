//! `/web/postbac/crous` : étudiants boursiers, dispenses d'assiduité, procédure contradictoire et liste CROUS signée puis figée
//! (socle 51, lot PBA5). Le serveur juge les droits (`postbac.crous`, `postbac.crous.signer`) et toutes les règles (aucun signalement
//! pour une absence de moins d'un mois, aucun pendant une dispense, liste figée après signature) ; l'écran déclare. Un boursier est
//! déclaré sans échelon.

use ent_web_api::ListeCrousApi;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_cfa::uuid_saisi;
use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_POSTBAC_CROUS: &str = "/web/postbac/crous";

const NATURES: [&str; 5] = [
    "defaut_assiduite",
    "abandon",
    "reorientation",
    "alternance",
    "absence_examen",
];
const MOTIFS: [&str; 4] = [
    "stage_etranger",
    "situation_particuliere",
    "amenagement_decide",
    "autre",
];
const ISSUES: [&str; 3] = ["justifie", "non_justifie", "sans_reponse"];

/// Libellé de la nature d'une ligne de la liste.
pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "defaut_assiduite" => "Défaut d'assiduité",
        "abandon" => "Abandon",
        "reorientation" => "Réorientation",
        "alternance" => "Passage en alternance",
        _ => "Absence à un examen",
    }
}

/// Libellé du motif d'une dispense d'assiduité.
pub fn libelle_motif(code: &str) -> &'static str {
    match code {
        "stage_etranger" => "Stage à l'étranger",
        "situation_particuliere" => "Situation particulière",
        "amenagement_decide" => "Aménagement décidé",
        _ => "Autre",
    }
}

/// Libellé de l'issue de la procédure contradictoire.
pub fn libelle_issue(code: &str) -> &'static str {
    match code {
        "justifie" => "Absence justifiée",
        "non_justifie" => "Non justifié",
        _ => "Sans réponse dans le délai",
    }
}

/// État d'une liste : modifiable, signée (figée) ou transmise.
pub fn etat_liste(signee: bool, transmise: bool) -> &'static str {
    match (signee, transmise) {
        (_, true) => "Transmise au CROUS",
        (true, false) => "Signée, figée",
        _ => "En préparation",
    }
}

fn options(codes: &[&str], f: fn(&str) -> &'static str) -> Vec<(String, String)> {
    codes
        .iter()
        .map(|c| ((*c).to_string(), f(c).to_string()))
        .collect()
}

#[component]
pub fn PagePostbacCrous() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Étudiants boursiers"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Étudiants boursiers et liste CROUS".to_string()
            sous_titre="Boursiers, dispenses d'assiduité, procédure contradictoire et liste signée par la direction.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Boursiers/><Justificatif/><Liste/> }.into_any(),
        }}
    }
}

#[component]
fn Boursiers() -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let motif = RwSignal::new("situation_particuliere".to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let boursier = move |declarer: bool| {
        let (e, a) = match (
            uuid_saisi(&eleve.get_untracked()),
            uuid_saisi(&annee.get_untracked()),
        ) {
            (Ok(e), Ok(a)) => (e, a),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client().postbac_boursier(e, a, declarer).await?;
            Ok(if declarer {
                "Étudiant déclaré boursier."
            } else {
                "Déclaration retirée."
            }
            .to_string())
        });
    };
    let dispense = move |_| {
        let e = match uuid_saisi(&eleve.get_untracked()) {
            Ok(e) => e,
            Err(m) => return erreur.set(Some(m)),
        };
        let (d, f) = match (
            date_saisie(&du.get_untracked()),
            date_saisie(&au.get_untracked()),
        ) {
            (Ok(d), Ok(f)) => (d, f),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        let m = motif.get_untracked();
        ecr.lancer(async move {
            session::client().postbac_dispense(e, d, f, &m).await?;
            Ok("Dispense d'assiduité enregistrée (direction).".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pc-bours">
            <h2 id="pc-bours" class="vs-section-titre">"Boursiers et dispenses"</h2>
            <p>"L'échelon de bourse n'est jamais enregistré. Une dispense est posée par la direction."</p>
            <div class="fgc-formulaire">
                <ChampTexte id="pc-eleve".to_string() libelle="Identifiant de l'étudiant" valeur=eleve requis=true/>
                <ChampTexte id="pc-annee".to_string() libelle="Identifiant de l'année scolaire" valeur=annee requis=true/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| boursier(true))>"Déclarer boursier"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| boursier(false))>"Retirer la déclaration"</Bouton>
                </div>
                <ChampTexte id="pc-du".to_string() libelle="Dispense du" valeur=du aide="AAAA-MM-JJ"/>
                <ChampTexte id="pc-au".to_string() libelle="au (inclus)" valeur=au aide="AAAA-MM-JJ"/>
                <Selection id="pc-motif".to_string() libelle="Motif de la dispense" valeur=motif options=options(&MOTIFS, libelle_motif)/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(dispense)>"Enregistrer la dispense"</Bouton>
                </div>
            </div>
        </section>
    }
}

#[component]
fn Justificatif() -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let delai = RwSignal::new("8".to_string());
    let demande = RwSignal::new(String::new());
    let issue = RwSignal::new("non_justifie".to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let demander = move |_| {
        let (e, a) = match (
            uuid_saisi(&eleve.get_untracked()),
            uuid_saisi(&annee.get_untracked()),
        ) {
            (Ok(e), Ok(a)) => (e, a),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        let Ok(j) = delai.get_untracked().trim().parse::<i64>() else {
            return erreur.set(Some("Délai attendu en jours (nombre entier).".to_string()));
        };
        erreur.set(None);
        ecr.lancer(async move {
            let d = session::client()
                .postbac_justificatif_demander(e, a, Some(j))
                .await?;
            Ok(format!(
                "Justificatif demandé ; échéance le {}. Identifiant de la demande : {}.",
                d.echeance, d.id
            ))
        });
    };
    let conclure = move |_| {
        let d = match uuid_saisi(&demande.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        let i = issue.get_untracked();
        ecr.lancer(async move {
            session::client()
                .postbac_justificatif_conclure(d, &i)
                .await?;
            Ok(format!("Procédure conclue : {}.", libelle_issue(&i)))
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pc-just">
            <h2 id="pc-just" class="vs-section-titre">"Procédure contradictoire"</h2>
            <p>"Un défaut d'assiduité n'est signalé qu'après une demande de justificatif datée, conclue en défaveur de l'étudiant."</p>
            <div class="fgc-formulaire">
                <ChampTexte id="pj-eleve".to_string() libelle="Identifiant de l'étudiant" valeur=eleve/>
                <ChampTexte id="pj-annee".to_string() libelle="Identifiant de l'année scolaire" valeur=annee/>
                <ChampTexte id="pj-delai".to_string() libelle="Délai de réponse (jours)" valeur=delai aide="8 par défaut."/>
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(demander)>"Demander un justificatif"</Bouton></div>
                <ChampTexte id="pj-demande".to_string() libelle="Identifiant de la demande" valeur=demande/>
                <Selection id="pj-issue".to_string() libelle="Issue" valeur=issue options=options(&ISSUES, libelle_issue)/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(conclure)>"Conclure la procédure"</Bouton></div>
            </div>
        </section>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let courante = RwSignal::new(None::<Uuid>);
    let erreur = RwSignal::new(None::<String>);
    let liste = LocalResource::new(move || async move {
        match courante.get() {
            None => Ok(None),
            Some(l) => session::client().postbac_liste(l).await.map(Some),
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let preparer = move |_| {
        let a = match uuid_saisi(&annee.get_untracked()) {
            Ok(a) => a,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().postbac_liste_preparer(a).await {
                Ok(l) => courante.set(Some(l)),
                Err(e) => erreur.set(Some(e.to_string())),
            }
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pc-liste">
            <h2 id="pc-liste" class="vs-section-titre">"Liste CROUS"</h2>
            <div class="fgc-formulaire">
                <ChampTexte id="pl-annee".to_string() libelle="Identifiant de l'année scolaire" valeur=annee/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire on_click=Callback::new(preparer)>"Préparer ou rouvrir la liste"</Bouton></div>
            </div>
            {move || match (courante.get(), liste.get()) {
                (None, _) | (_, Some(Ok(None))) => view! { <EtatVide titre="Aucune liste ouverte" message="Préparez la liste de l'année pour y ajouter des lignes."/> }.into_any(),
                (_, None) => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                (Some(id), Some(Ok(Some(l)))) => view! { <UneListe id=id liste=l ecriture=ecr/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn UneListe(id: Uuid, liste: ListeCrousApi, ecriture: Ecriture) -> impl IntoView {
    let figee = liste.signee;
    let (signee, transmise) = (liste.signee, liste.transmise);
    view! {
        <article class="carte pile">
            <p><Badge libelle=etat_liste(signee, transmise) ton=TonEtat::Neutre/>" — "{liste.lignes.len()}" ligne(s)."</p>
            {if liste.lignes.is_empty() {
                view! { <EtatVide titre="Liste vide" message="Aucun signalement pour l'instant."/> }.into_any()
            } else {
                view! {
                    <ul>
                        {liste
                            .lignes
                            .into_iter()
                            .map(|x| {
                                let lid = x.id;
                                view! {
                                    <li>
                                        {libelle_nature(&x.nature)}" — étudiant "{x.eleve_id.to_string()}", fait du "{x.date_fait.to_string()}
                                        {(!figee).then(|| view! {
                                            " "
                                            <Bouton
                                                variante=Variante::Secondaire
                                                en_cours=ecriture.en_cours
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().postbac_liste_retirer(lid).await?;
                                                        Ok("Ligne retirée.".to_string())
                                                    });
                                                })
                                            >"Retirer"</Bouton>
                                        })}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any()
            }}
            {(!figee).then(|| view! { <FormLigne liste=id ecriture=ecriture/> })}
            <div class="fgc-actions">
                {(!signee).then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().postbac_liste_etape(id, false).await?;
                            Ok("Liste signée et figée par la direction.".to_string())
                        });
                    })>"Signer la liste (direction)"</Bouton>
                })}
                {(signee && !transmise).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().postbac_liste_etape(id, true).await?;
                            Ok("Transmission constatée.".to_string())
                        });
                    })>"Constater la transmission"</Bouton>
                })}
            </div>
        </article>
    }
}

#[component]
fn FormLigne(liste: Uuid, ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let nature = RwSignal::new("defaut_assiduite".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let demande = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let e = match uuid_saisi(&eleve.get_untracked()) {
            Ok(e) => e,
            Err(m) => return erreur.set(Some(m)),
        };
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let t = demande.get_untracked();
        let dem = if t.trim().is_empty() {
            None
        } else {
            match uuid_saisi(&t) {
                Ok(u) => Some(u),
                Err(m) => return erreur.set(Some(m)),
            }
        };
        erreur.set(None);
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .postbac_liste_ajouter(liste, e, &n, d, dem)
                .await?;
            Ok("Ligne ajoutée à la liste.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ajouter une ligne"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("pl-e-{liste}") libelle="Identifiant de l'étudiant" valeur=eleve requis=true/>
                <Selection id=format!("pl-n-{liste}") libelle="Nature" valeur=nature options=options(&NATURES, libelle_nature)/>
                <ChampTexte id=format!("pl-j-{liste}") libelle="Date du fait" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("pl-d-{liste}") libelle="Demande de justificatif" valeur=demande aide="Obligatoire pour un défaut d'assiduité."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton></div>
            </form>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_de_la_liste() {
        assert_eq!(libelle_nature("defaut_assiduite"), "Défaut d'assiduité");
        assert_eq!(libelle_motif("stage_etranger"), "Stage à l'étranger");
        assert_eq!(libelle_issue("sans_reponse"), "Sans réponse dans le délai");
        for n in NATURES {
            assert!(!libelle_nature(n).is_empty());
        }
    }

    #[test]
    fn etat_de_la_liste() {
        assert_eq!(etat_liste(false, false), "En préparation");
        assert_eq!(etat_liste(true, false), "Signée, figée");
        assert_eq!(etat_liste(true, true), "Transmise au CROUS");
    }
}
