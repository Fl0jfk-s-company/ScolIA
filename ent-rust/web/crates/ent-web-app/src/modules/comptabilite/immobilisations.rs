//! Immobilisations, subventions et fonds dédiés (socle 48, lot CG10) : biens en valeur et plan d'amortissement, dotations
//! proposées en brouillard, sortie d'un bien, subventions reçues et quote-part, fonds dédiés. L'écran n'ajoute aucune règle :
//! droits `immobilisations.*`, calcul du plan (30/360), figement après dotation et écritures sont ceux du serveur.

use chrono::NaiveDate;
use ent_types::comptabilite::{
    CorrigerImmobilisationBody, CreerImmobilisationBody, CreerSubventionBody, FondsDedieBody,
    ImmobilisationDto, PlanAmortissementDto, RapportDotationsDto, RecevoirSubventionBody,
    SortirImmobilisationBody, SubventionDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn libelle_categorie(c: &str) -> &'static str {
    match c {
        "logiciel" => "Logiciel",
        "construction" => "Construction",
        "materiel" => "Matériel et outillage",
        "informatique" => "Matériel informatique",
        "mobilier" => "Mobilier",
        _ => "Autre",
    }
}

pub fn libelle_motif_sortie(m: &str) -> &'static str {
    match m {
        "cession" => "cédé",
        "rebut" => "mis au rebut",
        "perte" => "perdu",
        "don" => "donné",
        _ => "sorti",
    }
}

/// « I000001 Vidéoprojecteur (Matériel informatique) : coût 12 000,00 €, 36 mois, mis en service le 01/09/2026, valeur nette 8 000,00 € ».
pub fn ligne_bien(b: &ImmobilisationDto) -> String {
    let duree = b
        .duree_mois
        .map_or_else(|| "non amorti".to_string(), |d| format!("{d} mois"));
    let mut s = format!(
        "{} {} ({}) : coût {}, {}, mis en service le {}, valeur nette {}",
        b.numero,
        b.libelle,
        libelle_categorie(&b.categorie),
        euros(b.cout_centimes),
        duree,
        b.mise_en_service.format("%d/%m/%Y"),
        euros(b.valeur_nette_centimes)
    );
    if let (Some(d), Some(m)) = (b.sortie_le, b.sortie_motif.as_deref()) {
        s.push_str(&format!(
            " — {} le {}",
            libelle_motif_sortie(m),
            d.format("%d/%m/%Y")
        ));
    }
    s
}

pub fn ligne_subvention(s: &SubventionDto) -> String {
    let nature = if s.nature == "investissement" {
        "investissement"
    } else {
        "fonctionnement"
    };
    let mut t = format!(
        "{} {} ({}{}) : notifiée {}, reçue {}",
        s.numero,
        s.objet,
        nature,
        if s.publique { ", publique" } else { "" },
        euros(s.montant_centimes),
        euros(s.recue_centimes)
    );
    if s.reprise_centimes > 0 {
        t.push_str(&format!(", quote-part virée {}", euros(s.reprise_centimes)));
    }
    t
}

pub fn phrase_rapport(r: &RapportDotationsDto) -> String {
    if r.proposees.is_empty() {
        return format!(
            "Rien de nouveau à proposer ({} déjà proposée(s), {} sans dotation).",
            r.deja_proposees, r.sans_dotation
        );
    }
    let total: i64 = r.proposees.iter().map(|p| p.montant_centimes).sum();
    format!(
        "{} écriture(s) proposée(s) en brouillard pour {} ; à valider dans « Écritures ».",
        r.proposees.len(),
        euros(total)
    )
}

fn date(s: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{nom} : date obligatoire."))
}

pub fn composer_bien(
    libelle: &str,
    categorie: &str,
    mise_en_service: &str,
    cout: &str,
    duree_mois: &str,
    facture: &str,
) -> Result<CreerImmobilisationBody, String> {
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 160 {
        return Err("Libellé du bien : 1 à 160 caractères.".into());
    }
    if categorie.is_empty() {
        return Err("Choisissez une catégorie.".into());
    }
    let cout_centimes = centimes_depuis_saisie(cout)?;
    if cout_centimes <= 0 {
        return Err("Le coût est strictement positif.".into());
    }
    let d = duree_mois.trim();
    let duree = if d.is_empty() {
        None
    } else {
        let n: i32 = d
            .parse()
            .map_err(|_| "Durée : un nombre de mois entier.".to_string())?;
        if !(1..=600).contains(&n) {
            return Err("Durée : de 1 à 600 mois.".into());
        }
        Some(n)
    };
    let f = facture.trim();
    Ok(CreerImmobilisationBody {
        libelle: libelle.to_string(),
        categorie: categorie.to_string(),
        mise_en_service: date(mise_en_service, "Mise en service")?,
        cout_centimes,
        duree_mois: duree,
        section_id: None,
        facture_ref: (!f.is_empty()).then(|| f.to_string()),
        bien_id: None,
        subvention_id: None,
    })
}

/// Correction d'un bien : mêmes contrôles de coût et de durée qu'à la création.
pub fn composer_correction(
    mise_en_service: &str,
    cout: &str,
    duree_mois: &str,
) -> Result<CorrigerImmobilisationBody, String> {
    // Libellé et catégorie ne se corrigent pas ici : des valeurs de forme suffisent au contrôle commun.
    let b = composer_bien("bien", "materiel", mise_en_service, cout, duree_mois, "")?;
    Ok(CorrigerImmobilisationBody {
        cout_centimes: b.cout_centimes,
        mise_en_service: b.mise_en_service,
        duree_mois: b.duree_mois,
    })
}

pub fn composer_sortie(
    jour: &str,
    motif: &str,
    prix: &str,
) -> Result<SortirImmobilisationBody, String> {
    if !matches!(motif, "cession" | "rebut" | "perte" | "don") {
        return Err("Choisissez un motif de sortie.".into());
    }
    let prix_cession_centimes = if motif == "cession" {
        Some(centimes_depuis_saisie(prix)?)
    } else {
        None
    };
    Ok(SortirImmobilisationBody {
        date_sortie: date(jour, "Date de sortie")?,
        motif: motif.to_string(),
        prix_cession_centimes,
    })
}

pub fn composer_subvention(
    objet: &str,
    nature: &str,
    publique: bool,
    montant: &str,
    notifiee: &str,
) -> Result<CreerSubventionBody, String> {
    let objet = objet.trim();
    if objet.is_empty() || objet.chars().count() > 200 {
        return Err("Objet : 1 à 200 caractères.".into());
    }
    if !matches!(nature, "fonctionnement" | "investissement") {
        return Err("Choisissez la nature de la subvention.".into());
    }
    let m = centimes_depuis_saisie(montant)?;
    if m <= 0 {
        return Err("Le montant est strictement positif.".into());
    }
    Ok(CreerSubventionBody {
        objet: objet.to_string(),
        nature: nature.to_string(),
        publique,
        montant_centimes: m,
        notifiee_le: date(notifiee, "Date de notification")?,
        financeur_tiers_id: None,
    })
}

pub fn composer_reception(
    montant: &str,
    jour: &str,
    piece: &str,
) -> Result<RecevoirSubventionBody, String> {
    let m = centimes_depuis_saisie(montant)?;
    if m <= 0 {
        return Err("Le montant reçu est strictement positif.".into());
    }
    let p = piece.trim();
    if p.is_empty() || p.chars().count() > 120 {
        return Err(
            "Référence de la pièce (relevé, avis de virement) : 1 à 120 caractères.".into(),
        );
    }
    Ok(RecevoirSubventionBody {
        montant_centimes: m,
        date_reception: date(jour, "Date de réception")?,
        piece_ref: p.to_string(),
    })
}

pub fn composer_fonds(
    subvention: &str,
    exercice: &str,
    report: &str,
) -> Result<FondsDedieBody, String> {
    let subvention_id =
        Uuid::parse_str(subvention).map_err(|_| "Choisissez une subvention.".to_string())?;
    let exercice_id =
        Uuid::parse_str(exercice).map_err(|_| "Choisissez un exercice.".to_string())?;
    let r = if report.trim().is_empty() {
        0
    } else {
        centimes_depuis_saisie(report)?
    };
    Ok(FondsDedieBody {
        subvention_id,
        exercice_id,
        report_centimes: r,
    })
}

fn lignes_plan(p: &PlanAmortissementDto) -> Vec<String> {
    p.lignes
        .iter()
        .map(|l| {
            format!(
                "{} → {} : dotation {}, cumul {}, valeur nette {}{}",
                l.du.format("%d/%m/%Y"),
                l.au.format("%d/%m/%Y"),
                euros(l.dotation_centimes),
                euros(l.cumul_centimes),
                euros(l.valeur_nette_centimes),
                if l.ecriture_id.is_some() {
                    " (proposée)"
                } else {
                    ""
                }
            )
        })
        .collect()
}

fn options_categories() -> Vec<(String, String)> {
    [
        "logiciel",
        "construction",
        "materiel",
        "informatique",
        "mobilier",
    ]
    .iter()
    .map(|c| (c.to_string(), libelle_categorie(c).to_string()))
    .collect()
}

fn options_motifs() -> Vec<(String, String)> {
    [
        ("cession", "Cession"),
        ("rebut", "Mise au rebut"),
        ("perte", "Perte"),
        ("don", "Don"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

fn options_natures() -> Vec<(String, String)> {
    vec![
        ("investissement".into(), "Investissement".into()),
        ("fonctionnement".into(), "Fonctionnement".into()),
    ]
}

fn options_financeur() -> Vec<(String, String)> {
    vec![
        ("oui".into(), "Publique".into()),
        ("non".into(), "Privée".into()),
    ]
}

#[component]
pub fn Immobilisations(
    exercice: RwSignal<String>,
    rev: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    // Suivi (et non lu une fois) : les droits peuvent arriver après le premier affichage.
    let lisible = Memo::new(move |_| moteur.get().a("immobilisations.lire"));
    // Sans le droit de lecture, on n'appelle pas le serveur (trois refus 403 inutiles à chaque affichage).
    let biens = LocalResource::new(move || {
        let (_, lire) = (rev.get(), lisible.get());
        async move {
            if lire {
                session::client().cg_immobilisations().await
            } else {
                Ok(Vec::new())
            }
        }
    });
    let subventions = LocalResource::new(move || {
        let (_, lire) = (rev.get(), lisible.get());
        async move {
            if lire {
                session::client().cg_subventions().await
            } else {
                Ok(Vec::new())
            }
        }
    });
    let fonds = LocalResource::new(move || {
        let (ex, _, lire) = (exercice.get(), rev.get(), lisible.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) if lire => session::client().cg_fonds_dedies(id).await,
                _ => Ok(Vec::new()),
            }
        }
    });
    let choisi = RwSignal::new(String::new());
    let plan = LocalResource::new(move || {
        let (b, _) = (choisi.get(), rev.get());
        async move {
            match Uuid::parse_str(&b) {
                Ok(id) => session::client().cg_plan_amortissement(id).await.map(Some),
                Err(_) => Ok(None::<PlanAmortissementDto>),
            }
        }
    });
    let libelle = RwSignal::new(String::new());
    let categorie = RwSignal::new(String::new());
    let mise = RwSignal::new(String::new());
    let cout = RwSignal::new(String::new());
    let duree = RwSignal::new(String::new());
    let facture = RwSignal::new(String::new());
    let jour_sortie = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let prix = RwSignal::new(String::new());
    let motif_annulation = RwSignal::new(String::new());
    let corr_mise = RwSignal::new(String::new());
    let corr_cout = RwSignal::new(String::new());
    let corr_duree = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let notifiee = RwSignal::new(String::new());
    let publique = RwSignal::new(String::new());
    let choisie = RwSignal::new(String::new());
    let recu = RwSignal::new(String::new());
    let jour_recu = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let fonds_subvention = RwSignal::new(String::new());
    let report = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-immo">
            <h2 id="cg-immo" class="vs-section-titre">"Immobilisations, subventions et fonds dédiés"</h2>
            <p class="texte-attenue">"Les biens se suivent en valeur et s'amortissent en linéaire (30/360). Les dotations de l'exercice se proposent en brouillard ; la validation reste au comptable."</p>
            {move || moteur.get().a("immobilisations.lire").then(|| view! {
                <h3>"Biens en valeur"</h3>
                {move || match biens.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des biens…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| biens.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun bien enregistré."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let options: Vec<(String, String)> = l.iter().map(|b| (b.id.to_string(), format!("{} {}", b.numero, b.libelle))).collect();
                        let sortables: Vec<(String, String)> = l.iter().filter(|b| b.sortie_le.is_none()).map(|b| (b.id.to_string(), format!("{} {}", b.numero, b.libelle))).collect();
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {l.iter().map(|b| view! { <li class="voy-ligne">{ligne_bien(b)}</li> }).collect_view()}
                            </ul>
                            <Selection id="cg-immo-plan" libelle="Plan d'amortissement du bien" valeur=choisi options=options/>
                            {move || match plan.get() {
                                Some(Ok(Some(p))) => view! {
                                    <ul class="voy-liste voy-liste--simple">
                                        {lignes_plan(&p).into_iter().map(|t| view! { <li class="voy-ligne">{t}</li> }).collect_view()}
                                    </ul>
                                }.into_any(),
                                _ => ().into_any(),
                            }}
                            {move || moteur.get().a("immobilisations.gerer").then(|| view! {
                                <details>
                                    <summary>"Sortir un bien"</summary>
                                    <Selection id="cg-immo-sortie-bien" libelle="Bien" valeur=choisi options=sortables.clone()/>
                                    <ChampTexte id="cg-immo-sortie-date" libelle="Date de sortie" valeur=jour_sortie genre="date"/>
                                    <Selection id="cg-immo-sortie-motif" libelle="Motif" valeur=motif options=options_motifs()/>
                                    <ChampTexte id="cg-immo-sortie-prix" libelle="Prix de cession en euros (cession seulement)" valeur=prix/>
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let Ok(id) = Uuid::parse_str(&choisi.get_untracked()) else {
                                            erreur.set(Some("Choisissez un bien.".into()));
                                            return;
                                        };
                                        match composer_sortie(&jour_sortie.get_untracked(), &motif.get_untracked(), &prix.get_untracked()) {
                                            Err(m) => erreur.set(Some(m)),
                                            Ok(b) => {
                                                erreur.set(None);
                                                ecriture.lancer(async move {
                                                    session::client().cg_sortir_immobilisation(id, &b).await?;
                                                    Ok("Sortie enregistrée : l'amortissement s'arrête à cette date.".to_string())
                                                })
                                            }
                                        }
                                    })>"Enregistrer la sortie"</Bouton>
                                </details>
                            })}
                        }.into_any()
                    }
                }}
                {move || moteur.get().a("immobilisations.gerer").then(|| view! {
                    <details>
                        <summary>"Annuler une dotation ou corriger un bien"</summary>
                        <p class="texte-attenue">"Choisissez le bien dans la liste du plan et l'exercice. Une écriture en brouillard est supprimée, une écriture validée est contrepassée. Le bien se corrige ensuite, puis les dotations se proposent de nouveau."</p>
                        <ChampTexte id="cg-immo-annul-motif" libelle="Motif de l'annulation" valeur=motif_annulation/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let (Ok(id), Ok(ex)) = (Uuid::parse_str(&choisi.get_untracked()), Uuid::parse_str(&exercice.get_untracked())) else {
                                erreur.set(Some("Choisissez un bien et un exercice.".into()));
                                return;
                            };
                            let m = motif_annulation.get_untracked().trim().to_string();
                            if m.chars().count() < 3 {
                                erreur.set(Some("Indiquez le motif de l'annulation.".into()));
                                return;
                            }
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().cg_annuler_dotation(id, ex, &m).await?;
                                Ok("Dotation annulée.".to_string())
                            })
                        })>"Annuler la dotation de l'exercice"</Bouton>
                        <ChampTexte id="cg-immo-corr-mise" libelle="Mise en service corrigée" valeur=corr_mise genre="date"/>
                        <ChampTexte id="cg-immo-corr-cout" libelle="Coût corrigé en euros" valeur=corr_cout/>
                        <ChampTexte id="cg-immo-corr-duree" libelle="Durée corrigée en mois (vide : bien non amorti)" valeur=corr_duree/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Ok(id) = Uuid::parse_str(&choisi.get_untracked()) else {
                                erreur.set(Some("Choisissez un bien.".into()));
                                return;
                            };
                            match composer_correction(&corr_mise.get_untracked(), &corr_cout.get_untracked(), &corr_duree.get_untracked()) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(b) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        session::client().cg_corriger_immobilisation(id, &b).await?;
                                        Ok("Bien corrigé.".to_string())
                                    })
                                }
                            }
                        })>"Corriger le bien"</Bouton>
                    </details>
                    <h3>"Dotations de l'exercice"</h3>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match Uuid::parse_str(&exercice.get_untracked()) {
                            Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                            Ok(id) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    let r = session::client().cg_proposer_dotations(id).await?;
                                    Ok(phrase_rapport(&r))
                                })
                            }
                        }
                    })>"Proposer les dotations de l'exercice"</Bouton>
                    <h3>"Nouveau bien"</h3>
                    <ChampTexte id="cg-immo-libelle" libelle="Libellé" valeur=libelle/>
                    <Selection id="cg-immo-categorie" libelle="Catégorie" valeur=categorie options=options_categories()/>
                    <ChampTexte id="cg-immo-mise" libelle="Mise en service" valeur=mise genre="date"/>
                    <ChampTexte id="cg-immo-cout" libelle="Coût d'acquisition en euros" valeur=cout/>
                    <ChampTexte id="cg-immo-duree" libelle="Durée d'amortissement en mois (vide : bien non amorti)" valeur=duree/>
                    <ChampTexte id="cg-immo-facture" libelle="Référence de la facture (facultatif)" valeur=facture/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_bien(&libelle.get_untracked(), &categorie.get_untracked(), &mise.get_untracked(), &cout.get_untracked(), &duree.get_untracked(), &facture.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    let r = session::client().cg_creer_immobilisation(&b).await?;
                                    Ok(format!("Bien {} créé.", r.numero))
                                })
                            }
                        }
                    })>"Créer le bien"</Bouton>
                })}
                <h3>"Subventions"</h3>
                {move || match subventions.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des subventions…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| subventions.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune subvention enregistrée."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let options: Vec<(String, String)> = l.iter().map(|s| (s.id.to_string(), format!("{} {}", s.numero, s.objet))).collect();
                        let fonct: Vec<(String, String)> = l.iter().filter(|s| s.nature == "fonctionnement").map(|s| (s.id.to_string(), format!("{} {}", s.numero, s.objet))).collect();
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {l.iter().map(|s| view! { <li class="voy-ligne">{ligne_subvention(s)}</li> }).collect_view()}
                            </ul>
                            {move || moteur.get().a("immobilisations.gerer").then(|| view! {
                                <Selection id="cg-sub-choisie" libelle="Subvention reçue" valeur=choisie options=options.clone()/>
                                <ChampTexte id="cg-sub-recu" libelle="Montant reçu en euros" valeur=recu/>
                                <ChampTexte id="cg-sub-jour" libelle="Date de réception" valeur=jour_recu genre="date"/>
                                <ChampTexte id="cg-sub-piece" libelle="Référence de la pièce (relevé, avis de virement)" valeur=piece/>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let Ok(id) = Uuid::parse_str(&choisie.get_untracked()) else {
                                        erreur.set(Some("Choisissez une subvention.".into()));
                                        return;
                                    };
                                    match composer_reception(&recu.get_untracked(), &jour_recu.get_untracked(), &piece.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(b) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_recevoir_subvention(id, &b).await?;
                                                Ok("Réception enregistrée (en brouillard pour une subvention d'investissement).".to_string())
                                            })
                                        }
                                    }
                                })>"Enregistrer la réception"</Bouton>
                                <h3>"Fonds dédiés de l'exercice (fonctionnement)"</h3>
                                <Selection id="cg-fonds-sub" libelle="Subvention de fonctionnement" valeur=fonds_subvention options=fonct.clone()/>
                                <ChampTexte id="cg-fonds-report" libelle="Montant non utilisé à reporter, en euros" valeur=report/>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    match composer_fonds(&fonds_subvention.get_untracked(), &exercice.get_untracked(), &report.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(b) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_poser_fonds_dedie(&b).await?;
                                                Ok("Fonds dédié enregistré.".to_string())
                                            })
                                        }
                                    }
                                })>"Enregistrer le fonds dédié"</Bouton>
                            })}
                        }.into_any()
                    }
                }}
                {move || match fonds.get() {
                    Some(Ok(l)) if !l.is_empty() => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.iter().map(|f| view! {
                                <li class="voy-ligne">{format!("{} : à reporter {}, repris de l'exercice précédent {}", f.subvention_numero, euros(f.report_centimes), euros(f.emploi_centimes))}</li>
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                    _ => ().into_any(),
                }}
                {move || moteur.get().a("immobilisations.gerer").then(|| view! {
                    <h3>"Nouvelle subvention"</h3>
                    <ChampTexte id="cg-sub-objet" libelle="Objet" valeur=objet/>
                    <Selection id="cg-sub-nature" libelle="Nature" valeur=nature options=options_natures()/>
                    <Selection id="cg-sub-publique" libelle="Financeur" valeur=publique options=options_financeur()/>
                    <ChampTexte id="cg-sub-montant" libelle="Montant notifié en euros" valeur=montant/>
                    <ChampTexte id="cg-sub-notifiee" libelle="Date de notification" valeur=notifiee genre="date"/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_subvention(&objet.get_untracked(), &nature.get_untracked(), publique.get_untracked() == "oui", &montant.get_untracked(), &notifiee.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    let r = session::client().cg_creer_subvention(&b).await?;
                                    Ok(format!("Subvention {} enregistrée.", r.numero))
                                })
                            }
                        }
                    })>"Enregistrer la subvention"</Bouton>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bien() -> ImmobilisationDto {
        ImmobilisationDto {
            id: Uuid::nil(),
            numero: "I000001".into(),
            libelle: "Vidéoprojecteur".into(),
            categorie: "informatique".into(),
            compte_immobilisation: "218300".into(),
            compte_amortissement: "281830".into(),
            mise_en_service: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            cout_centimes: 1_200_000,
            mode: "lineaire".into(),
            duree_mois: Some(36),
            section_id: None,
            facture_ref: None,
            bien_id: None,
            subvention_id: None,
            amorti_propose_centimes: 400_000,
            valeur_nette_centimes: 800_000,
            sortie_le: None,
            sortie_motif: None,
            prix_cession_centimes: None,
        }
    }

    #[test]
    fn ligne_d_un_bien_et_sortie() {
        let mut b = bien();
        let s = ligne_bien(&b);
        assert!(
            s.contains("I000001") && s.contains("36 mois") && s.contains("01/09/2026"),
            "{s}"
        );
        b.sortie_le = NaiveDate::from_ymd_opt(2027, 3, 1);
        b.sortie_motif = Some("rebut".into());
        assert!(ligne_bien(&b).contains("mis au rebut le 01/03/2027"));
        b.duree_mois = None;
        assert!(ligne_bien(&b).contains("non amorti"));
    }

    #[test]
    fn composition_d_un_bien() {
        let b = composer_bien(
            " Projecteur ",
            "informatique",
            "2026-09-01",
            "1 200,50",
            "36",
            " FF-1 ",
        )
        .unwrap();
        assert_eq!(
            (b.libelle.as_str(), b.cout_centimes, b.duree_mois),
            ("Projecteur", 120_050, Some(36))
        );
        assert_eq!(b.facture_ref.as_deref(), Some("FF-1"));
        assert_eq!(
            composer_bien("X", "mobilier", "2026-09-01", "10", "", "")
                .unwrap()
                .duree_mois,
            None
        );
        assert!(composer_bien(" ", "mobilier", "2026-09-01", "10", "", "").is_err());
        assert!(composer_bien("X", "", "2026-09-01", "10", "", "").is_err());
        assert!(composer_bien("X", "mobilier", "", "10", "", "").is_err());
        assert!(composer_bien("X", "mobilier", "2026-09-01", "0", "", "").is_err());
        assert!(composer_bien("X", "mobilier", "2026-09-01", "10", "601", "").is_err());
        assert!(composer_bien("X", "mobilier", "2026-09-01", "10", "abc", "").is_err());
    }

    #[test]
    fn sortie_subvention_et_fonds() {
        assert_eq!(
            composer_sortie("2027-03-01", "cession", "50")
                .unwrap()
                .prix_cession_centimes,
            Some(5_000)
        );
        assert_eq!(
            composer_sortie("2027-03-01", "rebut", "50")
                .unwrap()
                .prix_cession_centimes,
            None
        );
        assert!(composer_sortie("2027-03-01", "cession", "").is_err());
        assert!(composer_sortie("2027-03-01", "vol", "").is_err());
        let s =
            composer_subvention("Région", "investissement", true, "6 000", "2026-09-15").unwrap();
        assert_eq!((s.montant_centimes, s.publique), (600_000, true));
        assert!(composer_subvention("Région", "autre", true, "6000", "2026-09-15").is_err());
        assert!(composer_reception("100", "2026-10-01", " ").is_err());
        assert_eq!(
            composer_reception("100", "2026-10-01", "RB")
                .unwrap()
                .montant_centimes,
            10_000
        );
        let id = Uuid::from_u128(7);
        assert_eq!(
            composer_fonds(&id.to_string(), &id.to_string(), "")
                .unwrap()
                .report_centimes,
            0
        );
        assert!(composer_fonds("", &id.to_string(), "10").is_err());
    }

    #[test]
    fn phrase_du_rapport() {
        let vide = RapportDotationsDto {
            proposees: vec![],
            deja_proposees: 2,
            sans_dotation: 1,
        };
        assert!(phrase_rapport(&vide).contains("Rien de nouveau"));
    }
}
