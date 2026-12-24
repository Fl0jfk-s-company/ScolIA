//! Augmenter (ou baisser) les tarifs d'un brouillon : tout, un article, des niveaux, des régimes. L'aperçu montre
//! chaque ligne et permet d'en écarter à la main ; rien n'est écrit avant « Appliquer ».

use ent_types::finances_grilles::{Arrondi, ModeHausse, TarifGrilleDto};
use ent_web_api::finances_grilles::HausseGrille;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{centimes_depuis_saisie, euros};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_regime(r: &str) -> String {
    match r {
        "externe" => "Externe",
        "demi_pension" => "Demi-pension",
        "interne" => "Interne",
        autre => autre,
    }
    .to_string()
}

/// Valeurs distinctes, triées.
fn distinctes(l: impl Iterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = l.collect();
    v.sort();
    v.dedup();
    v
}

#[component]
pub fn AugmenterTarifs(id: Uuid, tarifs: Vec<TarifGrilleDto>, ecriture: Ecriture) -> impl IntoView {
    let niveaux_presents = distinctes(tarifs.iter().filter_map(|t| t.niveau.clone()));
    let regimes_presents = distinctes(tarifs.iter().filter_map(|t| t.regime.clone()));
    let mut articles = vec![(String::new(), "Tous les articles".to_string())];
    for t in &tarifs {
        let cle = t.article_id.to_string();
        if !articles.iter().any(|(v, _)| *v == cle) {
            articles.push((cle, t.article_code.clone()));
        }
    }
    let mode = RwSignal::new("pourcentage".to_string());
    let valeur = RwSignal::new(String::new());
    let arrondi = RwSignal::new("euro".to_string());
    let article = RwSignal::new(String::new());
    let niveaux = RwSignal::new(Vec::<String>::new());
    let regimes = RwSignal::new(Vec::<String>::new());
    let exclus = RwSignal::new(Vec::<Uuid>::new());
    let demande = RwSignal::new(None::<HausseGrille>);
    let erreur = RwSignal::new(None::<String>);
    let apercu = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                None => Ok(None),
                Some(d) => session::client().augmenter_grille(id, &d).await.map(Some),
            }
        }
    });
    let voir = Callback::new(move |_| {
        let saisie = valeur.get_untracked();
        let saisie = saisie.trim();
        let (signe, reste) = match saisie.strip_prefix('-') {
            Some(r) => (-1, r),
            None => (1, saisie.strip_prefix('+').unwrap_or(saisie)),
        };
        // « 2,5 » : 250 points de base en pourcentage, 250 centimes en montant.
        let Ok(v) = centimes_depuis_saisie(reste) else {
            erreur.set(Some("Saisissez un nombre, par exemple 3 ou -2,5.".into()));
            return;
        };
        erreur.set(None);
        exclus.set(Vec::new());
        demande.set(Some(HausseGrille {
            mode: match mode.get_untracked().as_str() {
                "montant" => ModeHausse::Montant,
                _ => ModeHausse::Pourcentage,
            },
            valeur: signe * v,
            arrondi: match arrondi.get_untracked().as_str() {
                "aucun" => Arrondi::Aucun,
                "cinq_euros" => Arrondi::CinqEuros,
                _ => Arrondi::Euro,
            },
            article_id: Uuid::parse_str(&article.get_untracked()).ok(),
            niveaux: niveaux.get_untracked(),
            regimes: regimes.get_untracked(),
            exclus: Vec::new(),
            apercu: true,
        }));
    });
    let appliquer = Callback::new(move |_| {
        let Some(mut d) = demande.get_untracked() else {
            return;
        };
        d.apercu = false;
        d.exclus = exclus.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().augmenter_grille(id, &d).await?;
            demande.set(None);
            Ok(format!("{} tarif(s) modifié(s).", r.lignes.len()))
        });
    });
    let coches = |titre: &'static str,
                  choix: Vec<(String, String)>,
                  retenus: RwSignal<Vec<String>>| {
        (choix.len() > 1).then(|| {
            view! {
                <fieldset>
                    <legend>{titre}" (rien de coché : tous)"</legend>
                    {choix.into_iter().map(|(v, l)| {
                        let (a, b) = (v.clone(), v);
                        view! {
                            <label class="fin-case">
                                <input type="checkbox"
                                    prop:checked=move || retenus.with(|x| x.contains(&a))
                                    on:change=move |_| retenus.update(|x| match x.iter().position(|y| *y == b) {
                                        Some(i) => { x.remove(i); }
                                        None => x.push(b.clone()),
                                    })/>
                                " "{l}
                            </label>
                        }
                    }).collect_view()}
                </fieldset>
            }
        })
    };
    let options = |l: &[(&str, &str)]| {
        l.iter()
            .map(|(v, t)| (v.to_string(), t.to_string()))
            .collect::<Vec<_>>()
    };
    view! {
        <section class="classe-section" aria-labelledby="grille-hausse">
            <h2 id="grille-hausse">"Augmenter ou baisser les tarifs"</h2>
            <Selection id="hausse-mode" libelle="En" valeur=mode
                options=options(&[("pourcentage", "Pourcentage"), ("montant", "Euros par an")])/>
            <ChampTexte id="hausse-valeur" libelle="Valeur (négative pour baisser)" valeur=valeur
                inputmode="decimal" erreur=Signal::derive(move || erreur.get())/>
            <Selection id="hausse-arrondi" libelle="Arrondi" valeur=arrondi
                options=options(&[("euro", "À l'euro"), ("cinq_euros", "À 5 euros"), ("aucun", "Au centime")])/>
            <Selection id="hausse-article" libelle="Article" valeur=article options=articles/>
            {coches("Niveaux", niveaux_presents.into_iter().map(|n| (n.clone(), n)).collect(), niveaux)}
            {coches("Régimes", regimes_presents.into_iter().map(|r| {
                let l = libelle_regime(&r);
                (r, l)
            }).collect(), regimes)}
            <Bouton variante=Variante::Secondaire on_click=voir>"Voir l'effet"</Bouton>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=2 libelle="Calcul…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/>
                }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(a))) if a.lignes.is_empty() => view! {
                    <Alerte niveau=Niveau::Info titre="Aucun tarif ne correspond.".to_string()/>
                }.into_any(),
                Some(Ok(Some(a))) => view! {
                    <div class="fin-defilement"><table class="fin-tableau">
                        <caption>"Effet de la règle"</caption>
                        <thead><tr><th scope="col">"Changer"</th><th scope="col">"Tarif"</th>
                            <th scope="col">"Avant"</th><th scope="col">"Après"</th></tr></thead>
                        <tbody>
                            {a.lignes.into_iter().map(|l| {
                                let t = l.tarif_id;
                                let nom = [
                                    Some(l.article_code.clone()),
                                    l.niveau.clone(),
                                    l.regime.as_deref().map(libelle_regime),
                                ].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                                view! {
                                    <tr>
                                        <td><input type="checkbox" aria-label=format!("Changer {nom}")
                                            prop:checked=move || !exclus.with(|x| x.contains(&t))
                                            on:change=move |_| exclus.update(|x| match x.iter().position(|y| *y == t) {
                                                Some(i) => { x.remove(i); }
                                                None => x.push(t),
                                            })/></td>
                                        <th scope="row">{nom.clone()}</th>
                                        <td class="fin-nombre">{euros(l.avant_centimes)}</td>
                                        <td class="fin-nombre">{euros(l.apres_centimes)}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                    <Bouton variante=Variante::Primaire on_click=appliquer
                        en_cours=Signal::derive(move || ecriture.en_cours.get())>
                        "Appliquer aux lignes cochées"
                    </Bouton>
                }.into_any(),
            }}
        </section>
    }
}
