//! Ajouter ou retirer toute une classe d'un coup. Le serveur refuse les élèves qui ne peuvent pas partir.

use ent_types::voyages::{CandidatsClasseDto, ParticipantDto};
use ent_web_ui::{Bouton, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_equipe::{actifs_par_classe, non_inscrits};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn InscrireClasse(id: Uuid, groupe: CandidatsClasseDto, ecriture: Ecriture) -> impl IntoView {
    let eleves = non_inscrits(&groupe);
    let n = eleves.len();
    (n > 0).then(|| {
        let eleves = StoredValue::new(eleves);
        view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                libelle_accessible=format!("Inscrire toute la classe {}", groupe.libelle)
                on_click=Callback::new(move |_| {
                    let e = eleves.get_value();
                    ecriture.lancer(async move {
                        let r = session::client().voyage_ajouter_participants(id, &e).await?;
                        Ok(match r.refuses.len() {
                            0 => format!("{} élève(s) inscrit(s).", r.ajoutes.len()),
                            m => format!("{} élève(s) inscrit(s), {m} refusé(s).", r.ajoutes.len()),
                        })
                    });
                })>{format!("Inscrire toute la classe ({n})")}</Bouton>
        }
    })
}

/// Retrait d'une classe entière, avec confirmation ; le motif est celui choisi au-dessus de la liste.
#[component]
pub fn RetirerClasses(
    id: Uuid,
    participants: Vec<ParticipantDto>,
    motif: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let classes = actifs_par_classe(&participants);
    let a_confirmer = RwSignal::new(None::<(String, Vec<Uuid>)>);
    view! {
        <div class="voy-actions">
            {classes.into_iter().map(|(c, p)| {
                let n = p.len();
                let choix = (c.clone(), p);
                view! {
                    <Bouton variante=Variante::Discret
                        on_click=Callback::new(move |_| a_confirmer.set(Some(choix.clone())))>
                        {format!("Retirer la classe {c} ({n})")}
                    </Bouton>
                }
            }).collect_view()}
        </div>
        {move || a_confirmer.get().map(|(c, p)| {
            let n = p.len();
            let p = StoredValue::new(p);
            view! {
                <div class="voy-motif">
                    <p>{format!("Retirer les {n} élève(s) de {c} de la sortie ?")}</p>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (p, m) = (p.get_value(), motif.get_untracked());
                        a_confirmer.set(None);
                        ecriture.lancer(async move {
                            let mut faits = 0;
                            for pid in &p {
                                session::client().voyage_sortir_participant(id, *pid, true, &m, None).await?;
                                faits += 1;
                            }
                            Ok(format!("{faits} élève(s) retiré(s) de la liste."))
                        });
                    })>"Confirmer le retrait"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| a_confirmer.set(None))>"Annuler"</Bouton>
                </div>
            }
        })}
    }
}
