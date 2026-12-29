//! `/web/apprentissage` : suivi des apprentis (socle 51, lots PBA9 et PBA10). Alertes de risque de rupture à traiter, dérogations de
//! travaux réglementés (échéances à 30 jours, retrait), référents handicap et mobilité. Le serveur juge les droits et les règles ;
//! l'écran affiche. Aucune donnée médicale n'existe dans ces écrans : un avis d'aptitude n'est qu'une date.

use ent_web_api::{AlerteApprentissage, ApiError, DerogationTravaux, ReferentApprentissage};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_cfa::uuid_saisi;
use crate::modules::apprentissage_mineurs::{AteliersReglementes, DossierJeune, FormReferent};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_APPRENTISSAGE: &str = "/web/apprentissage";

/// Codes de travaux saisis séparés par des virgules, des points-virgules ou des retours à la ligne, sans doublon.
pub fn codes_travaux_saisis(texte: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for c in texte.split([',', '\n', ';']) {
        let c = c.trim();
        if !c.is_empty() && !v.iter().any(|x| x == c) {
            v.push(c.to_string());
        }
    }
    v
}

/// Libellé d'une nature d'alerte.
pub fn libelle_nature_alerte(nature: &str) -> &'static str {
    match nature {
        "risque_rupture" => "Risque de rupture",
        "difficulte" => "Difficulté",
        _ => "Autre",
    }
}

pub fn libelle_referent(nature: &str) -> &'static str {
    match nature {
        "handicap" => "Référent handicap",
        "mobilite" => "Référent mobilité",
        _ => "Référent",
    }
}

/// Ton d'une échéance : échue, proche (moins de 30 jours) ou lointaine.
pub fn ton_echeance(jours_restants: i64) -> TonEtat {
    if jours_restants < 0 {
        TonEtat::Mal
    } else if jours_restants <= 30 {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    }
}

pub fn texte_echeance(jours_restants: i64) -> String {
    match jours_restants {
        j if j < 0 => format!("échue depuis {} jour(s)", -j),
        0 => "échéance aujourd'hui".to_string(),
        j => format!("dans {j} jour(s)"),
    }
}

#[component]
pub fn PageApprentissageSuivi() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Apprentis"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Suivi des apprentis".to_string()
            sous_titre="Alertes de rupture, dérogations de travaux réglementés et référents.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <p><a href=super::apprentissage_contrats::ADRESSE_APPRENTISSAGE_CONTRATS>"Contrats et calendrier d'alternance"</a>" · "<a href=super::apprentissage_cfa::ADRESSE_APPRENTISSAGE_CFA>"Échanges avec le CFA, indicateurs et aptitudes"</a>" · "<a href=super::apprentissage_imports::ADRESSE_APPRENTISSAGE_IMPORTS>"Fichiers reçus du CFA"</a>" · "<a href=super::apprentissage_qualite::ADRESSE_APPRENTISSAGE_QUALITE>"Taxe d'apprentissage et conseil de perfectionnement"</a>" · "<a href=super::apprentissage_financement::ADRESSE_APPRENTISSAGE_FINANCEMENT>"Financement et suivi du CFA"</a></p><Alertes/><Contrats/><Derogations/><AteliersReglementes/><DossierJeune/><Referents/> }.into_any(),
        }}
    }
}

/// Libellé court d'un état de contrat.
pub fn libelle_etat_contrat(etat: &str) -> &'static str {
    match etat {
        "projet" => "Projet",
        "signe" => "Signé",
        "transmis_opco" => "Transmis à l'OPCO",
        "depose" => "Déposé",
        "refuse_depot" => "Dépôt refusé",
        "en_cours" => "En cours",
        _ => "État à préciser",
    }
}

/// Date saisie `AAAA-MM-JJ` ; message clair sinon.
pub fn date_saisie(texte: &str) -> Result<chrono::NaiveDate, String> {
    texte
        .trim()
        .parse()
        .map_err(|_| "Date attendue au format AAAA-MM-JJ.".to_string())
}

/// Niveau d'acquisition de 1 à 4, ou rien.
pub fn niveau_saisi(texte: &str) -> Result<Option<i16>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<i16>() {
        Ok(n) if (1..=4).contains(&n) => Ok(Some(n)),
        _ => Err("Le niveau d'acquisition va de 1 à 4.".to_string()),
    }
}

#[component]
fn Contrats() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_contrats().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-contrats">
            <h2 id="ap-contrats" class="vs-section-titre">"Apprentis suivis"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun contrat suivi" message="Aucun contrat d'apprentissage n'est en cours."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <UnContrat contrat=c ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn UnContrat(contrat: ent_web_api::ContratSuiviApi, ecriture: Ecriture) -> impl IntoView {
    let id = contrat.id;
    view! {
        <article class="pile carte">
            <h3>{format!("{} {}", contrat.prenom, contrat.nom)}" "<Badge libelle=libelle_etat_contrat(&contrat.etat) ton=TonEtat::Info/></h3>
            <p>{contrat.diplome_code}" · du "{contrat.debut.to_string()}" au "{contrat.fin.to_string()}</p>
            <FormVisite contrat=id ecriture=ecriture/>
            <FormLivret contrat=id ecriture=ecriture/>
            <FormEntretien contrat=id ecriture=ecriture/>
            <FormAlerte contrat=id ecriture=ecriture/>
        </article>
    }
}

#[component]
fn FormVisite(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("09:00".to_string());
    let lieu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let Ok(h) = chrono::NaiveTime::parse_from_str(heure.get_untracked().trim(), "%H:%M") else {
            return erreur.set(Some("Heure attendue au format HH:MM.".to_string()));
        };
        erreur.set(None);
        let l = lieu.get_untracked();
        // L'heure se saisit à l'heure de Paris et voyage en UTC.
        let instant = crate::noyau::temps::paris_vers_utc(d.and_time(h));
        ecriture.lancer(async move {
            session::client()
                .apprentissage_planifier_visite(contrat, instant, &l)
                .await?;
            Ok("Visite planifiée : le maître d'apprentissage pourra la confirmer.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Planifier une visite en entreprise"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("ap-v-j-{contrat}") libelle="Jour" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("ap-v-h-{contrat}") libelle="Heure" valeur=heure aide="HH:MM, heure de Paris" requis=true/>
                <ChampTexte id=format!("ap-v-l-{contrat}") libelle="Lieu" valeur=lieu aide="Facultatif."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Planifier"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormLivret(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let jour = RwSignal::new(aujourdhui().to_string());
    let appreciation = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let n = match niveau_saisi(&niveau.get_untracked()) {
            Ok(n) => n,
            Err(m) => return erreur.set(Some(m)),
        };
        let (c, l, a) = (
            code.get_untracked(),
            libelle.get_untracked(),
            appreciation.get_untracked(),
        );
        if c.trim().is_empty() || l.trim().is_empty() || a.trim().is_empty() {
            return erreur.set(Some(
                "Code, compétence et appréciation sont obligatoires.".to_string(),
            ));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_saisir_livret(contrat, c.trim(), l.trim(), d, a.trim(), n)
                .await?;
            Ok("Observation ajoutée au livret (chaque saisie est une version).".to_string())
        });
    };
    view! {
        <details>
            <summary>"Compléter le livret (formateur)"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("ap-l-c-{contrat}") libelle="Code de la compétence" valeur=code requis=true/>
                <ChampTexte id=format!("ap-l-t-{contrat}") libelle="Compétence observée" valeur=libelle requis=true/>
                <ChampTexte id=format!("ap-l-j-{contrat}") libelle="Observée le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("ap-l-n-{contrat}") libelle="Niveau d'acquisition" valeur=niveau inputmode="numeric" aide="De 1 à 4 ; facultatif."/>
                <ChampTexte id=format!("ap-l-a-{contrat}") libelle="Appréciation" valeur=appreciation requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter au livret"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormEntretien(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let cr = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let t = cr.get_untracked();
        if t.trim().is_empty() {
            return erreur.set(Some("Le compte rendu est obligatoire.".to_string()));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().apprentissage_creer_entretien(contrat, d, t.trim()).await?;
            Ok("Entretien enregistré en brouillon : il sera signé par l'apprenti, le maître et le formateur.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Enregistrer un entretien tripartite"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("ap-e-j-{contrat}") libelle="Tenu le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("ap-e-c-{contrat}") libelle="Compte rendu" valeur=cr requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormAlerte(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("risque_rupture".to_string());
    let description = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = description.get_untracked();
        if d.trim().is_empty() {
            return erreur.set(Some("Décrivez la difficulté.".to_string()));
        }
        erreur.set(None);
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .apprentissage_signaler(contrat, &n, d.trim())
                .await?;
            Ok("Alerte signalée au coordinateur.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Signaler un risque de rupture"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection
                    id=format!("ap-a-n-{contrat}")
                    libelle="Nature"
                    valeur=nature
                    options=vec![
                        ("risque_rupture".to_string(), "Risque de rupture".to_string()),
                        ("difficulte".to_string(), "Difficulté".to_string()),
                        ("autre".to_string(), "Autre".to_string()),
                    ]
                />
                <ChampTexte id=format!("ap-a-d-{contrat}") libelle="Description" valeur=description requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Signaler"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn Alertes() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_alertes().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-alertes">
            <h2 id="ap-alertes" class="vs-section-titre">"Alertes à traiter"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au suivi des apprentis."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune alerte" message="Aucun risque de rupture n'est signalé."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <UneAlerte alerte=a ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn UneAlerte(alerte: AlerteApprentissage, ecriture: Ecriture) -> impl IntoView {
    let id = alerte.id;
    let traitement = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = traitement.get_untracked();
        if t.trim().is_empty() {
            erreur.set(Some("Indiquez ce qui a été fait.".to_string()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_traiter_alerte(id, t.trim())
                .await?;
            Ok("Alerte traitée.".to_string())
        });
    };
    view! {
        <article class="pile carte">
            <h3>
                {libelle_nature_alerte(&alerte.nature)}" "
                <Badge libelle="À traiter" ton=TonEtat::Avertissement/>
            </h3>
            <p>{alerte.description}</p>
            <p class="fgc-aide">"Signalée le "{alerte.a.date_naive().to_string()}</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("ap-trait-{id}") libelle="Traitement" valeur=traitement requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Marquer comme traitée"</Bouton>
                </div>
            </form>
        </article>
    }
}

#[component]
fn Derogations() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().apprentissage_derogations().await });
    let echeances =
        LocalResource::new(|| async { session::client().apprentissage_echeances(30).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        echeances.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-derog">
            <h2 id="ap-derog" class="vs-section-titre">"Dérogations de travaux réglementés"</h2>
            <FormDerogation ecriture=ecr/>
            {move || match echeances.get() {
                Some(Ok(e)) if !e.is_empty() => view! {
                    <Alerte niveau=Niveau::Avertissement titre="Échéances à moins de 30 jours">
                        <ul>{e.into_iter().map(|x| view! {
                            <li>{x.lieu_libelle}" : "{x.echeance.to_string()}" ("{texte_echeance(x.jours_restants)}")"</li>
                        }).collect_view()}</ul>
                    </Alerte>
                }.into_any(),
                _ => ().into_any(),
            }}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au registre des dérogations."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune dérogation" message="Aucune déclaration n'est enregistrée."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|d| view! { <UneDerogation derogation=d ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

/// Déclaration d'une dérogation de travaux réglementés (mineurs). La preuve de date certaine est une pièce déjà déposée au
/// coffre : on en saisit l'identifiant ; le serveur refuse une preuve absente et une échéance au-delà de 3 ans.
#[component]
fn FormDerogation(ecriture: Ecriture) -> impl IntoView {
    let lieu = RwSignal::new(String::new());
    let codes = RwSignal::new(String::new());
    let le = RwSignal::new(String::new());
    let preuve = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if le.get_untracked().is_empty() {
            le.set(aujourdhui().to_string());
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let l = lieu.get_untracked();
        if l.trim().is_empty() {
            return erreur.set(Some(
                "Le lieu (atelier, plateau technique) est obligatoire.".to_string(),
            ));
        }
        let c = codes_travaux_saisis(&codes.get_untracked());
        if c.is_empty() {
            return erreur.set(Some(
                "Indiquez au moins un type de travaux réglementés.".to_string(),
            ));
        }
        let d = match date_saisie(&le.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let p = match uuid_saisi(&preuve.get_untracked()) {
            Ok(p) => p,
            Err(_) => return erreur.set(Some(
                "L'identifiant de la preuve de date certaine est obligatoire (pièce déjà déposée)."
                    .to_string(),
            )),
        };
        let e = echeance.get_untracked();
        let ech = if e.trim().is_empty() {
            None
        } else {
            match date_saisie(&e) {
                Ok(x) => Some(x),
                Err(m) => return erreur.set(Some(m)),
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_declarer_derogation(l.trim(), &c, d, p, ech)
                .await?;
            Ok("Dérogation déclarée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Déclarer une dérogation"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="dg-l" libelle="Lieu des travaux" valeur=lieu requis=true aide="200 caractères au plus."/>
                <ZoneTexte id="dg-c" libelle="Types de travaux réglementés" valeur=codes requis=true aide="Un code par ligne ou séparés par des virgules."/>
                <ChampTexte id="dg-d" libelle="Déclarée le" valeur=le aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id="dg-p" libelle="Identifiant de la preuve de date certaine" valeur=preuve requis=true aide="Récépissé ou accusé de réception, déposé au préalable."/>
                <ChampTexte id="dg-e" libelle="Échéance" valeur=echeance aide="AAAA-MM-JJ ; 3 ans au plus après la déclaration, 3 ans par défaut."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Déclarer la dérogation"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn UneDerogation(derogation: DerogationTravaux, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = derogation.id;
    let retiree = derogation.retiree_le.is_some();
    let jours = (derogation.echeance - aujourdhui()).num_days();
    view! {
        <article class="pile carte">
            <h3>
                {derogation.lieu_libelle}" "
                {if retiree {
                    view! { <Badge libelle="Retirée" ton=TonEtat::Neutre/> }.into_any()
                } else {
                    view! { <Badge libelle=texte_echeance(jours) ton=ton_echeance(jours)/> }.into_any()
                }}
            </h3>
            <p>"Déclarée le "{derogation.declaree_le.to_string()}", échéance le "{derogation.echeance.to_string()}"."</p>
            {(!retiree).then(|| view! {
                <div class="fgc-actions">
                    <Bouton
                        variante=Variante::Secondaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().apprentissage_retirer_derogation(id, aujourdhui()).await?;
                                Ok("Dérogation retirée : les mineurs concernés ne pourront plus s'inscrire en atelier.".to_string())
                            });
                        })
                    >"Retirer cette dérogation"</Bouton>
                </div>
            })}
        </article>
    }
}

#[component]
fn Referents() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_referents().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-ref">
            <h2 id="ap-ref" class="vs-section-titre">"Référents"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun référent" message="Aucun référent handicap ni mobilité n'est désigné."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|r: ReferentApprentissage| view! {
                    <li>{libelle_referent(&r.nature)}" : "{r.nom}", depuis le "{r.du.to_string()}{r.au.map(|a| format!(" jusqu'au {a}"))}</li>
                }).collect_view()}</ul> }.into_any(),
            }}
            <FormReferent ecriture=ecr/>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_nature_alerte("risque_rupture"), "Risque de rupture");
        assert_eq!(libelle_referent("mobilite"), "Référent mobilité");
        assert_eq!(texte_echeance(-3), "échue depuis 3 jour(s)");
        assert_eq!(texte_echeance(0), "échéance aujourd'hui");
        assert_eq!(texte_echeance(12), "dans 12 jour(s)");
        assert!(matches!(ton_echeance(-1), TonEtat::Mal));
        assert!(matches!(ton_echeance(30), TonEtat::Avertissement));
        assert!(matches!(ton_echeance(31), TonEtat::Ok));
        assert_eq!(libelle_etat_contrat("en_cours"), "En cours");
        assert_eq!(codes_travaux_saisis("a, b\nb;; c ,"), vec!["a", "b", "c"]);
        assert!(codes_travaux_saisis(" , ").is_empty());
        assert!(date_saisie("2026-12-12").is_ok());
        assert!(date_saisie("12/12/2026").is_err());
        assert_eq!(niveau_saisi(" "), Ok(None));
        assert_eq!(niveau_saisi("3"), Ok(Some(3)));
        assert!(niveau_saisi("5").is_err());
    }
}
