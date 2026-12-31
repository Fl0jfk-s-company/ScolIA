//! STR-104 : corriger n'est pas changer. L'élève placé à tort dans un groupe est retiré (et, au besoin, placé dans le
//! bon) à la date d'origine ; aucun « changement » n'est annoncé. Aperçu avant d'écrire.

use ent_types::structure_groupes::GroupeDto;
use ent_web_api::CorrectionGroupeSaisie;
use ent_web_ui::{Bouton, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub(super) fn Corriger(
    eleve: Uuid,
    nom: String,
    groupe: RwSignal<Option<GroupeDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let juste = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<String>);
    let autres = LocalResource::new(move || {
        let (o, g) = (ouvert.get(), groupe.get());
        async move {
            match (o, g) {
                (true, Some(g)) => session::client()
                    .groupes_structure(Some(g.annee_id), "", false)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|x| x.id != g.id)
                    .collect(),
                _ => Vec::new(),
            }
        }
    });
    // Changer de choix périme l'aperçu.
    Effect::new(move |_| {
        juste.track();
        apercu.set(None);
    });
    let lancer = move |ecrire: bool| {
        let Some(g) = groupe.get_untracked() else {
            return;
        };
        let s = CorrectionGroupeSaisie {
            eleve_id: eleve,
            groupe_errone: g.id,
            groupe_juste: Uuid::parse_str(&juste.get_untracked()).ok(),
            apercu: !ecrire,
        };
        ecriture.lancer(async move {
            let r = session::client().corriger_groupe(&s).await?;
            let periode = match r.au {
                Some(au) => format!(
                    "du {} au {}",
                    r.du.format("%d/%m/%Y"),
                    au.format("%d/%m/%Y")
                ),
                None => format!("depuis le {}", r.du.format("%d/%m/%Y")),
            };
            if r.applique {
                return Ok(format!(
                    "Erreur corrigée {periode}. Vérifiez les appels et les notes de la période."
                ));
            }
            apercu.set(Some(format!(
                "La correction porte sur la période {periode}."
            )));
            Ok("Aperçu prêt.".to_string())
        });
    };
    let libelle = format!("Corriger une erreur de groupe pour {nom}");
    view! {
        <Bouton variante=Variante::Discret libelle_accessible=libelle
            on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Erreur de groupe"</Bouton>
        {move || ouvert.get().then(|| view! {
            <div class="ra-actions">
                {move || {
                    let mut options = vec![(String::new(), "Aucun groupe".to_string())];
                    options.extend(autres.get().unwrap_or_default().into_iter().map(|g| (g.id.to_string(), format!("{} — {}", g.code, g.libelle))));
                    view! { <Selection id=format!("corr-{eleve}") libelle="Le bon groupe" valeur=juste options=options/> }
                }}
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| lancer(false))>"Voir la période"</Bouton>
                {move || apercu.get().map(|t| view! {
                    <p role="status">{t}</p>
                    <Bouton desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| lancer(true))>"Confirmer la correction"</Bouton>
                })}
            </div>
        })}
    }
}
