//! `/web/postbac/statut` : statut d'apprenant daté d'un élève et reprise des inscriptions sans période (socle 51, lot PBA1).
//! Le serveur juge les droits (`eleves.scolarite.gerer`, `eleves.lire`) et toutes les règles ; l'écran déclare. Une période n'est
//! jamais réécrite : changer de statut ferme la période ouverte à la date du fait.

use ent_web_api::{ApercuMasseApi, ApiError, PeriodeStatutApi, SaisieMasse};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_POSTBAC_STATUT: &str = "/web/postbac/statut";

const STATUTS: [&str; 6] = [
    "scolaire",
    "etudiant",
    "apprenti",
    "apprenti_sans_contrat",
    "stagiaire_formation_continue",
    "autre",
];
const SOURCES: [&str; 5] = ["inscription", "contrat", "rupture", "decision", "reprise"];

/// Libellé d'un statut d'apprenant.
pub fn libelle_statut(code: &str) -> &'static str {
    match code {
        "scolaire" => "Élève",
        "etudiant" => "Étudiant",
        "apprenti" => "Apprenti",
        "apprenti_sans_contrat" => "Apprenti sans contrat",
        "stagiaire_formation_continue" => "Stagiaire de la formation continue",
        _ => "Autre",
    }
}

/// Libellé de l'origine d'un changement de statut.
pub fn libelle_source(code: &str) -> &'static str {
    match code {
        "inscription" => "Inscription",
        "contrat" => "Contrat",
        "rupture" => "Rupture de contrat",
        "decision" => "Décision de l'établissement",
        _ => "Reprise de l'existant",
    }
}

/// Texte d'une période : « du … au … » ou « depuis le … » tant qu'elle est ouverte.
pub fn texte_periode(du: chrono::NaiveDate, au: Option<chrono::NaiveDate>) -> String {
    match au {
        Some(a) => format!("du {du} au {a} (exclu)"),
        None => format!("depuis le {du}"),
    }
}

fn options_statut() -> Vec<(String, String)> {
    STATUTS
        .iter()
        .map(|s| ((*s).to_string(), libelle_statut(s).to_string()))
        .collect()
}

#[component]
pub fn PagePostbacStatut() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Statut d'apprenant"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Statut d'apprenant".to_string()
            sous_titre="Périodes datées (élève, étudiant, apprenti…), changements et reprise de l'existant.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Historique/><Masse/><Reprise/> }.into_any(),
        }}
    }
}

#[component]
fn Historique() -> impl IntoView {
    let eleve = RwSignal::new(None::<Uuid>);
    let nom = RwSignal::new(String::new());
    let liste = LocalResource::new(move || async move {
        match eleve.get() {
            None => Ok(Vec::new()),
            Some(e) => session::client().postbac_statut_historique(e).await,
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ps-histo">
            <h2 id="ps-histo" class="vs-section-titre">"Historique d'un élève"</h2>
            <RechercheEleve
                id="ps-eleve"
                libelle="Rechercher un élève"
                on_choisir=Callback::new(move |(u, l)| {
                    nom.set(l);
                    eleve.set(Some(u));
                })
            />
            {move || eleve.get().map(|_| view! { <p>"Élève affiché : "<strong>{nom.get()}</strong></p> })}
            {move || match (eleve.get(), liste.get()) {
                (None, _) => ().into_any(),
                (_, None) => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                (_, Some(Err(ApiError::Interdit(_)))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au statut de cet élève."/> }.into_any(),
                (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                (_, Some(Ok(l))) if l.is_empty() => view! { <EtatVide titre="Aucune période" message="Aucun statut daté : ouvrez la première période ci-dessous."/> }.into_any(),
                (Some(e), Some(Ok(l))) => view! { <Periodes eleve=e periodes=l ecriture=ecr/> }.into_any(),
            }}
            {move || eleve.get().map(|e| view! { <FormStatut eleve=e ecriture=ecr/> })}
        </section>
    }
}

#[component]
fn Periodes(eleve: Uuid, periodes: Vec<PeriodeStatutApi>, ecriture: Ecriture) -> impl IntoView {
    let aujourd = aujourdhui();
    view! {
        <ul class="pile">
            {periodes
                .into_iter()
                .map(|p| {
                    let a_venir = p.du > aujourd;
                    let id = p.id;
                    view! {
                        <li class="carte">
                            <Badge libelle=libelle_statut(&p.statut) ton=TonEtat::Neutre/>
                            " "{texte_periode(p.du, p.au)}" — "{libelle_source(&p.source)}
                            {a_venir.then(|| view! {
                                " "
                                <Bouton
                                    variante=Variante::Secondaire
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().postbac_statut_annuler(eleve, id, None).await?;
                                            Ok("Changement à venir annulé.".to_string())
                                        });
                                    })
                                >"Annuler ce changement à venir"</Bouton>
                            })}
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
}

#[component]
fn FormStatut(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let statut = RwSignal::new("etudiant".to_string());
    let source = RwSignal::new("decision".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        let (s, o, m) = (
            statut.get_untracked(),
            source.get_untracked(),
            motif.get_untracked(),
        );
        // Changer ferme la période ouverte ; le serveur refuse si aucune période n'existe, il faut alors l'ouvrir.
        let changer = o != "inscription" && o != "reprise";
        ecriture.lancer(async move {
            let m = (!m.trim().is_empty()).then_some(m);
            session::client()
                .postbac_statut_poser(eleve, changer, &s, d, &o, m.as_deref())
                .await?;
            Ok(format!("Statut « {} » enregistré.", libelle_statut(&s)))
        });
    };
    let sources = SOURCES
        .iter()
        .map(|s| ((*s).to_string(), libelle_source(s).to_string()))
        .collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Poser ou changer le statut"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="ps-statut".to_string() libelle="Nouveau statut" valeur=statut options=options_statut()/>
                <Selection id="ps-source".to_string() libelle="Origine" valeur=source options=sources/>
                <ChampTexte id="ps-jour".to_string() libelle="Date d'effet" valeur=jour aide="AAAA-MM-JJ ; une date future programme un changement." requis=true/>
                <ChampTexte id="ps-motif".to_string() libelle="Motif" valeur=motif aide="Facultatif, 500 caractères au plus."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton></div>
            </form>
        </details>
    }
}

/// Libellé d'une ligne d'aperçu du changement en masse.
pub fn texte_ligne_masse(action: &str, avant: Option<&str>, refus: Option<&str>) -> String {
    match action {
        "ouvrir" => "première période".to_string(),
        "changer" => format!("remplace « {} »", avant.map_or("?", libelle_statut)),
        _ => format!("non modifié : {}", refus.unwrap_or("refusé")),
    }
}

/// PBA-271 : changement de statut en masse, aperçu puis confirmation. Toute modification des choix invalide l'aperçu.
#[component]
fn Masse() -> impl IntoView {
    let groupes = LocalResource::new(|| async { session::client().postbac_statut_groupes().await });
    let groupe = RwSignal::new(String::new());
    let eleves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let statut = RwSignal::new("apprenti".to_string());
    let source = RwSignal::new("decision".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let motif = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<(SaisieMasse, ApercuMasseApi)>);
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(move |_| apercu.set(None)));
    // Les choix courants ; lecture suivie, pour invalider l'aperçu à toute modification.
    let saisie = move || -> Result<SaisieMasse, String> {
        let m = motif.get();
        Ok(SaisieMasse {
            eleve_ids: eleves.get().iter().map(|e| e.0).collect(),
            groupe_id: groupe.get().parse::<Uuid>().ok(),
            statut: statut.get(),
            date_effet: date_saisie(&jour.get())?,
            source: source.get(),
            motif: (!m.trim().is_empty()).then(|| m.trim().to_string()),
        })
    };
    let previsualiser = move |_: ()| {
        let s = match saisie() {
            Ok(s) if s.groupe_id.is_none() && s.eleve_ids.is_empty() => {
                return erreur.set(Some(
                    "Choisissez un groupe ou ajoutez des élèves.".to_string(),
                ))
            }
            Ok(s) => s,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().postbac_masse_apercu(&s).await {
                Ok(a) => apercu.set(Some((s, a))),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        });
    };
    let sources = SOURCES
        .iter()
        .filter(|s| !matches!(**s, "inscription" | "reprise"))
        .map(|s| ((*s).to_string(), libelle_source(s).to_string()))
        .collect::<Vec<_>>();
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ps-masse">
            <h2 id="ps-masse" class="vs-section-titre">"Changer le statut de plusieurs élèves"</h2>
            {move || match groupes.get() {
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Aucun".to_string())];
                    o.extend(l.into_iter().map(|g| (g.id.to_string(), g.libelle)));
                    view! { <Selection id="pm-groupe" libelle="Groupe ou classe" valeur=groupe options=o/> }.into_any()
                }
                _ => ().into_any(),
            }}
            <RechercheEleve
                id="pm-eleve"
                libelle="Ajouter un élève"
                on_choisir=Callback::new(move |(u, l): (Uuid, String)| {
                    eleves.update(|v| if !v.iter().any(|e| e.0 == u) { v.push((u, l)) });
                })
            />
            {move || (!eleves.get().is_empty()).then(|| view! {
                <p>"Élèves ajoutés : "{eleves.get().into_iter().map(|e| e.1).collect::<Vec<_>>().join(", ")}" "
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleves.set(Vec::new()))>"Vider"</Bouton></p>
            })}
            <Selection id="pm-statut" libelle="Nouveau statut" valeur=statut options=options_statut()/>
            <Selection id="pm-source" libelle="Origine" valeur=source options=sources/>
            <ChampTexte id="pm-jour" libelle="Date d'effet" valeur=jour aide="AAAA-MM-JJ" requis=true/>
            <ChampTexte id="pm-motif" libelle="Motif" valeur=motif aide="Facultatif."/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(previsualiser)>"Prévisualiser"</Bouton>
            {move || {
                let courante = saisie().ok();
                apercu.get().filter(|(s, _)| Some(s) == courante.as_ref()).map(|(s, a)| {
                    let n = a.lignes.iter().filter(|l| l.action != "refus").count();
                    let empreinte = a.empreinte.clone();
                    view! {
                        <ul>{a.lignes.into_iter().map(|l| view! {
                            <li>{l.libelle}" : "{texte_ligne_masse(&l.action, l.statut_avant.as_deref(), l.refus.as_deref())}</li>
                        }).collect_view()}</ul>
                        {(a.ignores > 0).then(|| view! { <p>{format!("{} élève(s) non accessible(s), non modifié(s).", a.ignores)}</p> })}
                        {(n > 0).then(|| view! {
                            <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                let (s, e) = (s.clone(), empreinte.clone());
                                ecr.lancer(async move {
                                    let k = session::client().postbac_masse_appliquer(&s, &e).await?;
                                    Ok(format!("{k} statut(s) modifié(s)."))
                                });
                            })>{format!("Confirmer le changement pour {n} élève(s)")}</Bouton>
                        })}
                    }
                })
            }}
        </section>
    }
}

#[component]
fn Reprise() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().postbac_statut_reprise().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ps-reprise">
            <h2 id="ps-reprise" class="vs-section-titre">"Reprise de l'existant"</h2>
            <p>"Une proposition par inscription sans période. Le statut « autre » n'est jamais converti seul : choisissez-le."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès à la reprise."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à reprendre" message="Toutes les inscriptions ont un statut daté."/> }.into_any(),
                Some(Ok(l)) => l
                    .into_iter()
                    .map(|p| {
                        let choix = RwSignal::new(p.statut_propose.clone().unwrap_or_else(|| "autre".to_string()));
                        let insc = p.inscription_id;
                        let connu = p.statut_propose.is_some();
                        view! {
                            <article class="carte">
                                <p>"Élève "{p.eleve_id.to_string()}" : colonne annuelle « "{libelle_statut(&p.statut_colonne)}" », période proposée "{texte_periode(p.du, None)}"."</p>
                                {(!connu).then(|| view! { <Selection id=format!("rp-{insc}") libelle="Statut à retenir" valeur=choix options=options_statut()/> })}
                                <Bouton
                                    variante=Variante::Secondaire
                                    en_cours=ecr.en_cours
                                    on_click=Callback::new(move |_| {
                                        let c = choix.get_untracked();
                                        ecr.lancer(async move {
                                            let sel = if connu { None } else { Some(c.as_str()) };
                                            session::client().postbac_statut_reprendre(insc, sel).await?;
                                            Ok("Période ouverte.".to_string())
                                        });
                                    })
                                >"Ouvrir la période"</Bouton>
                            </article>
                        }
                    })
                    .collect_view()
                    .into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn ligne_d_apercu_en_masse() {
        assert_eq!(texte_ligne_masse("ouvrir", None, None), "première période");
        assert_eq!(
            texte_ligne_masse("changer", Some("etudiant"), None),
            "remplace « Étudiant »"
        );
        assert!(texte_ligne_masse("refus", None, Some("déjà en cours")).contains("déjà en cours"));
    }

    #[test]
    fn libelles_de_statut_et_de_source() {
        assert_eq!(libelle_statut("apprenti"), "Apprenti");
        assert_eq!(libelle_statut("inconnu"), "Autre");
        assert_eq!(libelle_source("rupture"), "Rupture de contrat");
        for s in STATUTS {
            assert!(!libelle_statut(s).is_empty());
        }
    }

    #[test]
    fn texte_de_periode_ouverte_ou_close() {
        let du = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let au = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        assert_eq!(texte_periode(du, None), "depuis le 2026-09-01");
        assert_eq!(
            texte_periode(du, Some(au)),
            "du 2026-09-01 au 2027-01-05 (exclu)"
        );
    }
}
