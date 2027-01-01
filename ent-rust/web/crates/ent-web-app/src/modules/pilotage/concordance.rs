//! Année de doublon : on colle les chiffres de l'ancien logiciel, ScolIA montre les écarts avec les siens et chacun reçoit une cause.
//! Des agrégats seulement, jamais un nom.

use ent_types::pilotage::{EcartConcordanceDto, ExpliquerEcartBody, ImporterConcordanceBody};
use ent_web_ui::{Bouton, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const CAUSES: [(&str, &str); 5] = [
    ("definition", "Définitions différentes"),
    ("saisie_manquante", "Saisie manquante"),
    ("erreur_scolia", "Erreur de ScolIA"),
    ("erreur_source", "Erreur de l'ancien logiciel"),
    ("autre", "Autre"),
];

fn libelle_cause(c: &str) -> &'static str {
    CAUSES
        .iter()
        .find(|(v, _)| *v == c)
        .map(|(_, l)| *l)
        .unwrap_or("Autre")
}

fn nombre(x: f64) -> String {
    format!("{x}").replace('.', ",")
}

/// Phrase d'une ligne : les deux chiffres et l'écart, sans inventer de zéro.
fn phrase(e: &EcartConcordanceDto) -> String {
    match e.valeur_scolia {
        None => format!(
            "ancien {}, ScolIA sans valeur diffusable",
            nombre(e.valeur_source)
        ),
        Some(v) if (v - e.valeur_source).abs() < 0.05 => format!("{} des deux côtés", nombre(v)),
        Some(v) => format!(
            "ancien {}, ScolIA {}, écart {}",
            nombre(e.valeur_source),
            nombre(v),
            nombre(((v - e.valeur_source) * 10.0).round() / 10.0)
        ),
    }
}

#[component]
pub fn Concordance(periode: Uuid) -> impl IntoView {
    let lots = LocalResource::new(|| async { session::client().pil_concordance_lots().await });
    let choisi = RwSignal::new(None::<Uuid>);
    let ecarts = LocalResource::new(move || {
        let lot = choisi.get();
        async move {
            match lot {
                Some(l) => session::client().pil_concordance_ecarts(l).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        lots.refetch();
        ecarts.refetch();
    }));
    let source = RwSignal::new("charlemagne".to_string());
    let texte = RwSignal::new(String::new());
    let cause = RwSignal::new("definition".to_string());
    let commentaire = RwSignal::new(String::new());
    let importer = Callback::new(move |_| {
        let b = ImporterConcordanceBody {
            source: source.get_untracked(),
            periode_id: periode,
            texte: texte.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_concordance_importer(&b).await?;
            texte.set(String::new());
            Ok("Comparaison enregistrée.".to_string())
        });
    });
    let reprendre = Callback::new(move |_| {
        let b = ImporterConcordanceBody {
            source: source.get_untracked(),
            periode_id: periode,
            texte: texte.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_externe_importer(&b).await?;
            texte.set(String::new());
            Ok("Chiffres repris : ils servent de comparaison à l'an dernier, marqués « source externe ».".to_string())
        });
    });
    view! {
        <section aria-labelledby="pil-concordance">
            <h2 id="pil-concordance" class="vs-section-titre">"Concordance avec l'ancien logiciel"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="pil-conc-source" libelle="Origine des chiffres" valeur=source options=vec![("charlemagne".into(), "Charlemagne".into()), ("siecle_bee".into(), "SIECLE / BEE".into()), ("autre".into(), "Autre".into())]/>
            <ZoneTexte id="pil-conc-texte" libelle="Chiffres à comparer sur la période affichée" aide="Une ligne par cellule : indicateur;cellule;valeur. Par exemple effectifs.au_jour;Établissement;512. Aucun nom." valeur=texte/>
            <Bouton en_cours=ecriture.en_cours on_click=importer>"Comparer"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=reprendre>"Reprendre comme chiffres de l'an dernier"</Bouton>
            <p class="champ-aide">"Pour la reprise : les chiffres de l'année précédente de l'ancien logiciel, à comparer à la période affichée. Un effectif sous le seuil de diffusion de l'indicateur (5, 10 pour les plus sensibles, ou celui de l'établissement) n'est pas repris, ni un taux calculé sur moins que ce seuil."</p>
            {move || match lots.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des comparaisons…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune comparaison."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let origine = match x.source.as_str() { "charlemagne" => "Charlemagne", "siecle_bee" => "SIECLE / BEE", _ => "Autre" };
                            view! { <li>
                                <span>{format!("{origine}, période du {}, importé le {} : {} cellules, {} identiques, {} écarts à expliquer", x.periode, x.date, x.total, x.identiques, x.a_expliquer)}</span>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>"Voir les écarts"</Bouton>
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match ecarts.get() {
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <Selection id="pil-conc-cause" libelle="Cause à attribuer" valeur=cause options=CAUSES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                    <ZoneTexte id="pil-conc-commentaire" libelle="Précision (facultative)" valeur=commentaire/>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            let differe = e.valeur_scolia.is_none_or(|v| (v - e.valeur_source).abs() >= 0.05);
                            let explication = e.cause.as_deref().map(|c| format!("{}{}", libelle_cause(c), e.commentaire.as_deref().map(|t| format!(" : {t}")).unwrap_or_default()));
                            view! { <li>
                                <p><strong>{format!("{} · {}", e.indicateur_code, e.cellule)}</strong>" : "{phrase(&e)}</p>
                                {explication.map(|t| view! { <p class="champ-aide">{t}</p> })}
                                {differe.then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    let b = ExpliquerEcartBody { cause: cause.get_untracked(), commentaire: Some(commentaire.get_untracked()) };
                                    ecriture.lancer(async move {
                                        session::client().pil_concordance_expliquer(id, &b).await?;
                                        commentaire.set(String::new());
                                        Ok("Écart expliqué.".to_string())
                                    });
                                })>"Attribuer la cause"</Bouton> })}
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}
