//! Cours touchés par une épreuve (EXA-126, 127) : les cours entièrement concernés se neutralisent en un geste ; les autres
//! sont listés pour être traités à la main.

use ent_web_api::{CoursADeplacer, SeanceTouchee};
use ent_web_ui::{Bouton, Case, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session as session_web;

fn libelle_portee(p: &str) -> &'static str {
    match p {
        "entiere" => "Toute la classe compose",
        "partielle" => "Une partie des élèves compose",
        _ => "Professeur surveillant",
    }
}

fn texte_requisition(salles: usize, deplaces: usize, sans_salle: usize, refuses: usize) -> String {
    let mut t = if salles == 0 {
        "Les salles étaient déjà réservées.".to_string()
    } else {
        format!("{salles} salle(s) réservée(s).")
    };
    if deplaces > 0 {
        t.push_str(&format!(" {deplaces} cours déplacé(s)."));
    }
    if sans_salle > 0 {
        t.push_str(&format!(
            " {sans_salle} cours sans salle libre : à déplacer dans l'emploi du temps."
        ));
    }
    if refuses > 0 {
        t.push_str(&format!(
            " {refuses} déplacement(s) refusé(s) par l'emploi du temps (droit ou contrainte) : à traiter à la main."
        ));
    }
    t
}

/// La réservation se prépare (liste des cours et des salles proposées, sans rien écrire) puis se confirme.
#[component]
fn ReservationSalles(epreuve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let apercu = RwSignal::new(None::<Vec<CoursADeplacer>>);
    let deplacer = RwSignal::new(true);
    view! {
        <p class="texte-attenue">"Réserver les salles de l'épreuve les rend indisponibles. Les cours qui s'y tiennent peuvent être déplacés : la liste s'affiche avant tout changement."</p>
        {move || match apercu.get() {
            None => view! {
                <Bouton variante=Variante::Secondaire
                    on_click=Callback::new(move |_| leptos::task::spawn_local(async move {
                        match session_web::client().examens_requisition_apercu(epreuve).await {
                            Ok(l) => apercu.set(Some(l)),
                            Err(e) => ecriture.erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                        }
                    }))>"Préparer la réservation des salles"</Bouton>
            }.into_any(),
            Some(l) => view! {
                {if l.is_empty() {
                    view! { <p>"Aucun cours ne se tient dans ces salles pendant l'épreuve."</p> }.into_any()
                } else {
                    view! {
                        <table class="ui-tableau">
                            <caption>"Cours à déplacer"</caption>
                            <thead><tr><th scope="col">"Classe"</th><th scope="col">"Cours"</th><th scope="col">"Horaire"</th><th scope="col">"Salle actuelle"</th><th scope="col">"Salle proposée"</th></tr></thead>
                            <tbody>{l.into_iter().map(|c| view! {
                                <tr>
                                    <th scope="row">{c.classe}</th>
                                    <td>{c.matiere}</td>
                                    <td>{format!("{} à {}", c.heure_debut.format("%H:%M"), c.heure_fin.format("%H:%M"))}</td>
                                    <td>{c.salle_actuelle}</td>
                                    <td>{c.salle_proposee.unwrap_or_else(|| "À la main".to_string())}</td>
                                </tr>
                            }).collect_view()}</tbody>
                        </table>
                        <Case id="exa-req-deplacer" libelle="Déplacer aussi les cours" coche=deplacer/>
                    }.into_any()
                }}
                <div class="exa-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let r = session_web::client().examens_requisitionner(epreuve, deplacer.get_untracked()).await?;
                            apercu.set(None);
                            Ok(texte_requisition(r.salles, r.cours_deplaces, r.cours_sans_salle, r.cours_refuses))
                        }))>"Réserver les salles"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| apercu.set(None))>"Annuler"</Bouton>
                </div>
            }.into_any(),
        }}
    }
}

#[component]
pub fn CoursTouches(epreuve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session_web::client()
                .examens_seances_touchees(epreuve)
                .await
        }
    });
    view! {
        <section aria-labelledby="exa-cours">
            <h2 id="exa-cours" class="vs-section-titre">"Cours touchés"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ReservationSalles epreuve=epreuve ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun cours" message="Aucun cours prévu n'est touché par cette épreuve."/> }.into_any(),
                Some(Ok(l)) => {
                    let entiers = l.iter().filter(|s| s.portee == "entiere").count();
                    view! { <Liste cours=l/>
                        {(entiers > 0).then(|| view! {
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    let (n, ko) = session_web::client().examens_neutraliser(epreuve).await?;
                                    let reste = if ko > 0 { format!(", {ko} à traiter à la main") } else { String::new() };
                                    Ok(format!("{n} cours neutralisé(s), familles et élèves prévenus{reste}."))
                                }))>{format!("Neutraliser les {entiers} cours entiers (direction)")}</Bouton>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Liste(cours: Vec<SeanceTouchee>) -> impl IntoView {
    view! {
        <table class="ui-tableau">
            <caption>"Cours prévus pendant l'épreuve"</caption>
            <thead><tr><th scope="col">"Classe"</th><th scope="col">"Cours"</th><th scope="col">"Horaire"</th><th scope="col">"Concerné"</th></tr></thead>
            <tbody>{cours.into_iter().map(|s| view! {
                <tr>
                    <th scope="row">{s.classe}</th>
                    <td>{s.matiere}</td>
                    <td>{format!("{} à {}", s.heure_debut.format("%H:%M"), s.heure_fin.format("%H:%M"))}</td>
                    <td>{libelle_portee(&s.portee)}</td>
                </tr>
            }).collect_view()}</tbody>
        </table>
    }
}

#[cfg(test)]
mod tests {
    use super::texte_requisition;

    #[test]
    fn le_compte_rendu_dit_ce_qui_reste_a_faire() {
        assert_eq!(
            texte_requisition(0, 0, 0, 0),
            "Les salles étaient déjà réservées."
        );
        assert!(texte_requisition(2, 1, 3, 0).contains("3 cours sans salle libre"));
        assert!(texte_requisition(2, 1, 0, 4).contains("4 déplacement(s) refusé(s)"));
    }
}
