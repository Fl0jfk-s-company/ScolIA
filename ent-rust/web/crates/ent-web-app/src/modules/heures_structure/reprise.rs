//! Reprise en cours d'année (STR-113) : on colle les lignes exportées de l'ancien logiciel, on voit ce qui
//! sera créé et ce qui est rejeté, puis on applique.

use chrono::NaiveDate;
use ent_types::structure_cours::{LigneRepriseDto, RapportRepriseDto};
use ent_web_ui::{Bouton, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

fn date(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(t, "%d/%m/%Y"))
        .ok()
}

/// Lit `INE;Nom;Prénom;Type;Code;Début;Fin` (séparateur `;`, ligne d'en-tête ignorée). Renvoie les lignes
/// lues et les numéros des lignes illisibles.
pub fn lire_lignes(texte: &str) -> (Vec<LigneRepriseDto>, Vec<usize>) {
    let (mut l, mut fautes) = (Vec::new(), Vec::new());
    for (i, brute) in texte.lines().enumerate() {
        let c: Vec<&str> = brute.split(';').map(str::trim).collect();
        if brute.trim().is_empty()
            || (i == 0 && c.first().is_some_and(|x| x.eq_ignore_ascii_case("INE")))
        {
            continue;
        }
        let fin = c.get(6).copied().unwrap_or("");
        match (
            c.len() >= 6,
            c.get(5).and_then(|d| date(d)),
            fin.is_empty() || date(fin).is_some(),
        ) {
            (true, Some(debut), true) => l.push(LigneRepriseDto {
                ine: (!c[0].is_empty()).then(|| c[0].to_string()),
                nom: c[1].to_string(),
                prenom: c[2].to_string(),
                genre: c[3].to_lowercase(),
                code: c[4].to_string(),
                debut,
                fin: date(fin),
            }),
            _ => fautes.push(i + 1),
        }
    }
    (l, fautes)
}

#[component]
pub(super) fn RepriseDatee(annee: RwSignal<String>) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let rapport = RwSignal::new(None::<RapportRepriseDto>);
    let message = RwSignal::new(None::<String>);
    let lancer = move |apercu: bool| {
        let Ok(id) = annee.get_untracked().parse::<Uuid>() else {
            message.set(Some("Choisissez l'année scolaire.".into()));
            return;
        };
        let (lignes, fautes) = lire_lignes(&texte.get_untracked());
        if !fautes.is_empty() {
            let n = fautes
                .iter()
                .take(10)
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            message.set(Some(format!(
                "Lignes illisibles (date ou colonnes) : {n}. Rien n'a été envoyé."
            )));
            return;
        }
        if lignes.is_empty() {
            message.set(Some("Collez au moins une ligne.".into()));
            return;
        }
        leptos::task::spawn_local(async move {
            match session::client().reprise_datee(id, &lignes, apercu).await {
                Ok(r) => {
                    message.set(
                        (!apercu).then(|| format!("{} enregistrement(s) créé(s).", r.a_creer)),
                    );
                    rapport.set(Some(r));
                }
                Err(e) => message.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="hr-reprise">
            <h2 id="hr-reprise" class="vs-section-titre">"Reprise en cours d'année"</h2>
            <p class="texte-attenue">
                "Une ligne par affectation, depuis la rentrée : INE;Nom;Prénom;Type;Code;Début;Fin. \
                 Type : classe, groupe ou enseignement. Fin vide si toujours en cours. Aucun historique n'est deviné."
            </p>
            <ZoneTexte id="reprise-lignes" libelle="Lignes à reprendre" valeur=texte/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(true))>"Vérifier"</Bouton>
            {move || message.get().map(|m| view! { <p role="status">{m}</p> })}
            {move || rapport.get().map(|r| view! {
                <p role="status">{format!(
                    "{} à créer, {} déjà présent(s), {} rejet(s).", r.a_creer, r.deja_presentes, r.rejets.len()
                )}</p>
                <ul>
                    {r.rejets.iter().take(200).map(|x| view! { <li>{format!("Ligne {} : {}", x.ligne, x.motif)}</li> }).collect_view()}
                </ul>
                {(r.apercu && r.a_creer > 0).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| lancer(false))>"Enregistrer ces lignes"</Bouton>
                })}
            })}
        </section>
    }
}
