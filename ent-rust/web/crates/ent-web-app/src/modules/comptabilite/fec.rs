//! FEC conservés (socle 48, lot CG8b) : export numéroté et figé avec son empreinte, relecture à l'identique, annulation motivée.
//! Le serveur décide (droit `comptabilite.exporter`) ; l'écran ne fait que proposer les actions.

use chrono::{DateTime, Utc};
use ent_types::comptabilite::FecExportDto;
use ent_web_ui::{Bouton, ChampTexte, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::lien_telechargement;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn phrase_export(e: &FecExportDto) -> String {
    let heure = |d: DateTime<Utc>| d.format("%d/%m/%Y").to_string();
    format!(
        "Export n° {} · {} · {} · {} écriture(s), {} ligne(s) · {} anomalie(s) de format · empreinte {}…{}{}",
        e.numero,
        e.nom_fichier,
        if e.provisoire { "provisoire" } else { "définitif" },
        e.nb_ecritures,
        e.nb_lignes,
        e.nb_anomalies,
        e.empreinte.chars().take(12).collect::<String>(),
        format_args!(" · produit le {}", heure(e.produit_le)),
        e.annule_le
            .map(|d| format!(" · ANNULÉ le {} ({})", heure(d), e.annule_motif.clone().unwrap_or_default()))
            .unwrap_or_default()
    )
}

#[component]
pub fn FecConserves(
    exercice: RwSignal<String>,
    rev: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let exports = LocalResource::new(move || {
        let _ = rev.get();
        let ex = exercice.get();
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_fec_exports(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    view! {
        {move || moteur.get().a("comptabilite.exporter").then(|| view! {
            <section aria-labelledby="cg-fec-conserve">
                <h2 id="cg-fec-conserve" class="vs-section-titre">"FEC conservés"</h2>
                <p class="texte-attenue">"Chaque export est numéroté et figé avec son empreinte : le relire redonne le même fichier. Un export se corrige en l'annulant avec un motif, puis en en produisant un autre."</p>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(id) = Uuid::parse_str(&exercice.get_untracked()) else { return };
                    ecriture.lancer(async move {
                        let e = session::client().cg_fec_enregistrer(id).await?;
                        Ok(format!("Export n° {} conservé.", e.numero))
                    })
                })>"Produire et conserver un FEC"</Bouton>
                {move || match exports.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des exports…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| exports.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun export conservé pour cet exercice."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste">
                            {l.into_iter().map(|e| view! { <ExportFec e=e ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
        })}
    }
}

#[component]
fn ExportFec(e: FecExportDto, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let annule = e.annule_le.is_some();
    let texte = phrase_export(&e);
    let lien = RwSignal::new(None::<(String, String)>);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {(!annule).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let t = session::client().cg_fec_telecharger(id).await?;
                        lien.set(Some((lien_telechargement(&t.contenu, "text/plain"), t.export.nom_fichier.clone())));
                        Ok(format!("Export n° {} relu à l'identique.", t.export.numero))
                    })
                })>"Relire le fichier"</Bouton>
            })}
            {move || lien.get().map(|(href, nom)| view! { <a href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a> })}
            {(!annule).then(|| view! {
                <details>
                    <summary>"Annuler cet export"</summary>
                    <ChampTexte id=format!("cg-fec-motif-{id}") libelle="Motif (obligatoire)" valeur=motif/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let m = motif.get_untracked().trim().to_string();
                        if m.chars().count() < 3 {
                            erreur.set(Some("Le motif est obligatoire (3 caractères au moins).".into()));
                            return;
                        }
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_fec_annuler(id, &m).await?;
                            Ok("Export annulé.".to_string())
                        })
                    })>"Annuler l'export"</Bouton>
                </details>
            })}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_annule_est_dit() {
        let e = FecExportDto {
            id: Uuid::from_u128(1),
            exercice_id: Uuid::from_u128(2),
            numero: 2,
            nom_fichier: "123FEC20261231.txt".into(),
            provisoire: false,
            nb_ecritures: 3,
            nb_lignes: 6,
            nb_anomalies: 0,
            empreinte: "abcdef0123456789".into(),
            produit_le: DateTime::from_timestamp(0, 0).unwrap(),
            annule_le: DateTime::from_timestamp(86_400, 0),
            annule_motif: Some("doublon".into()),
        };
        let p = phrase_export(&e);
        assert!(p.contains("ANNULÉ") && p.contains("doublon") && p.contains("n° 2"));
    }
}
