//! Montée triée élève par élève (EQ026) et contrôle avant l'ouverture d'une année (EQ031).

use ent_types::referentiel_admin::{ChoixMonteeDto, LigneMonteeDto, SituationMontee};
use ent_web_api::ClasseApi;
use ent_web_ui::{EtatVide, Selection, Squelette};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Groupes de l'aperçu, dans l'ordre de lecture : d'abord ce qui demande un regard.
pub const SITUATIONS: [(SituationMontee, &str); 5] = [
    (SituationMontee::ADecider, "À décider"),
    (SituationMontee::SansClasseArrivee, "Sans classe d'arrivée"),
    (SituationMontee::Redouble, "Redoublements"),
    (SituationMontee::Part, "Départs (non montés)"),
    (SituationMontee::Monte, "Montent"),
];

/// Lignes d'aperçu avec la classe choisie à l'écran (vide : ne pas déplacer).
pub type LignesChoix = Vec<(LigneMonteeDto, RwSignal<String>)>;

pub fn preparer_choix(lignes: Vec<LigneMonteeDto>) -> LignesChoix {
    lignes
        .into_iter()
        .map(|l| {
            let init = l
                .classe_proposee_id
                .map(|c| c.to_string())
                .unwrap_or_default();
            (l, RwSignal::new(init))
        })
        .collect()
}

/// Seuls les choix qui s'écartent de la proposition sont envoyés au serveur.
pub fn choix_modifies(valeurs: &[(Uuid, Option<Uuid>, Option<Uuid>)]) -> Vec<ChoixMonteeDto> {
    valeurs
        .iter()
        .filter(|(_, propose, choisi)| propose != choisi)
        .map(|(eleve_id, _, choisi)| ChoixMonteeDto {
            eleve_id: *eleve_id,
            classe_id: *choisi,
        })
        .collect()
}

pub fn lire_choix(lignes: &LignesChoix) -> Vec<ChoixMonteeDto> {
    let v: Vec<_> = lignes
        .iter()
        .map(|(l, s)| {
            (
                l.eleve_id,
                l.classe_proposee_id,
                s.get_untracked().parse::<Uuid>().ok(),
            )
        })
        .collect();
    choix_modifies(&v)
}

/// Compteur des montées appliquées ou annulées : le contrôle avant ouverture se relit.
#[derive(Clone, Copy)]
pub struct Montees(pub RwSignal<u32>);

/// Un nouvel aperçu garde les corrections déjà faites à la main.
pub fn reporter_choix(lignes: &LignesChoix, choix: &[ChoixMonteeDto]) {
    for (l, v) in lignes {
        if let Some(c) = choix.iter().find(|c| c.eleve_id == l.eleve_id) {
            v.set(c.classe_id.map(|x| x.to_string()).unwrap_or_default());
        }
    }
}

#[component]
pub fn ListeSituations(lignes: LignesChoix, cibles: Vec<ClasseApi>) -> impl IntoView {
    let mut options = vec![(String::new(), "— ne pas déplacer —".to_string())];
    options.extend(cibles.iter().map(|c| (c.id.to_string(), c.libelle.clone())));
    let groupes = SITUATIONS
        .into_iter()
        .filter_map(|(situation, titre)| {
            let du_groupe: LignesChoix = lignes
                .iter()
                .filter(|(l, _)| l.situation == situation)
                .cloned()
                .collect();
            if du_groupe.is_empty() {
                return None;
            }
            let n = du_groupe.len();
            let options = options.clone();
            // Les élèves qui montent sont repliés : ils ne demandent rien.
            let ouvert = situation != SituationMontee::Monte;
            Some(view! {
                <details class="ra-section" open=ouvert>
                    <summary>{format!("{titre} : {n} élève(s)")}</summary>
                    <ul class="ra-liste">
                        {du_groupe
                            .into_iter()
                            .map(|(l, v)| {
                                let mention = [
                                    l.sans_reponse.then_some("famille sans réponse"),
                                    l.orientation.as_deref(),
                                    l.deja_affecte_id.map(|_| "déjà affecté : non modifié"),
                                ]
                                .into_iter()
                                .flatten()
                                .collect::<Vec<_>>()
                                .join(", ");
                                view! {
                                    <li class="ra-ligne">
                                        <span>
                                            {format!("{} {} ({})", l.nom, l.prenom, l.classe_source)}
                                            {(!mention.is_empty())
                                                .then(|| view! { <span class="texte-attenue">{format!(" — {mention}")}</span> })}
                                        </span>
                                        <Selection
                                            id=format!("montee-eleve-{}", l.eleve_id)
                                            libelle=format!("Classe d'arrivée de {} {}", l.prenom, l.nom)
                                            valeur=v
                                            options=options.clone()
                                        />
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </details>
            })
        })
        .collect_view();
    view! { {groupes} }
}

#[component]
pub fn ControleAvantOuverture(annee_id: Uuid, libelle: String) -> impl IntoView {
    let montees = use_context::<Montees>();
    let controle = LocalResource::new(move || {
        if let Some(Montees(n)) = montees {
            n.track();
        }
        async move { session::client().controle_ouverture(annee_id).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="ra-controle">
            <h2 id="ra-controle" class="vs-section-titre">{format!("Avant d'ouvrir {libelle}")}</h2>
            {move || match controle.get() {
                None => view! { <Squelette lignes=3 libelle="Contrôle en cours…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controle.refetch())/>
                }
                .into_any(),
                Some(Ok(c)) if c.points.is_empty() => view! {
                    <EtatVide titre="Rien à signaler" message="Tous les élèves attendus sont prêts pour la rentrée."/>
                }
                .into_any(),
                Some(Ok(c)) => view! {
                    <p class="texte-attenue">
                        "Ces points n'empêchent pas l'ouverture, sauf mention « bloquant »."
                    </p>
                    <ul class="ra-liste">
                        {c
                            .points
                            .into_iter()
                            .map(|p| {
                                let bloquant = if p.bloquant { " (bloquant)" } else { "" };
                                view! {
                                    <li class="ra-ligne">
                                        <div>
                                            <strong>{format!("{} : {}{bloquant}", p.libelle, p.nombre)}</strong>
                                            <p class="texte-attenue">{p.exemples.join(", ")}</p>
                                        </div>
                                        <a href=p.lien>"Corriger"</a>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seuls_les_ecarts_sont_envoyes() {
        let (e1, e2, a, b) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let c = choix_modifies(&[(e1, Some(a), Some(a)), (e2, Some(a), Some(b))]);
        assert_eq!(
            c,
            vec![ChoixMonteeDto {
                eleve_id: e2,
                classe_id: Some(b)
            }]
        );
        let c = choix_modifies(&[(e1, Some(a), None), (e2, None, None)]);
        assert_eq!(
            c,
            vec![ChoixMonteeDto {
                eleve_id: e1,
                classe_id: None
            }]
        );
    }
}
