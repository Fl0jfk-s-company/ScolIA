//! Heures de l'année (socle 5, lots S10 et S11) : `/web/referentiel/heures`. Maquette horaire par enseignement et
//! niveau, dotation reçue, écart entre les deux, heures réellement posées, et exports CSV de la structure.
//! Les calculs sont faits par le serveur.

mod listes;
mod previsions;
mod reprise;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_api::{MaquetteSaisie, TableauHeures};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::referentiel_admin::{peut_gerer, EnTeteReferentiel};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE: &str = "/web/referentiel/heures";

/// « 3,5 » ou « 3.5 » ; vide = zéro. `None` : saisie illisible ou négative.
pub fn lire_heures(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() {
        return Some(0.0);
    }
    s.parse::<f64>().ok().filter(|h| h.is_finite() && *h >= 0.0)
}

/// « 3 h 30 » s'écrit « 3,5 » : deux décimales au plus, virgule française.
pub fn afficher_heures(h: f64) -> String {
    let t = format!("{h:.2}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    t.replace('.', ",")
}

/// Phrase de l'écart entre la dotation et les besoins de la maquette.
pub fn phrase_ecart(ecart: f64) -> String {
    if ecart < -0.005 {
        format!(
            "Il manque {} h par semaine pour couvrir la maquette.",
            afficher_heures(-ecart)
        )
    } else if ecart > 0.005 {
        format!(
            "La dotation dépasse les besoins de {} h par semaine.",
            afficher_heures(ecart)
        )
    } else {
        "La dotation couvre exactement les besoins de la maquette.".to_string()
    }
}

fn libelle_nature(n: &str) -> &'static str {
    match n {
        "heures_poste" => "Heures-poste",
        "heures_supplementaires" => "Heures supplémentaires",
        _ => "Autre",
    }
}

#[component]
pub fn PageHeuresStructure() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Heures et exports"/>
        <EnTeteReferentiel
            titre="Heures de l'année"
            sous_titre="Maquette horaire, dotation reçue, écart, et exports de la structure."
            courant=ADRESSE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée."/>
            }.into_any(),
            Some(Ok(l)) => view! { <Contenu annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let annee = RwSignal::new(
        annees
            .iter()
            .find(|a| a.courante)
            .or_else(|| annees.first())
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let options: Vec<(String, String)> = annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let tableau = LocalResource::new(move || {
        version.get();
        let id = annee.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => Some(session::client().tableau_heures(id).await),
                None => None,
            }
        }
    });
    let gerer = peut_gerer();
    let direction = crate::noyau::coquille::use_droits_moteur();
    view! {
        <Selection id="hr-annee" libelle="Année scolaire" valeur=annee options=options/>
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get().flatten() {
            None => view! { <Squelette lignes=4 libelle="Chargement des heures…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/>
            }.into_any(),
            Some(Ok(t)) => view! { <Tableau t=t gerer=gerer ecriture=ecriture/> }.into_any(),
        }}
        {move || gerer.get().then(|| view! { <Saisies annee=annee ecriture=ecriture/> })}
        {move || gerer.get().then(|| view! { <listes::Listes annee=annee/> <reprise::RepriseDatee annee=annee/> })}
        {move || gerer.get().then(|| view! { <previsions::Combinaisons annee=annee/> })}
        {move || direction.with(|d| d.a("structure.scenarios")).then(|| view! { <previsions::Scenarios annee=annee ecriture=ecriture/> })}
        <Exports annee=annee/>
    }
}

#[component]
fn Tableau(t: TableauHeures, gerer: Signal<bool>, ecriture: Ecriture) -> impl IntoView {
    let niveau = if t.ecart < -0.005 {
        Niveau::Avertissement
    } else {
        Niveau::Info
    };
    let synthese = format!(
        "Besoins de la maquette : {} h. Dotation : {} h. {} Heures des cours déjà posés : {} h{}.",
        afficher_heures(t.besoin_total),
        afficher_heures(t.dotation_totale),
        phrase_ecart(t.ecart),
        afficher_heures(t.heures_cours),
        if t.cours_sans_heures > 0 {
            format!(" ({} cours sans nombre d'heures)", t.cours_sans_heures)
        } else {
            String::new()
        },
    );
    view! {
        <Alerte niveau=niveau titre=synthese/>
        <section class="ra-section" aria-labelledby="hr-t-maquette">
            <h2 id="hr-t-maquette" class="vs-section-titre">"Maquette horaire"</h2>
            {if t.maquette.is_empty() {
                view! { <EtatVide titre="Aucune ligne" message="Ajoutez un enseignement et ses heures par élève ci-dessous."/> }.into_any()
            } else {
                view! {
                    <div class="ra-tableau-conteneur"><table class="ra-tableau">
                        <caption class="ui-sr">"Maquette horaire : heures et besoin par enseignement et par niveau"</caption>
                        <thead><tr>
                            <th scope="col">"Enseignement"</th><th scope="col">"Niveau"</th><th scope="col">"Heures par élève"</th>
                            <th scope="col">"Dédoublement"</th><th scope="col">"Classes ou groupes"</th><th scope="col">"Besoin"</th><th scope="col">"Action"</th>
                        </tr></thead>
                        <tbody>
                            {t.maquette.into_iter().map(|l| {
                                let id = l.id;
                                view! {
                                    <tr>
                                        <td>{l.offre}</td>
                                        <td>{l.niveau.unwrap_or_else(|| "Tous".to_string())}</td>
                                        <td>{afficher_heures(l.heures_eleve)}</td>
                                        <td>{afficher_heures(l.heures_dedoublement)}</td>
                                        <td>{l.structures}</td>
                                        <td>{afficher_heures(l.besoin)}</td>
                                        <td>{move || gerer.get().then(|| view! {
                                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().retirer_maquette(id).await?;
                                                    Ok("Ligne retirée.".to_string())
                                                });
                                            })>"Retirer"</Bouton>
                                        })}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }}
        </section>
        <section class="ra-section" aria-labelledby="hr-t-dotation">
            <h2 id="hr-t-dotation" class="vs-section-titre">"Dotation reçue"</h2>
            {if t.dotation.is_empty() {
                view! { <EtatVide titre="Aucune dotation" message="Saisissez les heures notifiées par le rectorat ou l'organisme de gestion."/> }.into_any()
            } else {
                view! {
                    <ul>
                        {t.dotation.into_iter().map(|d| {
                            let id = d.id;
                            view! {
                                <li>
                                    {format!(
                                        "{} : {} h{}",
                                        libelle_nature(&d.nature),
                                        afficher_heures(d.heures),
                                        d.source.map(|s| format!(" ({s})")).unwrap_or_default(),
                                    )}
                                    {move || gerer.get().then(|| view! {
                                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().annuler_dotation(id).await?;
                                                Ok("Dotation annulée.".to_string())
                                            });
                                        })>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Saisies(annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let offres = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move { session::client().offres_structure(id).await }
    });
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    let (offre, niveau, heures, dedoublement) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (nature, dotation, source) = (
        RwSignal::new("heures_poste".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let ajouter_maquette = Callback::new(move |_| {
        let (Ok(annee_id), Ok(offre_id)) = (
            annee.get_untracked().parse::<Uuid>(),
            offre.get_untracked().parse::<Uuid>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'enseignement.".to_string()));
            return;
        };
        let (Some(h), Some(d)) = (
            lire_heures(&heures.get_untracked()).filter(|h| *h > 0.0),
            lire_heures(&dedoublement.get_untracked()),
        ) else {
            ecriture.erreur.set(Some(
                "Indiquez les heures par élève (par exemple 3,5).".to_string(),
            ));
            return;
        };
        let saisie = MaquetteSaisie {
            annee_id,
            offre_id,
            niveau_id: niveau.get_untracked().parse().ok(),
            heures_eleve: h,
            heures_dedoublement: d,
        };
        ecriture.lancer(async move {
            session::client().definir_maquette(&saisie).await?;
            Ok("Ligne de maquette enregistrée.".to_string())
        });
    });
    let ajouter_dotation = Callback::new(move |_| {
        let (Ok(annee_id), Some(h)) = (
            annee.get_untracked().parse::<Uuid>(),
            lire_heures(&dotation.get_untracked()).filter(|h| *h > 0.0),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez le nombre d'heures.".to_string()));
            return;
        };
        let n = nature.get_untracked();
        let s = source.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .ajouter_dotation(annee_id, &n, h, Some(s.trim()).filter(|s| !s.is_empty()))
                .await?;
            Ok("Dotation enregistrée.".to_string())
        });
    });
    view! {
        <section class="ra-section" aria-labelledby="hr-ajout">
            <h2 id="hr-ajout" class="vs-section-titre">"Ajouter"</h2>
            {move || match offres.get() {
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisir un enseignement…".to_string())];
                    o.extend(l.into_iter().map(|x| (x.id.to_string(), x.libelle)));
                    view! { <Selection id="hr-offre" libelle="Enseignement" valeur=offre options=o/> }.into_any()
                }
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| offres.refetch())/>
                }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des enseignements…"/> }.into_any(),
            }}
            {move || match niveaux.get() {
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Tous les niveaux".to_string())];
                    o.extend(l.into_iter().map(|x| (x.id.to_string(), x.libelle)));
                    view! { <Selection id="hr-niveau" libelle="Niveau" valeur=niveau options=o/> }.into_any()
                }
                _ => ().into_any(),
            }}
            <ChampTexte id="hr-heures" libelle="Heures par élève et par semaine" valeur=heures/>
            <ChampTexte id="hr-dedoublement" libelle="Heures de dédoublement (facultatif)" valeur=dedoublement/>
            <div class="ra-actions">
                <Bouton on_click=ajouter_maquette en_cours=ecriture.en_cours>"Enregistrer la ligne de maquette"</Bouton>
            </div>
            <Selection id="hr-nature" libelle="Nature de la dotation" valeur=nature options=vec![
                ("heures_poste".to_string(), "Heures-poste".to_string()),
                ("heures_supplementaires".to_string(), "Heures supplémentaires".to_string()),
                ("autre".to_string(), "Autre".to_string()),
            ]/>
            <ChampTexte id="hr-dotation" libelle="Heures par semaine" valeur=dotation/>
            <ChampTexte id="hr-source" libelle="Origine (facultatif)" valeur=source/>
            <div class="ra-actions">
                <Bouton on_click=ajouter_dotation en_cours=ecriture.en_cours>"Enregistrer la dotation"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Exports(annee: RwSignal<String>) -> impl IntoView {
    let pret = RwSignal::new(None::<(String, String)>);
    let erreur = RwSignal::new(None::<String>);
    let preparer = move |quoi: &'static str| {
        let Ok(id) = annee.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'année scolaire.".into()));
            return;
        };
        erreur.set(None);
        pret.set(None);
        leptos::task::spawn_local(async move {
            match session::client().exporter_structure(id, quoi).await {
                Ok(e) => pret.set(Some((
                    crate::modules::frm::resultats::adresse_donnees_csv(&e.contenu),
                    e.nom,
                ))),
                Err(e) => erreur.set(Some(e.to_string())),
            }
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="hr-exports">
            <h2 id="hr-exports" class="vs-section-titre">"Exporter la structure (CSV)"</h2>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| preparer("classes"))>"Classes et effectifs"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| preparer("groupes"))>"Groupes et effectifs"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| preparer("cours"))>"Cours et heures"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| preparer("salles"))>"Salles"</Bouton>
            </div>
            {move || pret.get().map(|(href, nom)| view! {
                <p><a class="ui-btn ui-btn--primaire" href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a></p>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heures_a_la_francaise() {
        assert_eq!(lire_heures("3,5"), Some(3.5));
        assert_eq!(lire_heures(""), Some(0.0));
        assert_eq!(lire_heures("-1"), None);
        assert_eq!(afficher_heures(4.0), "4");
        assert_eq!(afficher_heures(3.5), "3,5");
        assert!(phrase_ecart(-2.0).starts_with("Il manque 2 h"));
    }
}
