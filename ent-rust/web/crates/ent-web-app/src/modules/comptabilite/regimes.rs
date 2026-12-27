//! Régimes des fonctions pendant l'année de doublon (CG8b, CGA-301) : qui fait foi, ScolIA (réel), l'outil actuel (parallèle) ou aucun
//! des deux (hors ScolIA). Un changement est une décision de la direction, motivée et conservée dans l'historique, jamais automatique.
//! Lecture : `comptabilite.lire` ; décision : `comptabilite.parametrer`.

use ent_types::comptabilite::DecideRegimeBody;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette};
use leptos::prelude::*;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const FONCTIONS: [(&str, &str); 5] = [
    ("budget_achats", "Budget, enveloppes, demandes et commandes"),
    ("factures_paiements", "Factures fournisseurs et paiements"),
    (
        "facturation_familles",
        "Facturation et encaissements des familles",
    ),
    ("realise_produits", "Réalisé des produits du budget"),
    ("rapprochement_caisse", "Rapprochement bancaire et caisse"),
];

pub const REGIMES: [(&str, &str); 3] = [
    ("reel", "Réel : ScolIA fait foi"),
    (
        "parallele",
        "Parallèle : l'outil actuel fait foi, ScolIA suit",
    ),
    ("hors_scolia", "Hors ScolIA"),
];

pub fn libelle_fonction(code: &str) -> String {
    FONCTIONS.iter().find(|(c, _)| *c == code).map_or_else(
        || "Fonction inconnue".to_string(),
        |(_, l)| (*l).to_string(),
    )
}

pub fn libelle_regime(code: &str) -> String {
    REGIMES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| "Régime inconnu".to_string(), |(_, l)| (*l).to_string())
}

/// Prépare la décision : motif obligatoire (3 à 300 caractères).
pub fn composer_regime(
    fonction: &str,
    regime: &str,
    motif: &str,
) -> Result<DecideRegimeBody, String> {
    let motif = motif.trim();
    if motif.chars().count() < 3 {
        return Err("Indiquez le motif de la décision (3 caractères au moins).".to_string());
    }
    if motif.chars().count() > 300 {
        return Err("Le motif ne dépasse pas 300 caractères.".to_string());
    }
    Ok(DecideRegimeBody {
        fonction: fonction.to_string(),
        regime: regime.to_string(),
        motif: motif.to_string(),
    })
}

#[component]
pub fn Regimes(ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let regimes = LocalResource::new(|| async { session::client().cg_regimes().await });
    let fonction = RwSignal::new(FONCTIONS[0].0.to_string());
    let regime = RwSignal::new("reel".to_string());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-regimes">
            <h2 id="cg-regimes" class="vs-section-titre">"Régimes pendant le doublon"</h2>
            <p class="texte-attenue">"Pour chaque fonction, qui fait foi pendant que l'ancien outil tourne encore. Un changement est une décision de la direction, motivée et conservée."</p>
            {move || match regimes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des régimes…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regimes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune fonction" message="Les régimes ne sont pas disponibles."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| view! {
                            <li class="voy-ligne">
                                <strong>{libelle_fonction(&r.fonction)}</strong>
                                {format!(" · {}", libelle_regime(&r.regime))}
                                {if r.par_defaut { " · valeur par défaut".to_string() } else { format!(" · {}", r.motif.clone().unwrap_or_default()) }}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| {
                let options_fonction: Vec<(String, String)> = FONCTIONS.iter().map(|(c, l)| ((*c).to_string(), (*l).to_string())).collect();
                let options_regime: Vec<(String, String)> = REGIMES.iter().map(|(c, l)| ((*c).to_string(), (*l).to_string())).collect();
                view! {
                    <details>
                        <summary>"Changer le régime d'une fonction"</summary>
                        <Selection id="cg-regime-fonction" libelle="Fonction" valeur=fonction options=options_fonction/>
                        <Selection id="cg-regime-valeur" libelle="Nouveau régime" valeur=regime options=options_regime/>
                        <ChampTexte id="cg-regime-motif" libelle="Motif de la décision" valeur=motif requis=true/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            match composer_regime(&fonction.get_untracked(), &regime.get_untracked(), &motif.get_untracked()) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(b) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        session::client().cg_decider_regime(&b).await?;
                                        regimes.refetch();
                                        Ok("Régime enregistré.".to_string())
                                    });
                                }
                            }
                        })>"Enregistrer la décision"</Bouton>
                    </details>
                }
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_decision() {
        assert_eq!(
            libelle_fonction("rapprochement_caisse"),
            "Rapprochement bancaire et caisse"
        );
        assert_eq!(libelle_fonction("x"), "Fonction inconnue");
        assert!(libelle_regime("parallele").starts_with("Parallèle"));
        assert!(composer_regime("budget_achats", "reel", "  ").is_err());
        assert!(composer_regime("budget_achats", "reel", &"x".repeat(301)).is_err());
        let b = composer_regime("budget_achats", "reel", " Décision du conseil ").unwrap();
        assert_eq!(
            (b.fonction.as_str(), b.motif.as_str()),
            ("budget_achats", "Décision du conseil")
        );
    }

    #[test]
    fn tous_les_codes_ont_un_libelle() {
        assert!(FONCTIONS
            .iter()
            .all(|(c, _)| libelle_fonction(c) != "Fonction inconnue"));
        assert!(REGIMES
            .iter()
            .all(|(c, _)| libelle_regime(c) != "Régime inconnu"));
    }
}
