//! ADM-85 : relais de communication d'une famille (interprète familial, médiateur). Une information, aucun droit.

use leptos::prelude::*;
use uuid::Uuid;

use ent_web_ui::{Bouton, Case, ChampTexte, Variante};

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub(super) fn Relais(eleve_id: Uuid) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().relais_eleve(eleve_id).await }
    });
    let nom = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    let langue = RwSignal::new(String::new());
    let mineur = RwSignal::new(false);
    let declarer = Callback::new(move |_| {
        let corps = serde_json::json!({ "nom": nom.get_untracked(), "telephone": telephone.get_untracked(),
            "langue": langue.get_untracked(), "mineur": mineur.get_untracked() });
        ecriture.lancer(async move {
            session::client().relais_declarer(eleve_id, corps).await?;
            nom.set(String::new());
            telephone.set(String::new());
            langue.set(String::new());
            version.update(|v| *v += 1);
            Ok("Relais enregistré.".to_string())
        });
    });
    view! {
        <details class="per-carte">
            <summary>"Relais de communication (interprète, médiateur)"</summary>
            {move || liste.get().and_then(Result::ok).map(|l| l.into_iter().map(|r| {
                let texte = |c: &str| r[c].as_str().unwrap_or_default().to_string();
                let id = texte("id");
                let ligne = [texte("nom"), texte("telephone"), texte("langue")].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
                let enfant = r["mineur"].as_bool().unwrap_or(false);
                let retirer = Callback::new(move |_| {
                    let id = id.clone();
                    ecriture.lancer(async move {
                        session::client().relais_retirer(eleve_id, &id).await?;
                        version.update(|v| *v += 1);
                        Ok("Relais retiré.".to_string())
                    });
                });
                view! {
                    <p>{ligne} " " <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=retirer>"Retirer"</Bouton></p>
                    {enfant.then(|| view! { <p class="texte-attenue">"Ce relais est mineur : ne lui confiez pas la traduction d'une information importante."</p> })}
                }
            }).collect_view())}
            <ChampTexte id="relais-nom" libelle="Nom" valeur=nom autocomplete="off"/>
            <ChampTexte id="relais-tel" libelle="Téléphone" valeur=telephone genre="tel"/>
            <ChampTexte id="relais-langue" libelle="Langue" valeur=langue/>
            <Case id="relais-mineur" libelle="Ce relais est mineur (frère, sœur, l'élève)" coche=mineur/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=declarer>"Ajouter le relais"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}
