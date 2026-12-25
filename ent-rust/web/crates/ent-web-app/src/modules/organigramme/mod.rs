//! Organigramme fonctionnel : `/web/personnels/organigramme`. Calculé à partir de l'annuaire (fonctions
//! tenues), jamais dessiné à la main ; les postes viennent de « Qui appeler ? ». Aucune coordonnée personnelle.

use ent_types::annuaire_tel::NumeroDto;
use ent_types::personnels::AgentResumeDto;
use ent_web_ui::{EnTetePage, EtatVide, LienBouton, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Pôles dans l'ordre où on les cherche.
const POLES: &[(&str, &str)] = &[
    ("direction", "Direction"),
    ("education", "Vie scolaire et éducation"),
    ("administration", "Administration et gestion"),
    ("sante_social", "Santé et social"),
    ("enseignement", "Enseignement"),
    ("accompagnement", "Accompagnement des élèves"),
    ("technique", "Services techniques"),
    ("service_agents", "Agents de service"),
    ("intervention", "Intervenants"),
    ("autre", "Autres"),
];

/// Répartit les agents par pôle ; une famille inconnue ou absente va dans « Autres ». Pôles vides omis.
pub fn par_pole(agents: Vec<AgentResumeDto>) -> Vec<(&'static str, Vec<AgentResumeDto>)> {
    let code = |a: &AgentResumeDto| {
        let f = a.famille.as_deref().unwrap_or("autre");
        if POLES.iter().any(|p| p.0 == f) {
            f.to_string()
        } else {
            "autre".to_string()
        }
    };
    POLES
        .iter()
        .filter_map(|(c, libelle)| {
            let mut l: Vec<AgentResumeDto> =
                agents.iter().filter(|a| code(a) == *c).cloned().collect();
            l.sort_by(|a, b| {
                (&a.fonction_libelle, &a.nom_affiche).cmp(&(&b.fonction_libelle, &b.nom_affiche))
            });
            (!l.is_empty()).then_some((*libelle, l))
        })
        .collect()
}

fn poste_de(numeros: &[NumeroDto], agent: uuid::Uuid) -> Option<String> {
    numeros
        .iter()
        .filter(|n| n.agent_id == Some(agent))
        .find_map(|n| n.poste.clone().or_else(|| n.ligne_directe.clone()))
}

#[component]
pub fn PageOrganigramme() -> impl IntoView {
    let annuaire =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let numeros = LocalResource::new(|| async { session::client().numeros_lister().await });
    view! {
        <Title text="Organigramme"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Organigramme".to_string()
            sous_titre="Qui fait quoi, par pôle. Pour l'imprimer, utilisez l'impression du navigateur.".to_string()
        />
        <div class="anp-actions">
            <LienBouton href="/web/demandes".to_string() variante=Variante::Secondaire>"Adresser une demande"</LienBouton>
            <LienBouton href="/web/personnels/telephones".to_string() variante=Variante::Secondaire>"Qui appeler ?"</LienBouton>
        </div>
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de l'organigramme…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun agent" message="Aucun agent en activité."/> }.into_any(),
            Some(Ok(l)) => {
                // Sans les numéros (refus ou panne), l'organigramme reste utile.
                let tel = numeros.get().and_then(Result::ok).unwrap_or_default();
                par_pole(l).into_iter().map(|(pole, agents)| view! {
                    <section class="classe-section">
                        <h2>{pole}</h2>
                        <ul class="ui-liste">
                            {agents.into_iter().map(|a| {
                                let poste = poste_de(&tel, a.agent_id);
                                view! {
                                    <li class="ui-liste__element">
                                        <div class="ui-liste__principal">
                                            <span class="ui-liste__titre">{a.nom_affiche}</span>
                                            {a.fonction_libelle.map(|f| view! { <span class="ui-liste__detail">{f}</span> })}
                                            {poste.map(|p| view! { <span class="ui-liste__detail">{format!("Téléphone : {p}")}</span> })}
                                        </div>
                                        {a.email.map(|m| view! { <a href=format!("mailto:{m}")>{m.clone()}</a> })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                }).collect_view().into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(nom: &str, famille: Option<&str>) -> AgentResumeDto {
        AgentResumeDto {
            agent_id: uuid::Uuid::nil(),
            nom_affiche: nom.into(),
            fonction_code: None,
            fonction_libelle: None,
            famille: famille.map(str::to_string),
            etat: "actif".into(),
            email: None,
            user_id: None,
            identite_restreinte: false,
        }
    }

    #[test]
    fn range_par_pole_direction_en_tete_et_inconnus_en_fin() {
        let r = par_pole(vec![
            a("Zoé", None),
            a("Bo", Some("enseignement")),
            a("Al", Some("direction")),
            a("Cy", Some("inconnue")),
        ]);
        let noms: Vec<_> = r.iter().map(|(p, l)| (*p, l.len())).collect();
        assert_eq!(
            noms,
            vec![("Direction", 1), ("Enseignement", 1), ("Autres", 2)]
        );
        assert_eq!(r[2].1[0].nom_affiche, "Cy");
    }
}
