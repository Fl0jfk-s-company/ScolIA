//! Repas au réel : brouillons d'une période, par foyer, à partir des passages au self. L'aperçu dit qui sera facturé,
//! combien, et pourquoi certains ne le sont pas ; rien n'est écrit avant « Créer les brouillons », rien n'est émis ici.

use chrono::NaiveDate;
use ent_web_api::types_finances_auto::RepasPeriodeBody;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::euros;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub(super) fn RepasAuReel() -> impl IntoView {
    let articles = LocalResource::new(|| async { session::client().catalogue_articles().await });
    let annee = RwSignal::new(String::new());
    let article = RwSignal::new(String::new());
    let panier = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let exclus = RwSignal::new(Vec::<Uuid>::new());
    let demande = RwSignal::new(None::<RepasPeriodeBody>);
    let erreur = RwSignal::new(None::<String>);
    let apercu = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                None => Ok(None),
                Some(d) => session::client().fauto_repas(&d).await.map(Some),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| apercu.refetch()));
    let voir = Callback::new(move |choisi: String| {
        let date =
            |s: RwSignal<String>| NaiveDate::parse_from_str(&s.get_untracked(), "%Y-%m-%d").ok();
        let (Ok(article_id), Some(du), Some(au)) = (Uuid::parse_str(&choisi), date(du), date(au))
        else {
            erreur.set(Some("Choisissez l'article et les deux dates.".into()));
            return;
        };
        erreur.set(None);
        exclus.set(Vec::new());
        demande.set(Some(RepasPeriodeBody {
            annee_scolaire: annee.get_untracked().trim().to_string(),
            article_id,
            du,
            au,
            article_panier_id: Uuid::parse_str(&panier.get_untracked()).ok(),
            exclus: Vec::new(),
            apercu: true,
        }));
    });
    let creer = Callback::new(move |_| {
        let Some(mut d) = demande.get_untracked() else {
            return;
        };
        d.apercu = false;
        d.exclus = exclus.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().fauto_repas(&d).await?;
            Ok(format!(
                "{} ligne(s) en brouillon, à relire dans « Factures à émettre ».",
                r.posees
            ))
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p>"Les repas non compris dans un forfait, sur une période terminée. Un mois entier validé par la restauration fait foi (jours dus moins les remises accordées) ; sinon, les passages au self."</p>
        {move || match articles.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| articles.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = l.iter()
                    .filter(|a| a.actif && a.categorie == "restauration" && a.unite.as_deref() == Some("repas"))
                    .map(|a| (a.id.to_string(), a.libelle.clone()))
                    .collect();
                let Some(premier) = options.first().map(|o| o.0.clone()) else {
                    return view! {
                        <Alerte niveau=Niveau::Info titre="Aucun article vendu au repas : créez dans le catalogue un article de restauration dont l'unité est « repas », avec son prix dans la grille.".to_string()/>
                    }.into_any();
                };
                if article.get_untracked().is_empty() {
                    article.set(premier);
                }
                let options_panier: Vec<(String, String)> = std::iter::once((String::new(), "Ne pas les facturer".to_string()))
                    .chain(options.iter().cloned())
                    .collect();
                view! {
                    <ChampTexte id="repas-annee" libelle="Année (ex. 2026-2027)" valeur=annee/>
                    <Selection id="repas-article" libelle="Article" valeur=article options=options/>
                    <Selection id="repas-panier" libelle="Paniers apportés par la famille (PAI)" valeur=panier options=options_panier/>
                    <ChampTexte id="repas-du" libelle="Du" genre="date" valeur=du/>
                    <ChampTexte id="repas-au" libelle="Au" genre="date" valeur=au
                        erreur=Signal::derive(move || erreur.get())/>
                    <Bouton variante=Variante::Secondaire
                        on_click=Callback::new(move |_| voir.run(article.get_untracked()))>"Calculer"</Bouton>
                }.into_any()
            }
        }}
        {move || match apercu.get() {
            None => view! { <Squelette lignes=3 libelle="Calcul…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/>
            }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(r))) if r.lignes.is_empty() => view! {
                <Alerte niveau=Niveau::Info titre="Rien à facturer sur cette période.".to_string()/>
            }.into_any(),
            Some(Ok(Some(r))) => view! {
                <p>"Total à facturer : "<strong>{euros(r.total_centimes)}</strong></p>
                <div class="fin-defilement"><table class="fin-tableau">
                    <caption class="ui-sr">"Repas par élève"</caption>
                    <thead><tr><th scope="col">"Facturer"</th><th scope="col">"Élève"</th><th scope="col">"Repas"</th>
                        <th scope="col">"Paniers"</th><th scope="col">"Remises"</th>
                        <th scope="col">"Prix"</th><th scope="col">"Total"</th><th scope="col">"Remarque"</th></tr></thead>
                    <tbody>
                        {r.lignes.into_iter().map(|l| {
                            let id = l.eleve_id;
                            let ecarte = l.ecarte.is_some();
                            view! {
                                <tr>
                                    <td>{(!ecarte).then(|| view! {
                                        <input type="checkbox" aria-label=format!("Facturer {}", l.eleve)
                                            prop:checked=move || !exclus.with(|x| x.contains(&id))
                                            on:change=move |_| exclus.update(|x| match x.iter().position(|y| *y == id) {
                                                Some(i) => { x.remove(i); }
                                                None => x.push(id),
                                            })/>
                                    })}</td>
                                    <th scope="row">{l.eleve.clone()}</th>
                                    <td class="fin-nombre">{l.repas}</td>
                                    <td class="fin-nombre">{l.paniers}</td>
                                    <td class="fin-nombre">{l.remises}</td>
                                    <td class="fin-nombre">{l.prix_centimes.map(euros)}</td>
                                    <td class="fin-nombre">{(!ecarte).then(|| euros(l.total_centimes))}</td>
                                    <td>{l.ecarte.clone()}</td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table></div>
                <Bouton variante=Variante::Primaire on_click=creer
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Créer les brouillons"
                </Bouton>
            }.into_any(),
        }}
    }
}
