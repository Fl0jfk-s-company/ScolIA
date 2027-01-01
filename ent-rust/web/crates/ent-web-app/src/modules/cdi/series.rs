//! Séries de classe : un professeur emprunte une série d'exemplaires d'un même titre pour sa classe ; le CDI les attribue
//! élève par élève (facultatif) et suit les retours. Les exemplaires non rendus restent rattachés au professeur.

use ent_types::cdi::{AttribuerExemplaireDto, PreterSerieDto};
use ent_types::cdi_campagne::TransfertSerieDto;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{codes_depuis_texte, nettoyer_code, nettoyer_jeton, resume_serie};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Une série compte au plus 200 exemplaires (une classe, avec de la marge) ; le serveur applique la même borne.
const SERIE_MAX: usize = 200;

#[component]
pub fn SeriesClasse() -> impl IntoView {
    let series = LocalResource::new(|| async { session::client().cdi_series_classe().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| series.refetch()));
    let bilan = RwSignal::new(None::<Uuid>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Preter ecriture=ecriture/>
        <section aria-labelledby="cdi-series">
            <h2 id="cdi-series" class="vs-section-titre">"Séries prêtées"</h2>
            {move || match series.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des séries…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| series.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune série prêtée" message="Une série prêtée à un professeur apparaît ici jusqu'au retour du dernier exemplaire."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|s| {
                            let (id, texte, ouverte) = (s.id, resume_serie(&s), s.close_le.is_none());
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| bilan.set(Some(id)))>"Bilan"</Bouton>
                                    {ouverte.then(|| view! {
                                        <Attribuer serie=id ecriture=ecriture/>
                                        <Confier serie=id ecriture=ecriture/>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || bilan.get().map(|id| view! { <Bilan id=id fermer=Callback::new(move |_| bilan.set(None))/> })}
    }
}

#[component]
fn Preter(ecriture: Ecriture) -> impl IntoView {
    let carte = RwSignal::new(String::new());
    let codes = RwSignal::new(String::new());
    let derogation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cdi-serie-preter">
            <h2 id="cdi-serie-preter" class="vs-section-titre">"Prêter une série à un professeur"</h2>
            <ChampTexte id="cdi-serie-carte" libelle="Carte du professeur" valeur=carte genre="password" autocomplete="new-password"/>
            <ZoneTexte id="cdi-serie-codes" libelle="Codes-barres des exemplaires remis (un par ligne, tous du même titre)" valeur=codes/>
            <ChampTexte id="cdi-serie-derogation" libelle="Motif de dérogation (si le serveur le demande)" valeur=derogation/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let jeton = nettoyer_jeton(&carte.get_untracked());
                let liste = codes_depuis_texte(&codes.get_untracked(), SERIE_MAX);
                match (jeton, liste) {
                    (Err(m), _) | (_, Err(m)) => erreur.set(Some(m)),
                    (Ok(jeton), Ok(codes_barres)) => {
                        erreur.set(None);
                        let d = derogation.get_untracked();
                        let corps = PreterSerieDto {
                            jeton,
                            codes_barres,
                            derogation_motif: Some(d.trim().to_string()).filter(|t| !t.is_empty()),
                        };
                        carte.set(String::new());
                        ecriture.lancer(async move {
                            let s = session::client().cdi_preter_serie(&corps).await?;
                            codes.set(String::new());
                            Ok(format!("Série prêtée : {} exemplaire{}.", s.total, if s.total > 1 { "s" } else { "" }))
                        })
                    }
                }
            })>"Prêter la série"</Bouton>
        </section>
    }
}

#[component]
fn Attribuer(serie: Uuid, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let trouves = LocalResource::new(move || {
        let t = recherche.get();
        async move {
            if t.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            let f = ent_web_api::FiltreListeEleves {
                q: t,
                limite: 20,
                ..Default::default()
            };
            session::client().eleves_liste(&f).await.map(|l| l.eleves)
        }
    });
    view! {
        <details>
            <summary>"Attribuer un exemplaire à un élève"</summary>
            <ChampTexte id=format!("cdi-attr-code-{serie}") libelle="Code-barres de l'exemplaire" valeur=code/>
            <ChampTexte id=format!("cdi-attr-q-{serie}") libelle="Élève (2 lettres au moins du nom)" valeur=recherche genre="search"/>
            {move || {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un élève…".to_string()))
                    .chain(trouves.get().and_then(|r| r.ok()).unwrap_or_default().into_iter().map(|e| {
                        let classe = e.classe.map(|c| format!(" ({c})")).unwrap_or_default();
                        (e.id.to_string(), format!("{} {}{classe}", e.prenom, e.nom))
                    }))
                    .collect();
                view! { <Selection id=format!("cdi-attr-eleve-{serie}") libelle="Élève" valeur=eleve options=options/> }
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let c = nettoyer_code(&code.get_untracked());
                let e = Uuid::parse_str(eleve.get_untracked().trim()).map_err(|_| "Choisissez un élève dans la liste.".to_string());
                match (c, e) {
                    (Err(m), _) | (_, Err(m)) => erreur.set(Some(m)),
                    (Ok(code_barres), Ok(eleve_id)) => {
                        erreur.set(None);
                        let corps = AttribuerExemplaireDto { code_barres, eleve_id };
                        ecriture.lancer(async move {
                            session::client().cdi_attribuer_serie(serie, &corps).await?;
                            code.set(String::new());
                            eleve.set(String::new());
                            Ok("Exemplaire attribué.".to_string())
                        })
                    }
                }
            })>"Attribuer"</Bouton>
        </details>
    }
}

/// Réservé au comptoir : le serveur refuse les autres.
#[component]
fn Confier(serie: Uuid, ecriture: Ecriture) -> impl IntoView {
    let carte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Confier à un autre professeur"</summary>
            <p class="texte-attenue">"Les exemplaires encore dehors passent à son nom ; les attributions aux élèves sont effacées."</p>
            <ChampTexte id=format!("cdi-confier-{serie}") libelle="Carte du nouveau professeur" valeur=carte genre="password" autocomplete="new-password"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match nettoyer_jeton(&carte.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(jeton) => {
                        erreur.set(None);
                        carte.set(String::new());
                        ecriture.lancer(async move {
                            session::client().cdi_transferer_serie(serie, &TransfertSerieDto { jeton }).await?;
                            Ok("Série confiée.".to_string())
                        })
                    }
                }
            })>"Confier la série"</Bouton>
        </details>
    }
}

#[component]
fn Bilan(id: Uuid, fermer: Callback<()>) -> impl IntoView {
    let bilan =
        LocalResource::new(move || async move { session::client().cdi_bilan_serie(id).await });
    view! {
        <section aria-labelledby="cdi-bilan">
            <h2 id="cdi-bilan" class="vs-section-titre">"Bilan de la série"</h2>
            {move || match bilan.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du bilan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
                Some(Ok(b)) => {
                    let resume = resume_serie(&b.serie);
                    view! {
                        <p>{resume}</p>
                        {if b.manquants.is_empty() {
                            view! { <p class="texte-attenue">"Aucun exemplaire manquant."</p> }.into_any()
                        } else {
                            view! {
                                <p>"Exemplaires à récupérer :"</p>
                                <ul class="voy-liste voy-liste--simple">
                                    {b.manquants.into_iter().map(|m| {
                                        let qui = match (m.eleve_prenom, m.eleve_nom) {
                                            (Some(p), Some(n)) => format!("{p} {n}"),
                                            (None, Some(n)) => n,
                                            _ => "reste chez le professeur".to_string(),
                                        };
                                        let note = if m.hors_cours { " (n'est plus dans le cours)" } else { "" };
                                        view! { <li>{format!("Code {} · {qui}{note}", m.code_barres)}</li> }
                                    }).collect_view()}
                                </ul>
                            }.into_any()
                        }}
                    }.into_any()
                }
            }}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| fermer.run(()))>"Fermer le bilan"</Bouton>
        </section>
    }
}
