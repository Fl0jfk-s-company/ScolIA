//! I9 : à la rentrée, les élèves affectés qui ne se sont pas présentés. Le geste (avec son motif) est le même que dans
//! le dossier ; le serveur le refuse pour un dossier pas encore envoyé à la famille.

use ent_web_api::types_inscriptions::TransitionBody;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn NonPresentes(campagne_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let dossiers = LocalResource::new(move || async move {
        session::client()
            .dossiers_inscription(Some(campagne_id))
            .await
    });
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        dossiers.refetch();
        recharger.run(());
    }));
    let marquer = move |id: Uuid| {
        ecriture.lancer(async move {
            let motif = motif.get_untracked().trim().to_string();
            if motif.chars().count() < 3 {
                return Err(ent_web_api::ApiError::Invalide("Indiquez le motif.".into()));
            }
            session::client()
                .transition_dossier(
                    id,
                    &TransitionBody {
                        action: "non_presente".into(),
                        motif,
                    },
                )
                .await?;
            Ok("Élève noté non présenté.".to_string())
        });
    };
    view! {
        <details class="carte">
            <summary>"Élèves non présentés à la rentrée"</summary>
            <div class="pile">
                <ChampTexte id="ins-np-motif" libelle="Motif (conservé dans le dossier)" valeur=motif placeholder="Absent le jour de la rentrée"/>
                <RetourEcriture ecriture=ecriture/>
                {move || match dossiers.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let restants: Vec<_> = l.into_iter().filter(|d| d.statut == "brouillon" || d.statut == "deposee").collect();
                        if restants.is_empty() {
                            return view! { <Alerte niveau=Niveau::Info titre="Aucun élève affecté en attente."/> }.into_any();
                        }
                        view! {
                            <ul class="liste">
                                {restants.into_iter().map(|d| {
                                    let id = d.id;
                                    view! {
                                        <li>
                                            {format!("{} {} {}", d.eleve_nom.to_uppercase(), d.eleve_prenom, d.niveau_demande.unwrap_or_default())}
                                            <Bouton taille=Taille::Compacte variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| marquer(id))>"Non présenté"</Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }}
            </div>
        </details>
    }
}
