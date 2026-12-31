//! Cours touchés par une épreuve (EXA-126, 127) : les cours entièrement concernés se neutralisent en un geste ; les autres
//! sont listés pour être traités à la main.

use ent_web_api::SeanceTouchee;
use ent_web_ui::{Bouton, EtatVide, Squelette, Variante};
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

fn texte_requisition(salles: usize, deplaces: usize, restants: usize) -> String {
    let mut t = if salles == 0 {
        "Les salles étaient déjà réservées.".to_string()
    } else {
        format!("{salles} salle(s) réservée(s).")
    };
    if deplaces > 0 {
        t.push_str(&format!(" {deplaces} cours déplacé(s)."));
    }
    if restants > 0 {
        t.push_str(&format!(
            " {restants} cours sans salle libre : à déplacer dans l'emploi du temps."
        ));
    }
    t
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
            <p class="texte-attenue">"Réserver les salles de l'épreuve les rend indisponibles et déplace les cours qui s'y tenaient vers une salle libre assez grande."</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let r = session_web::client().examens_requisitionner(epreuve).await?;
                    Ok(texte_requisition(r.salles, r.cours_deplaces, r.cours_restants))
                }))>"Réserver les salles"</Bouton>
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
            texte_requisition(0, 0, 0),
            "Les salles étaient déjà réservées."
        );
        assert!(texte_requisition(2, 1, 3).contains("3 cours sans salle libre"));
    }
}
