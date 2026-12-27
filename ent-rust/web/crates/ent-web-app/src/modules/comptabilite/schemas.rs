//! Schémas comptables (CG1) : consultation des schémas livrés par ScolIA (fait générateur, journal, lignes, comptes). Lecture seule :
//! un schéma ne se modifie pas, une nouvelle version le remplace à une date. Droit `comptabilite.lire`.

use ent_types::comptabilite::SchemaComptableDto;
use ent_web_ui::{EtatVide, Squelette};
use leptos::prelude::*;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn libelle_journal(t: &str) -> &'static str {
    match t {
        "ventes" => "Ventes",
        "achats" => "Achats",
        "banque" => "Banque",
        "caisse" => "Caisse",
        "od" => "Opérations diverses",
        "paie" => "Paie",
        "a_nouveaux" => "À-nouveaux",
        "cabinet" => "Cabinet",
        _ => "Journal inconnu",
    }
}

/// « Débit 411 Clients » ; « Crédit (compte du fait) · TVA collectée · facultative ».
pub fn phrase_ligne(l: &ent_types::comptabilite::SchemaLigneDto) -> String {
    let sens = if l.sens == "D" { "Débit" } else { "Crédit" };
    let compte = match (l.source_compte.as_str(), &l.compte_numero) {
        ("fixe", Some(n)) => format!("{n} {}", l.compte_libelle.clone().unwrap_or_default())
            .trim()
            .to_string(),
        ("fait", _) => "compte fourni par le fait".to_string(),
        ("tiers", _) => "compte collectif du tiers".to_string(),
        _ => "compte inconnu".to_string(),
    };
    format!(
        "{sens} · {compte} · montant « {} »{}",
        l.role_montant.replace('_', " "),
        if l.optionnel { " · facultative" } else { "" }
    )
}

/// « Version 2 · du 01/09/2026, en vigueur » ou « … au 31/08/2026 ».
pub fn phrase_version(s: &SchemaComptableDto) -> String {
    match s.au {
        Some(au) => format!(
            "Version {} · du {} au {}",
            s.version,
            s.du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        ),
        None => format!(
            "Version {} · du {}, en vigueur",
            s.version,
            s.du.format("%d/%m/%Y")
        ),
    }
}

#[component]
pub fn Schemas() -> impl IntoView {
    let schemas = LocalResource::new(|| async { session::client().cg_schemas().await });
    view! {
        <section aria-labelledby="cg-schemas">
            <h2 id="cg-schemas" class="vs-section-titre">"Schémas comptables"</h2>
            <p class="texte-attenue">"Comment chaque fait de gestion (facture, encaissement, paie…) devient une écriture. Livrés et maintenus par ScolIA : un schéma ne se modifie pas, une nouvelle version le remplace à une date."</p>
            <details>
                <summary>"Consulter les schémas"</summary>
                {move || match schemas.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des schémas…"/> }.into_any(),
                    Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| schemas.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun schéma" message="Les schémas sont posés avec l'entité comptable."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|s| view! {
                                <li class="voy-ligne">
                                    <strong>{format!("{} ({})", s.libelle, s.type_fait)}</strong>
                                    {format!(" · journal {} · {}", libelle_journal(&s.journal_type), phrase_version(&s))}
                                    <ol>{s.lignes.iter().map(|l| view! { <li>{phrase_ligne(l)}</li> }).collect_view()}</ol>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </details>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::comptabilite::SchemaLigneDto;

    fn ligne(sens: &str, source: &str, numero: Option<&str>, optionnel: bool) -> SchemaLigneDto {
        SchemaLigneDto {
            ordre: 1,
            role_montant: "tva_collectee".into(),
            sens: sens.into(),
            source_compte: source.into(),
            compte_numero: numero.map(String::from),
            compte_libelle: numero.map(|_| "Clients".to_string()),
            optionnel,
        }
    }

    #[test]
    fn lignes_et_versions() {
        assert_eq!(
            phrase_ligne(&ligne("D", "fixe", Some("411"), false)),
            "Débit · 411 Clients · montant « tva collectee »"
        );
        assert!(phrase_ligne(&ligne("C", "fait", None, true)).ends_with("facultative"));
        assert!(phrase_ligne(&ligne("C", "tiers", None, false)).contains("collectif du tiers"));
        let mut s = SchemaComptableDto {
            id: uuid::Uuid::nil(),
            type_fait: "facture".into(),
            libelle: "Facture".into(),
            journal_type: "ventes".into(),
            version: 2,
            du: "2026-09-01".parse().unwrap(),
            au: None,
            lignes: vec![],
        };
        assert_eq!(phrase_version(&s), "Version 2 · du 01/09/2026, en vigueur");
        s.au = "2027-08-31".parse().ok();
        assert!(phrase_version(&s).ends_with("au 31/08/2027"));
        assert_eq!(libelle_journal("od"), "Opérations diverses");
    }
}
