//! « Télécharger mes échanges » : copie de ses propres messages (droit d'accès), au format texte structuré.

use ent_web_ui::{Alerte, Bouton, Niveau, Taille, Variante};
use leptos::prelude::*;

use super::fichiers::enregistrer_telechargement;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn ExportMesEchanges() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let exporter = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            let donnees = session::client().mon_export_messagerie().await?;
            let texte = serde_json::to_string_pretty(&donnees).unwrap_or_default();
            enregistrer_telechargement("mes-echanges.json", "application/json", texte.as_bytes())
                .map_err(ent_web_api::ApiError::Decodage)?;
            Ok("Votre copie est téléchargée.".to_string())
        });
    });
    view! {
        <p>
            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=occupe on_click=exporter>
                "Télécharger mes échanges"
            </Bouton>
        </p>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}
