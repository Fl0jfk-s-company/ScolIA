//! Ventilation analytique à l'écran (CG11) : clés de répartition (liste, définition) et ventilation d'une ligne d'écriture en
//! brouillard (par une clé, ou en entier sur une section). Droits du serveur : `comptabilite.parametrer` pour les clés,
//! `comptabilite.saisir` pour les lignes ; le total des parts égale le montant de la ligne (contrôlé côté serveur).

use ent_types::comptabilite::{
    AxeDto, ClePartBody, CleRepartitionDto, DefinirCleBody, EcritureDto, PartAnalytiqueBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const MODES_CLE: [(&str, &str); 3] = [
    ("manuelle", "Poids saisis"),
    ("surface", "Surfaces"),
    ("effectifs", "Effectifs"),
];

/// Montant en centimes d'une ligne d'écriture (débit ou crédit).
pub fn montant_ligne(debit: i64, credit: i64) -> i64 {
    debit.max(credit)
}

/// « Entretien (CLE-ENT) · poids : Collège 60, Lycée 40 ».
pub fn phrase_cle(c: &CleRepartitionDto) -> String {
    let parts: Vec<String> = c
        .parts
        .iter()
        .map(|p| format!("{} {}", p.section_code, p.poids))
        .collect();
    format!(
        "{} ({}) · {}{}",
        c.libelle,
        c.code,
        MODES_CLE
            .iter()
            .find(|(m, _)| *m == c.mode)
            .map_or("mode inconnu", |(_, l)| *l),
        if parts.is_empty() {
            String::new()
        } else {
            format!(" · poids : {}", parts.join(", "))
        }
    )
}

/// Définition d'une clé : code (minuscules, chiffres, tiret bas), libellé, au moins une section au poids strictement positif.
pub fn composer_cle(
    code: &str,
    libelle: &str,
    mode: &str,
    poids: &[(Uuid, String)],
) -> Result<DefinirCleBody, String> {
    let code = code.trim();
    if !(2..=40).contains(&code.len())
        || !code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("Code : 2 à 40 caractères, minuscules, chiffres et tiret bas.".into());
    }
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 120 {
        return Err("Libellé : 1 à 120 caractères.".into());
    }
    if !MODES_CLE.iter().any(|(m, _)| *m == mode) {
        return Err("Choisissez le mode de la clé.".into());
    }
    let mut parts = Vec::new();
    for (section_id, saisie) in poids {
        let s = saisie.trim();
        if s.is_empty() || s == "0" {
            continue;
        }
        let p: i64 = s
            .parse()
            .map_err(|_| "Poids : des nombres entiers.".to_string())?;
        if p <= 0 {
            return Err("Poids : strictement positifs.".into());
        }
        parts.push(ClePartBody {
            section_id: *section_id,
            poids: p,
        });
    }
    if parts.is_empty() {
        return Err("Donnez un poids à au moins une section.".into());
    }
    Ok(DefinirCleBody {
        code: code.to_string(),
        libelle: libelle.to_string(),
        mode: mode.to_string(),
        parts,
    })
}

/// Ligne ventilée en entier sur une section.
pub fn composer_affectation(
    section: &str,
    montant_centimes: i64,
) -> Result<Vec<PartAnalytiqueBody>, String> {
    let section_id: Uuid = section
        .parse()
        .map_err(|_| "Choisissez la section.".to_string())?;
    if montant_centimes <= 0 {
        return Err("Cette ligne n'a pas de montant à ventiler.".into());
    }
    Ok(vec![PartAnalytiqueBody {
        section_id,
        montant_centimes,
    }])
}

#[component]
pub fn Ventilation(
    exercice: RwSignal<String>,
    axes: LocalResource<Result<Vec<AxeDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let cles = LocalResource::new(|| async { session::client().cg_cles().await });
    let brouillons = LocalResource::new(move || {
        let ex = exercice.get();
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client()
                    .cg_ecritures(id, Some("brouillard"), None)
                    .await
                    .map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let ligne = RwSignal::new(String::new());
    let cle = RwSignal::new(String::new());
    let section = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-ventilation">
            <h2 id="cg-ventilation" class="vs-section-titre">"Ventilation analytique"</h2>
            <p class="texte-attenue">"Les charges et produits d'une écriture en brouillard se répartissent entre des sections : par une clé (ex. surface, effectifs) ou en entier sur une section."</p>
            <h3 class="vs-section-titre">"Clés de répartition"</h3>
            {move || match cles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des clés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune clé" message="Définissez une clé pour répartir un coût commun (entretien, énergie) entre les sections."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.iter().map(|c| view! { <li class="voy-ligne">{phrase_cle(c)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! { <DefinirCle axes=axes ecriture=ecriture cles=cles/> })}
            {move || moteur.get().a("comptabilite.saisir").then(|| view! {
                <h3 class="vs-section-titre">"Ventiler une ligne en brouillard"</h3>
                {move || match brouillons.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des brouillons…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| brouillons.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                    Some(Ok(Some(l))) => {
                        let lignes = lignes_ventilables(&l);
                        let options: Vec<(String, String)> = lignes.iter().map(|(id, t, _)| (id.to_string(), t.clone())).collect();
                        let montants: Vec<(String, i64)> = lignes.iter().map(|(id, _, m)| (id.to_string(), *m)).collect();
                        if options.is_empty() {
                            return view! { <p class="texte-attenue">"Aucune écriture en brouillard avec une charge ou un produit à ventiler."</p> }.into_any();
                        }
                        let cle_options: Vec<(String, String)> = cles.get().and_then(Result::ok).unwrap_or_default().iter().map(|c| (c.code.clone(), c.libelle.clone())).collect();
                        let section_options: Vec<(String, String)> = axes.get().and_then(Result::ok).unwrap_or_default().iter()
                            .flat_map(|a| a.sections.iter().filter(|s| s.actif).map(move |s| (s.id.to_string(), format!("{} · {}", a.libelle, s.libelle)))).collect();
                        view! {
                            <Selection id="cg-vent-ligne" libelle="Ligne à ventiler" valeur=ligne options=options/>
                            <Selection id="cg-vent-cle" libelle="Appliquer la clé" valeur=cle options=cle_options/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let (Ok(l), c) = (Uuid::parse_str(&ligne.get_untracked()), cle.get_untracked()) else {
                                    return erreur.set(Some("Choisissez la ligne.".into()));
                                };
                                if c.is_empty() {
                                    return erreur.set(Some("Choisissez la clé.".into()));
                                }
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_appliquer_cle(l, &c).await?;
                                    Ok("Clé appliquée : la ligne est ventilée.".to_string())
                                });
                            })>"Appliquer la clé"</Bouton>
                            <Selection id="cg-vent-section" libelle="Ou tout sur la section" valeur=section options=section_options/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new({
                                let montants = montants.clone();
                                move |_| {
                                    let l = ligne.get_untracked();
                                    let (Ok(id), Some((_, m))) = (Uuid::parse_str(&l), montants.iter().find(|(i, _)| *i == l)) else {
                                        return erreur.set(Some("Choisissez la ligne.".into()));
                                    };
                                    match composer_affectation(&section.get_untracked(), *m) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(parts) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_repartir_ligne(id, parts).await?;
                                                Ok("Ligne ventilée sur la section.".to_string())
                                            });
                                        }
                                    }
                                }
                            })>"Ventiler sur la section"</Bouton>
                            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        }.into_any()
                    }
                }}
            })}
        </section>
    }
}

/// Lignes de charge (classe 6) ou de produit (classe 7) des écritures en brouillard : (identifiant, texte, montant).
pub fn lignes_ventilables(ecritures: &[EcritureDto]) -> Vec<(Uuid, String, i64)> {
    ecritures
        .iter()
        .flat_map(|e| {
            e.lignes
                .iter()
                .filter(|l| l.compte_numero.starts_with('6') || l.compte_numero.starts_with('7'))
                .map(move |l| {
                    let m = montant_ligne(l.debit_centimes, l.credit_centimes);
                    (
                        l.id,
                        format!(
                            "{} · {} · {} · {}",
                            e.date_ecriture.format("%d/%m/%Y"),
                            e.libelle,
                            l.compte_numero,
                            crate::modules::finances::modele::euros(m)
                        ),
                        m,
                    )
                })
        })
        .collect()
}

#[component]
fn DefinirCle(
    axes: LocalResource<Result<Vec<AxeDto>, ApiError>>,
    ecriture: Ecriture,
    cles: LocalResource<Result<Vec<CleRepartitionDto>, ApiError>>,
) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let mode = RwSignal::new("manuelle".to_string());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Définir ou remplacer une clé"</summary>
            {move || match axes.get() {
                Some(Ok(l)) => {
                    let sections: Vec<(Uuid, String, RwSignal<String>)> = l.iter()
                        .flat_map(|a| a.sections.iter().filter(|s| s.actif).map(move |s| (s.id, format!("{} · {}", a.libelle, s.libelle), RwSignal::new(String::new()))))
                        .collect();
                    let options: Vec<(String, String)> = MODES_CLE.iter().map(|(c, l)| ((*c).to_string(), (*l).to_string())).collect();
                    let sections_envoi = sections.clone();
                    view! {
                        <ChampTexte id="cg-cle-code" libelle="Code (minuscules, chiffres, tiret bas)" valeur=code/>
                        <ChampTexte id="cg-cle-libelle" libelle="Libellé" valeur=libelle/>
                        <Selection id="cg-cle-mode" libelle="Mode" valeur=mode options=options/>
                        {sections.into_iter().enumerate().map(|(i, (_, nom, poids))| view! {
                            <ChampTexte id=format!("cg-cle-poids-{i}") libelle=format!("Poids : {nom}") valeur=poids inputmode="numeric"/>
                        }).collect_view()}
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let poids: Vec<(Uuid, String)> = sections_envoi.iter().map(|(id, _, p)| (*id, p.get_untracked())).collect();
                            match composer_cle(&code.get_untracked(), &libelle.get_untracked(), &mode.get_untracked(), &poids) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(b) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        session::client().cg_definir_cle(&b).await?;
                                        cles.refetch();
                                        Ok("Clé enregistrée.".to_string())
                                    });
                                }
                            }
                        })>"Enregistrer la clé"</Bouton>
                    }.into_any()
                }
                _ => view! { <p class="texte-attenue">"Posez d'abord les axes analytiques."</p> }.into_any(),
            }}
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn cle_saisie() {
        let b = composer_cle(
            "entretien",
            " Entretien ",
            "manuelle",
            &[
                (id(1), "60".into()),
                (id(2), "".into()),
                (id(3), "40".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            (b.parts.len(), b.parts[1].poids, b.libelle.as_str()),
            (2, 40, "Entretien")
        );
        assert!(composer_cle("E", "x", "manuelle", &[(id(1), "1".into())]).is_err());
        assert!(composer_cle("entretien", " ", "manuelle", &[(id(1), "1".into())]).is_err());
        assert!(composer_cle("entretien", "x", "autre", &[(id(1), "1".into())]).is_err());
        assert!(composer_cle("entretien", "x", "manuelle", &[(id(1), "".into())]).is_err());
        assert!(composer_cle("entretien", "x", "manuelle", &[(id(1), "-5".into())]).is_err());
        assert!(composer_cle("entretien", "x", "manuelle", &[(id(1), "1,5".into())]).is_err());
    }

    #[test]
    fn affectation_et_montant() {
        let s = id(7).to_string();
        let p = composer_affectation(&s, 12_000).unwrap();
        assert_eq!((p.len(), p[0].montant_centimes), (1, 12_000));
        assert!(composer_affectation("", 100).is_err());
        assert!(composer_affectation(&s, 0).is_err());
        assert_eq!(montant_ligne(0, 500), 500);
        assert_eq!(montant_ligne(300, 0), 300);
    }
}
