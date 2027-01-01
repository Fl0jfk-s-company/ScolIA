//! `/web/apprentissage/imports` : fichiers reçus du CFA (socle 51, lot PBA8). Un import est une **proposition** : une ligne
//! ne crée jamais de contrat seule (la personne choisit l'élève et l'employeur) et un écart n'est jamais appliqué. Le
//! serveur juge le droit (`interop.cfa`) et toutes les règles ; l'écran lit le fichier collé, l'envoie et affiche.

use chrono::NaiveDate;
use ent_web_api::{
    ApiError, EcartImportApi, EmployeurApprentissageApi, LigneImportApi, LigneImportEnvoi,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_cfa::uuid_saisi;
use crate::modules::apprentissage_choix::ChoixEleveApprentissage;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_APPRENTISSAGE_IMPORTS: &str = "/web/apprentissage/imports";

/// Au plus 5 000 lignes par import (limite du serveur).
const LIGNES_MAX: usize = 5000;

fn date_optionnelle(texte: &str, ligne: usize) -> Result<Option<NaiveDate>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.parse()
        .map(Some)
        .map_err(|_| format!("Ligne {ligne} : date attendue au format AAAA-MM-JJ."))
}

fn vide_en_none(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Nettoie une cellule : espaces, guillemets de CSV et marque d'ordre des octets (BOM) d'un export de tableur.
fn cellule(t: &str) -> &str {
    t.trim_matches(|c: char| c == '\u{feff}' || c == '"' || c.is_whitespace())
}

/// Vrai si la ligne est un en-tête : sa première cellule commence par « ref » ou « réf » (insensible à la casse).
fn est_entete(premiere: &str) -> bool {
    let p = premiere.to_lowercase();
    // Le mot d'en-tête seul : une référence comme « REF-2026-1 » est une donnée, jamais écartée.
    matches!(
        p.trim().trim_end_matches('.'),
        "ref" | "réf" | "reference" | "référence"
    )
}

/// Lit le fichier collé : une ligne par contrat, champs séparés par `;`. Contrats : `référence;SIRET;diplôme;début;fin`.
/// Assiduité : `référence;mois (AAAA-MM-JJ);jours d'absence`. Une première ligne dont la première cellule est le mot
/// « réf » ou « référence » est un en-tête et est ignorée ; toute autre ligne est lue strictement (aucune ligne n'est écartée en silence).
/// Aucune règle métier : le serveur contrôle SIRET, dates, etc.
pub fn lire_fichier(nature: &str, texte: &str) -> Result<Vec<LigneImportEnvoi>, String> {
    let mut lignes = Vec::new();
    let mut premiere = true;
    for (i, brut) in texte.lines().enumerate() {
        let n = i + 1;
        if brut.trim().is_empty() {
            continue;
        }
        let c: Vec<&str> = brut.split(';').map(cellule).collect();
        let champ = |k: usize| c.get(k).copied().unwrap_or("");
        if std::mem::take(&mut premiere) && est_entete(champ(0)) {
            continue;
        }
        let reference = champ(0).to_string();
        if reference.is_empty() {
            return Err(format!("Ligne {n} : la référence du contrat est vide."));
        }
        let ligne = if nature == "assiduite" {
            let absents = champ(2)
                .parse::<i32>()
                .map_err(|_| format!("Ligne {n} : nombre de jours d'absence attendu."))?;
            LigneImportEnvoi {
                reference,
                siret: None,
                diplome_code: None,
                debut: None,
                fin: None,
                mois: date_optionnelle(champ(1), n)?,
                jours_absents_cfa: Some(absents),
            }
        } else {
            LigneImportEnvoi {
                reference,
                siret: vide_en_none(champ(1)),
                diplome_code: vide_en_none(champ(2)),
                debut: date_optionnelle(champ(3), n)?,
                fin: date_optionnelle(champ(4), n)?,
                mois: None,
                jours_absents_cfa: None,
            }
        };
        lignes.push(ligne);
        if lignes.len() > LIGNES_MAX {
            return Err(format!("Un import compte {LIGNES_MAX} lignes au plus."));
        }
    }
    if lignes.is_empty() {
        return Err("Le fichier ne contient aucune ligne.".to_string());
    }
    Ok(lignes)
}

pub fn libelle_ecart(nature: &str) -> &'static str {
    match nature {
        "contrat_inconnu" => "Contrat inconnu de ScolIA",
        "siret" => "SIRET différent",
        "diplome" => "Diplôme différent",
        "debut" => "Début différent",
        "fin" => "Fin différente",
        "absences" => "Jours d'absence en centre différents",
        _ => "Écart",
    }
}

pub fn libelle_statut_ligne(statut: &str) -> (&'static str, TonEtat) {
    match statut {
        "proposee" => ("À traiter", TonEtat::Avertissement),
        "validee" => ("Validée", TonEtat::Ok),
        "rejetee" => ("Rejetée", TonEtat::Neutre),
        _ => ("Autre état", TonEtat::Neutre),
    }
}

fn detail_ligne(l: &LigneImportApi) -> String {
    let mut p: Vec<String> = Vec::new();
    if let Some(s) = &l.siret {
        p.push(format!("SIRET {s}"));
    }
    if let Some(d) = &l.diplome_code {
        p.push(format!("diplôme {d}"));
    }
    if let (Some(a), Some(b)) = (l.debut, l.fin) {
        p.push(format!("du {a} au {b}"));
    }
    if let Some(m) = l.mois {
        p.push(format!("mois {m}"));
    }
    if let Some(j) = l.jours_absents_cfa {
        p.push(format!("{j} jour(s) d'absence en centre"));
    }
    p.join(" · ")
}

#[component]
pub fn PageApprentissageImports() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Fichiers du CFA"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Fichiers reçus du CFA".to_string()
            sous_titre="Un fichier est une proposition : rien ne s'applique sans votre validation, et les écarts ne se corrigent jamais seuls.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Imports/> }.into_any(),
        }}
    }
}

#[component]
fn Imports() -> impl IntoView {
    let courant = RwSignal::new(None::<Uuid>);
    view! {
        <Reception courant=courant/>
        {move || courant.get().map(|id| view! { <Suite import=id/> })}
    }
}

#[component]
fn Reception(courant: RwSignal<Option<Uuid>>) -> impl IntoView {
    let echanges =
        LocalResource::new(|| async { session::client().apprentissage_echanges_cfa().await });
    let echange = RwSignal::new(String::new());
    let nature = RwSignal::new("contrats".to_string());
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let id = match uuid_saisi(&echange.get_untracked()) {
            Ok(i) => i,
            Err(_) => return erreur.set(Some("Choisissez l'échange concerné.".to_string())),
        };
        let nat = nature.get_untracked();
        let lignes = match lire_fichier(&nat, &texte.get_untracked()) {
            Ok(l) => l,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            let imp = session::client()
                .apprentissage_recevoir_import(id, &nat, &lignes)
                .await?;
            courant.set(Some(imp));
            Ok(format!(
                "{} ligne(s) reçue(s), à traiter ci-dessous.",
                lignes.len()
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="imp-rec">
            <h2 id="imp-rec" class="vs-section-titre">"Recevoir un fichier"</h2>
            {move || match echanges.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux échanges avec le CFA."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echanges.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun échange déclaré" message="Déclarez d'abord l'échange avec le CFA, sur la page des échanges."/> }.into_any(),
                Some(Ok(l)) => {
                    let options = l.into_iter().filter(|e| e.actif).map(|e| (e.id.to_string(), e.cfa_libelle)).collect::<Vec<_>>();
                    // La liste montre son premier échange : la valeur envoyée doit être la même.
                    if echange.get_untracked().is_empty() {
                        if let Some((v, _)) = options.first() {
                            echange.set(v.clone());
                        }
                    }
                    view! {
                        <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                            <Selection id="imp-e" libelle="Échange" valeur=echange options=options/>
                            <Selection id="imp-n" libelle="Contenu du fichier" valeur=nature options=vec![
                                ("contrats".to_string(), "Contrats (référence;SIRET;diplôme;début;fin)".to_string()),
                                ("assiduite".to_string(), "Assiduité (référence;mois;jours d'absence)".to_string()),
                            ]/>
                            <ZoneTexte id="imp-t" libelle="Fichier du CFA" valeur=texte aide="Une ligne par contrat, champs séparés par un point-virgule, dates en AAAA-MM-JJ. Collez le contenu du fichier."/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Recevoir le fichier"</Bouton></div>
                        </form>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Suite(import: Uuid) -> impl IntoView {
    let lignes = LocalResource::new(move || async move {
        session::client().apprentissage_import_lignes(import).await
    });
    let ecarts = LocalResource::new(move || async move {
        session::client().apprentissage_import_ecarts(import).await
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        lignes.refetch();
        ecarts.refetch();
    }));
    let employeurs =
        LocalResource::new(|| async { session::client().apprentissage_employeurs().await });
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="imp-lig">
            <h2 id="imp-lig" class="vs-section-titre">"Lignes reçues"</h2>
            {move || match lignes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    // Les entreprises sont attendues avant d'afficher les lignes, pour préchoisir par SIRET.
                    match employeurs.get() {
                        None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                        Some(r) => {
                            let e = r.unwrap_or_default();
                            l.into_iter().map(|x| view! { <UneLigne ligne=x ecriture=ecr employeurs=e.clone()/> }).collect_view().into_any()
                        }
                    }
                }
            }}
        </section>
        <section class="fgc-section" aria-labelledby="imp-eca">
            <h2 id="imp-eca" class="vs-section-titre">"Écarts avec ScolIA"</h2>
            <p>"Les écarts sont recalculés à chaque affichage, même après validation d'une ligne ; ils sont signalés, jamais appliqués : corrigez le contrat sur sa fiche si le fichier du CFA fait foi."</p>
            {move || match ecarts.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun écart" message="Aucun écart n'est relevé à cet instant entre le fichier et les contrats de ScolIA."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(vue_ecart).collect_view().into_any(),
            }}
        </section>
    }
}

fn vue_ecart(e: EcartImportApi) -> impl IntoView {
    view! {
        <article class="pile carte">
            <h3>{e.reference}" · "{libelle_ecart(&e.nature)}</h3>
            <p>"CFA : "{e.valeur_cfa}" · ScolIA : "{e.valeur_scolia}</p>
        </article>
    }
}

#[component]
fn UneLigne(
    ligne: LigneImportApi,
    ecriture: Ecriture,
    employeurs: Vec<EmployeurApprentissageApi>,
) -> impl IntoView {
    let id = ligne.id;
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    // L'entreprise du même SIRET que la ligne est préchoisie.
    let employeur = RwSignal::new(
        ligne
            .siret
            .as_deref()
            .and_then(|s| employeurs.iter().find(|e| e.siret.as_deref() == Some(s)))
            .map(|e| e.id.to_string())
            .unwrap_or_default(),
    );
    let mut choix = vec![(String::new(), "Choisir l'employeur".to_string())];
    choix.extend(employeurs.iter().map(|e| {
        let siret = e
            .siret
            .as_deref()
            .map(|s| format!(" ({s})"))
            .unwrap_or_default();
        (e.id.to_string(), format!("{}{siret}", e.raison_sociale))
    }));
    let erreur = RwSignal::new(None::<String>);
    let (libelle, ton) = libelle_statut_ligne(&ligne.statut);
    let a_traiter = ligne.statut == "proposee";
    let contrat = ligne.mois.is_none();
    let valider = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            return erreur.set(Some("Cherchez et choisissez l'élève.".to_string()));
        };
        let Ok(m) = Uuid::parse_str(&employeur.get_untracked()) else {
            return erreur.set(Some("Choisissez l'employeur.".to_string()));
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_valider_ligne(id, e, m)
                .await?;
            Ok("Contrat créé à partir de la ligne.".to_string())
        });
    };
    let rejeter = move |_| {
        ecriture.lancer(async move {
            session::client().apprentissage_rejeter_ligne(id).await?;
            Ok("Ligne rejetée.".to_string())
        });
    };
    view! {
        <article class="pile carte">
            <h3>{ligne.reference.clone()}" "<Badge libelle=libelle.to_string() ton=ton/></h3>
            <p>{detail_ligne(&ligne)}</p>
            {(a_traiter && contrat).then(|| view! {
                <ChoixEleveApprentissage id=format!("imp-el-{id}") choisi=eleve/>
                <Selection id=format!("imp-em-{id}") libelle="Employeur" valeur=employeur options=choix.clone()/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Valider et créer le contrat"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(rejeter)>"Rejeter"</Bouton>
                </div>
            })}
            {(a_traiter && !contrat).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(rejeter)>"Rejeter"</Bouton>
                </div>
            })}
        </article>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrats_avec_entete() {
        let l = lire_fichier(
            "contrats",
            "ref;siret;diplome;debut;fin\nC1;12345678901234;BTSMCO;2026-09-01;2028-08-31\n\nC2;;BTSMCO;2026-09-01;2027-08-31",
        )
        .unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].reference, "C1");
        assert_eq!(l[0].siret.as_deref(), Some("12345678901234"));
        assert_eq!(l[1].siret, None);
        assert_eq!(l[1].fin, "2027-08-31".parse().ok());
    }

    #[test]
    fn assiduite_avec_et_sans_entete() {
        let l = lire_fichier("assiduite", "ref;mois;absents\nC1;2026-10-01;3").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].jours_absents_cfa, Some(3));
        assert_eq!(l[0].mois, "2026-10-01".parse().ok());
        assert_eq!(
            lire_fichier("assiduite", "C1;2026-10-01;0").unwrap().len(),
            1
        );
    }

    #[test]
    fn erreurs_lisibles() {
        assert_eq!(
            lire_fichier("assiduite", "REF-1;2026-10-01;3")
                .unwrap()
                .len(),
            1
        );
        assert!(lire_fichier("contrats", "").is_err());
        assert!(lire_fichier("contrats", ";x;y;2026-09-01;2027-09-01")
            .unwrap_err()
            .contains("référence"));
        assert!(lire_fichier(
            "contrats",
            "C1;s;d;2026-09-01;2027-09-01\nC2;s;d;pas-une-date;2027-09-01"
        )
        .unwrap_err()
        .contains("Ligne 2"));
        assert!(
            lire_fichier("assiduite", "C1;2026-10-01;3\nC2;2026-10-01;x")
                .unwrap_err()
                .contains("absence")
        );
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_ecart("siret"), "SIRET différent");
        assert_eq!(libelle_statut_ligne("proposee").0, "À traiter");
    }
}
