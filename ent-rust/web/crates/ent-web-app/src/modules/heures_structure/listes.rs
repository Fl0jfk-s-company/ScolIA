//! Listes à imprimer (STR-111) et à la demande (STR-112) : classe, groupe, cours, enseignement, régime.
//! Trames : liste simple, émargement, étiquettes, affichage de rentrée (prénom et initiale, R-S9).

use ent_types::structure_cours::{LigneListeDto, ListeFiltreDto};
use ent_web_ui::{Bouton, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::eleves_gestion::modele::REGIMES;
use crate::noyau::ecriture::message_echec;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Ligne CSV sûre pour un tableur (une valeur commençant par =, +, - ou @ est neutralisée).
fn champ_csv(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

pub fn csv(l: &[LigneListeDto]) -> String {
    let mut t = String::from("Nom;Prénom;Classe;Régime;Enseignements\r\n");
    for e in l {
        let c = [
            e.nom.as_str(),
            e.prenom.as_str(),
            e.classe.as_deref().unwrap_or(""),
            e.regime.as_deref().unwrap_or(""),
            e.enseignements.as_deref().unwrap_or(""),
        ]
        .map(champ_csv);
        t.push_str(&c.join(";"));
        t.push_str("\r\n");
    }
    t
}

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}

#[component]
pub(super) fn Listes(annee: RwSignal<String>) -> impl IntoView {
    let filtre_type = RwSignal::new("classe".to_string());
    let valeur = RwSignal::new(String::new());
    let trame = RwSignal::new("simple".to_string());
    let resultat = RwSignal::new(None::<Vec<LigneListeDto>>);
    let erreur = RwSignal::new(None::<String>);
    let choix = LocalResource::new(move || {
        let (a, t) = (annee.get().parse::<Uuid>().ok(), filtre_type.get());
        async move {
            let Some(a) = a else { return Ok(Vec::new()) };
            let c = session::client();
            let l: Vec<(String, String)> = match t.as_str() {
                "classe" => c
                    .classes_annee(a, aujourdhui())
                    .await?
                    .into_iter()
                    .map(|x| (x.id.to_string(), x.code))
                    .collect(),
                "groupe" => c
                    .groupes_admin(Some(a))
                    .await?
                    .into_iter()
                    .map(|x| (x.id.to_string(), x.libelle))
                    .collect(),
                "cours" => c
                    .cours_structure(Some(a), false, false)
                    .await?
                    .into_iter()
                    .map(|x| {
                        (
                            x.id.to_string(),
                            format!("{} — {}", x.cible_code, x.libelle),
                        )
                    })
                    .collect(),
                "offre" => c
                    .offres_structure(Some(a))
                    .await?
                    .into_iter()
                    .map(|x| (x.id.to_string(), x.libelle))
                    .collect(),
                _ => REGIMES
                    .iter()
                    .map(|(v, l)| (v.to_string(), l.to_string()))
                    .collect(),
            };
            Ok::<_, ent_web_api::ApiError>(l)
        }
    });
    // Un changement de critère efface la liste affichée : elle ne doit jamais contredire le filtre.
    Effect::new(move |_| {
        annee.track();
        filtre_type.track();
        valeur.set(String::new());
        resultat.set(None);
    });
    let afficher = move |_| {
        let Ok(annee_id) = annee.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'année scolaire.".into()));
            return;
        };
        let v = valeur.get_untracked();
        if v.is_empty() {
            erreur.set(Some(
                "Choisissez la classe, le groupe ou le critère.".into(),
            ));
            return;
        }
        let id = Uuid::parse_str(&v).ok();
        let mut f = ListeFiltreDto {
            annee_id,
            affichage: trame.get_untracked() == "affichage",
            ..Default::default()
        };
        match filtre_type.get_untracked().as_str() {
            "classe" => f.classe_id = id,
            "groupe" => f.groupe_id = id,
            "cours" => f.cours_id = id,
            "offre" => f.offre_id = id,
            _ => f.regime = Some(v),
        }
        leptos::task::spawn_local(async move {
            match session::client().liste_eleves(&f).await {
                Ok(l) => {
                    erreur.set(None);
                    resultat.set(Some(l));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="hr-listes">
            <h2 id="hr-listes" class="vs-section-titre">"Listes d'élèves"</h2>
            <div class="ra-formulaire">
                <Selection id="li-type" libelle="Liste par" valeur=filtre_type options=vec![
                    ("classe".into(), "Classe".into()), ("groupe".into(), "Groupe".into()), ("cours".into(), "Cours".into()),
                    ("offre".into(), "Langue ou option".into()), ("regime".into(), "Régime".into()),
                ]/>
                {move || choix.get().map(|r| match r {
                    Ok(l) => {
                        let options: Vec<(String, String)> =
                            std::iter::once((String::new(), "Choisir…".to_string())).chain(l).collect();
                        view! { <Selection id="li-valeur" libelle="Choix" valeur=valeur options=options/> }.into_any()
                    }
                    Err(e) => view! { <p role="alert">{message_echec(e)}</p> }.into_any(),
                })}
                <Selection id="li-trame" libelle="Présentation" valeur=trame options=vec![
                    ("simple".into(), "Liste simple".into()), ("emargement".into(), "Feuille d'émargement".into()),
                    ("etiquettes".into(), "Étiquettes".into()), ("affichage".into(), "Affichage de rentrée".into()),
                ]/>
                <Bouton on_click=Callback::new(afficher)>"Afficher la liste"</Bouton>
            </div>
            {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            {move || resultat.get().map(|l| {
                let n = l.len();
                let trame = trame.get();
                let fichier = crate::modules::frm::resultats::adresse_donnees_csv(&csv(&l));
                view! {
                    <p class="texte-attenue" role="status">{format!("{n} élève(s).")}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(|_| imprimer())>"Imprimer"</Bouton>
                    {(trame != "affichage").then(|| view! { <a href=fichier download="liste-eleves.csv">"Télécharger (CSV)"</a> })}
                    {if trame == "etiquettes" {
                        view! {
                            <ul class="ra-cartes">
                                {l.into_iter().map(|e| view! {
                                    <li class="ra-carte"><strong>{e.nom} " " {e.prenom}</strong><br/>{e.classe}</li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    } else {
                        let signature = trame == "emargement";
                        let detail = trame == "simple";
                        view! {
                            <div class="ra-tableau-conteneur">
                                <table class="ra-tableau">
                                    <caption class="ui-sr">"Liste des élèves"</caption>
                                    <thead><tr>
                                        <th scope="col">"Nom"</th><th scope="col">"Prénom"</th><th scope="col">"Classe"</th>
                                        {detail.then(|| view! { <th scope="col">"Régime"</th><th scope="col">"Langues et options"</th> })}
                                        {signature.then(|| view! { <th scope="col">"Signature"</th> })}
                                    </tr></thead>
                                    <tbody>
                                        {l.into_iter().map(|e| view! {
                                            <tr>
                                                <td>{e.nom}</td><td>{e.prenom}</td><td>{e.classe}</td>
                                                {detail.then(|| view! { <td>{e.regime}</td><td>{e.enseignements}</td> })}
                                                {signature.then(|| view! { <td>"\u{a0}"</td> })}
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        }.into_any()
                    }}
                }
            })}
        </section>
    }
}
