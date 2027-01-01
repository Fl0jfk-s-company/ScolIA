//! I11 : importer la liste des élèves affectés (tableur CSV) dans une campagne « affectés ». On lit d'abord, on dit ce
//! qui sera créé ligne par ligne, puis la personne confirme. Aucun élève n'est créé : des dossiers à compléter.

use ent_web_api::{ImportAffectesBody, ImportAffectesDto, COLONNES_AFFECTES};
use ent_web_ui::{Alerte, Bouton, Case, Niveau, Variante};
use leptos::html::Input;
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::echanges_ecrans::texte_csv;
use crate::modules::import_siecle::octets_choisis;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn libelle_sort(s: &str) -> &'static str {
    match s {
        "a_creer" => "sera créé",
        "cree" => "créé",
        "deja_present" => "déjà présent",
        _ => "rejeté",
    }
}

#[component]
pub fn ImportAffectes(campagne_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let champ = NodeRef::<Input>::new();
    let contenu = RwSignal::new(String::new());
    let bilan = RwSignal::new(None::<ImportAffectesDto>);
    let ecriture = Ecriture::nouveau(recharger);
    let prevenir = RwSignal::new(false);
    let envoyer = move |appliquer: bool| {
        let c = champ.get();
        ecriture.lancer(async move {
            if !appliquer {
                let input = c.ok_or_else(|| {
                    ent_web_api::ApiError::Invalide("Choisissez un fichier CSV.".into())
                })?;
                let (_, octets) = octets_choisis(&input)
                    .await
                    .map_err(ent_web_api::ApiError::Invalide)?
                    .ok_or_else(|| {
                        ent_web_api::ApiError::Invalide("Choisissez un fichier CSV.".into())
                    })?;
                contenu.set(texte_csv(octets).map_err(ent_web_api::ApiError::Invalide)?);
            }
            let r = session::client()
                .inscription_importer_affectes(
                    campagne_id,
                    &ImportAffectesBody {
                        contenu: contenu.get_untracked(),
                        appliquer,
                        prevenir: prevenir.get_untracked(),
                    },
                )
                .await?;
            let message = if appliquer {
                format!(
                    "{} dossier(s) créé(s), {} famille(s) prévenue(s).",
                    r.crees, r.prevenus
                )
            } else {
                "Fichier lu : vérifiez l'aperçu.".to_string()
            };
            bilan.set(Some(r));
            Ok(message)
        });
    };
    view! {
        <details class="carte">
            <summary>"Importer la liste des élèves affectés"</summary>
            <div class="pile">
                <p>"Fichier CSV séparé par des points-virgules, avec une ligne d'en-tête. Colonnes : "<code>{COLONNES_AFFECTES}</code>". Les trois premières sont obligatoires."</p>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="ins-affectes-fichier">"Fichier des élèves affectés"</label>
                    <input id="ins-affectes-fichier" class="ui-champ__controle" type="file" accept=".csv,text/csv" node_ref=champ/>
                </div>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(false))>"Lire le fichier"</Bouton>
                <RetourEcriture ecriture=ecriture/>
                {move || bilan.get().map(|b| {
                    let a_creer = b.lignes.iter().filter(|l| l.sort == "a_creer").count();
                    let rejets = b.lignes.iter().filter(|l| l.sort == "rejet").count();
                    view! {
                        <Alerte niveau={if rejets == 0 { Niveau::Info } else { Niveau::Avertissement }}
                            titre={format!("{} ligne(s) : {a_creer} à créer, {} créée(s), {rejets} rejetée(s).", b.lignes.len(), b.crees)}/>
                        <ul class="liste">
                            {b.lignes.iter().map(|l| view! {
                                <li>{format!("Ligne {} : {} {} : {}{}", l.ligne, l.prenom, l.nom, libelle_sort(&l.sort), l.motif.as_ref().map(|m| format!(" ({m})")).unwrap_or_default())}</li>
                            }).collect_view()}
                        </ul>
                        {(a_creer > 0).then(|| view! {
                            <Case id="ins-affectes-prevenir" libelle="Écrire aux familles qui ont une adresse pour qu'elles complètent le dossier" coche=prevenir/>
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(true))>{format!("Créer les {a_creer} dossier(s)")}</Bouton>
                        })}
                    }
                })}
            </div>
        </details>
    }
}
