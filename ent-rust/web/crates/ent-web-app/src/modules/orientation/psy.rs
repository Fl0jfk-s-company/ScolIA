//! La psychologue choisit de partager au fil de parcours un fait d'entretien, sans aucun contenu (ORI-161, R-OR21).
//! Son dossier reste dans le suivi psychologique ; par défaut rien n'est partagé.

use ent_web_ui::{Bouton, Case, ChampTexte, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn FaitsPsy() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_faits_psy().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let jour = RwSignal::new(String::new());
    let famille = RwSignal::new(false);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-psy">
            <h2 id="ori-psy" class="vs-section-titre">"Signaler qu'un entretien a eu lieu"</h2>
            <p>"Seule la date apparaît dans le parcours de l'élève : aucun contenu. La famille ne la voit que si vous le cochez."</p>
            <ChoixEleve id="ori-psy".to_string() choisi=eleve/>
            <ChampTexte id="ori-psy-jour" libelle="Jour de l'entretien" valeur=jour genre="date"/>
            <Case id="ori-psy-famille" libelle="Visible aussi par la famille" coche=famille/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (Some((e, _)), j) = (eleve.get_untracked(), jour.get_untracked()) else {
                        ecriture.erreur.set(Some("Choisissez un élève et un jour.".to_string()));
                        return;
                    };
                    if j.is_empty() {
                        ecriture.erreur.set(Some("Choisissez un élève et un jour.".to_string()));
                        return;
                    }
                    let f = famille.get_untracked();
                    ecriture.lancer(async move {
                        session::client().ori_fait_psy_partager(e, &j, f).await?;
                        Ok("Entretien ajouté au parcours.".to_string())
                    });
                })>"Partager"</Bouton>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien de partagé" message="Vous n'avez signalé aucun entretien."/> }.into_any(),
                Some(Ok(l)) => view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|f| {
                    let id = f.id;
                    view! {
                        <li>
                            <strong>{f.nom} " " {f.prenom}</strong> " — " {f.tenu_le}
                            {f.avec_famille.then_some(" (visible par la famille)")} " "
                            <Bouton variante=Variante::Discret desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().ori_fait_psy_retirer(id).await?;
                                Ok("Retiré du parcours.".to_string())
                            }))>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}
