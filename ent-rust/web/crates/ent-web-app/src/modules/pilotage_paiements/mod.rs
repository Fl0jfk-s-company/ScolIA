//! Pilotage des paiements (socle 25, lot P11) : `/web/pilotage-paiements`, direction, OGEC et comptabilité.
//! Encaissements attendus par mois, rejets des trois derniers mois par motif, impayés par ancienneté. Tout est agrégé :
//! aucun nom de famille ni d'élève. Sous le seuil de diffusion, le montant d'une tranche n'est pas affiché.

use ent_types::paiements_pilotage::PilotagePaiementsDto;
use ent_web_api::ApiError;
use ent_web_ui::{EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_PILOTAGE_PAIEMENTS: &str = "/web/pilotage-paiements";

/// `123456` → `1 234,56 €`.
pub fn euros(centimes: i64) -> String {
    let abs = centimes.unsigned_abs();
    let entiers = (abs / 100).to_string();
    let mut groupes = String::new();
    for (i, c) in entiers.chars().enumerate() {
        if i > 0 && (entiers.len() - i).is_multiple_of(3) {
            groupes.push('\u{202F}');
        }
        groupes.push(c);
    }
    let signe = if centimes < 0 { "-" } else { "" };
    format!("{signe}{groupes},{:02}\u{a0}€", abs % 100)
}

pub fn libelle_mois(mois: &str) -> String {
    match mois {
        "en_retard" => "En retard".into(),
        "sans_echeance" => "Sans échéance".into(),
        m => match m.split_once('-') {
            Some((a, n)) => {
                let nom = match n {
                    "01" => "janvier",
                    "02" => "février",
                    "03" => "mars",
                    "04" => "avril",
                    "05" => "mai",
                    "06" => "juin",
                    "07" => "juillet",
                    "08" => "août",
                    "09" => "septembre",
                    "10" => "octobre",
                    "11" => "novembre",
                    "12" => "décembre",
                    _ => n,
                };
                format!("{nom} {a}")
            }
            None => m.to_string(),
        },
    }
}

pub fn libelle_tranche(t: &str) -> &'static str {
    match t {
        "0-30" => "Moins de 30 jours",
        "31-60" => "31 à 60 jours",
        "61-90" => "61 à 90 jours",
        _ => "Plus de 90 jours",
    }
}

#[component]
pub fn PagePilotagePaiements() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().pilotage_paiements().await });
    view! {
        <Title text="Pilotage des paiements"/>
        <EnTetePage titre="Pilotage des paiements"
            sous_titre="Encaissements attendus, rejets et impayés : des totaux, jamais des noms".to_string()/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du pilotage…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <ent_web_ui::AccesRefuse message="Cet espace est réservé à la direction, à l'OGEC et à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Pilotage donnees=d/> }.into_any(),
        }}
    }
}

#[component]
fn Pilotage(donnees: PilotagePaiementsDto) -> impl IntoView {
    let seuil = donnees.seuil_diffusion;
    view! {
        <section class="pile carte" aria-labelledby="pp-prev">
            <h2 id="pp-prev" class="vs-section-titre">"Encaissements attendus"</h2>
            <table class="ui-tableau">
                <caption class="ui-sr">"Encaissements attendus par période"</caption>
                <thead><tr><th scope="col">"Période"</th><th scope="col">"Attendu"</th><th scope="col">"Pièces"</th><th scope="col">"Déjà en prélèvement"</th></tr></thead>
                <tbody>
                    {donnees.previsionnel.into_iter().map(|p| view! {
                        <tr>
                            <td>{libelle_mois(&p.mois)}</td>
                            <td>{euros(p.attendu_centimes)}</td>
                            <td>{p.nombre_pieces}</td>
                            <td>{euros(p.dont_prelevement_centimes)}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        </section>
        <section class="pile carte" aria-labelledby="pp-rej">
            <h2 id="pp-rej" class="vs-section-titre">"Rejets et retours (trois derniers mois)"</h2>
            {if donnees.rejets.is_empty() {
                view! { <EtatVide titre="Aucun rejet" message="Aucun rejet, retour ni remboursement de prélèvement sur la période."/> }.into_any()
            } else {
                donnees.rejets.into_iter().map(|r| view! {
                    <h3>{format!("{} : {} pour {}", libelle_mois(&r.mois), r.nombre, euros(r.montant_centimes))}</h3>
                    <ul>
                        {r.motifs.into_iter().map(|m| view! { <li>{format!("{} ({}) : {}", m.libelle, m.code, m.nombre)}</li> }).collect_view()}
                    </ul>
                }).collect_view().into_any()
            }}
        </section>
        <section class="pile carte" aria-labelledby="pp-imp">
            <h2 id="pp-imp" class="vs-section-titre">"Impayés par ancienneté"</h2>
            <p class="texte-attenue">{format!("Total : {}. Sous {seuil} pièces, le montant d'une tranche n'est pas affiché.", euros(donnees.total_impaye_centimes))}</p>
            <table class="ui-tableau">
                <caption class="ui-sr">"Impayés par ancienneté"</caption>
                <thead><tr><th scope="col">"Ancienneté"</th><th scope="col">"Pièces"</th><th scope="col">"Montant"</th></tr></thead>
                <tbody>
                    {donnees.impayes.into_iter().map(|t| view! {
                        <tr>
                            <td>{libelle_tranche(&t.tranche)}</td>
                            <td>{t.nombre_pieces}</td>
                            <td>{t.montant_centimes.map(euros).unwrap_or_else(|| "—".to_string())}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_francais() {
        assert_eq!(euros(123456), "1\u{202F}234,56\u{a0}€");
        assert_eq!(libelle_mois("2026-10"), "octobre 2026");
        assert_eq!(libelle_mois("en_retard"), "En retard");
        assert_eq!(libelle_tranche("plus_de_90"), "Plus de 90 jours");
    }
}
