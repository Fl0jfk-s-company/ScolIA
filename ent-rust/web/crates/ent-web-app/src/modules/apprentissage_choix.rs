//! Choix d'un élève par son nom dans les écrans d'apprentissage : aucun identifiant à coller. La recherche applique
//! côté serveur les règles de visibilité (élèves protégés compris).

use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::session;

/// Recherche puis choix d'un élève ; `choisi` reçoit (identifiant, libellé).
#[component]
pub fn ChoixEleveApprentissage(
    #[prop(into)] id: String,
    choisi: RwSignal<Option<(Uuid, String)>>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<(Uuid, String)>::new());
    let message = RwSignal::new(None::<String>);
    let chercher = move |_| {
        let q = texte.get_untracked();
        if q.trim().is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            match session::client().messagerie_chercher_eleves(&q).await {
                Ok(l) => {
                    message.try_set(l.is_empty().then(|| "Aucun élève trouvé.".to_string()));
                    resultats.try_set(
                        l.into_iter()
                            .map(|e| {
                                let classe =
                                    e.classe.map(|c| format!(" · {c}")).unwrap_or_default();
                                (e.id, format!("{} {}{classe}", e.prenom, e.nom))
                            })
                            .collect(),
                    );
                }
                Err(_) => {
                    message.try_set(Some("La recherche n'a pas abouti.".to_string()));
                }
            }
        });
    };
    view! {
        <div>
            <ChampTexte id=format!("{id}-q") libelle="Élève (nom, prénom ou classe)" valeur=texte/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Chercher l'élève"</Bouton>
            </div>
            {move || message.get().map(|m| view! { <p class="texte-attenue" role="status">{m}</p> })}
            <ul class="dis-personnes">
                {move || resultats.get().into_iter().map(|(i, nom)| {
                    let n = nom.clone();
                    view! {
                        <li>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                choisi.set(Some((i, n.clone())));
                                resultats.set(Vec::new());
                            })>{nom}</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || choisi.get().map(|(_, n)| view! { <p><strong>"Élève choisi : "{n}</strong></p> })}
        </div>
    }
}
