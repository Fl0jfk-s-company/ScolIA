//! STR-99 (combinaisons de choix, barrettes) et STR-98 (scénarios de structure prévisionnelle).
//! Le serveur calcule tout ; rien ici ne modifie la structure réelle.

use ent_types::structure_previsions::{
    CombinaisonsDemandeDto, CombinaisonsDto, ContenuScenarioDto, ScenarioDto, ScenarioSaisieDto,
    ScenariosDto,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::{afficher_heures, lire_heures};
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Phrase de tête du tableau des combinaisons.
pub fn phrase_bloques(c: &CombinaisonsDto) -> String {
    match (c.combinaisons.len(), c.eleves_bloques) {
        (0, _) => "Aucun choix d'élève enregistré pour cette année.".to_string(),
        (_, 0) => {
            "Toutes les combinaisons choisies sont compatibles avec les barrettes.".to_string()
        }
        (_, 1) => "1 élève ne peut pas suivre tous ses choix avec ces barrettes.".to_string(),
        (_, n) => format!("{n} élèves ne peuvent pas suivre tous leurs choix avec ces barrettes."),
    }
}

#[component]
pub(super) fn Combinaisons(annee: RwSignal<String>) -> impl IntoView {
    let modalite = RwSignal::new(String::new());
    let simulee = RwSignal::new(Vec::<Uuid>::new());
    let resultat = RwSignal::new(None::<CombinaisonsDto>);
    let erreur = RwSignal::new(None::<String>);
    // Une autre année rend le tableau caduc.
    Effect::new(move |_| {
        annee.track();
        resultat.set(None);
        simulee.set(Vec::new());
        erreur.set(None);
    });
    let voir = Callback::new(move |_| {
        let Ok(annee_id) = annee.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'année scolaire.".into()));
            return;
        };
        let m = modalite.get_untracked();
        let demande = CombinaisonsDemandeDto {
            annee_id,
            modalite: (!m.is_empty()).then_some(m),
            simulee: simulee.get_untracked(),
        };
        erreur.set(None);
        spawn_local(async move {
            match session::client().combinaisons_choix(&demande).await {
                Ok(r) => {
                    resultat.try_set(Some(r));
                }
                Err(e) => {
                    erreur.try_set(Some(message_echec(e)));
                }
            }
        });
    });
    view! {
        <section class="ra-section" aria-labelledby="hr-comb">
            <h2 id="hr-comb" class="vs-section-titre">"Combinaisons de choix et barrettes"</h2>
            <Selection id="hr-comb-modalite" libelle="Choix étudiés" valeur=modalite options=vec![
                (String::new(), "Tous les choix".to_string()),
                ("specialite".to_string(), "Spécialités".to_string()),
                ("langue_1".to_string(), "Langue vivante 1".to_string()),
                ("langue_2".to_string(), "Langue vivante 2".to_string()),
                ("option_facultative".to_string(), "Options facultatives".to_string()),
                ("option_obligatoire".to_string(), "Options obligatoires".to_string()),
            ]/>
            {move || resultat.get().filter(|r| !r.offres.is_empty()).map(|r| view! {
                <fieldset>
                    <legend>"Essayer une barrette : les enseignements cochés auraient lieu au même moment"</legend>
                    {r.offres.into_iter().map(|o| {
                        let id = o.id;
                        view! {
                            <label class="ra-case">
                                <input type="checkbox"
                                    prop:checked=move || simulee.with(|s| s.contains(&id))
                                    on:change=move |_| simulee.update(|s| match s.iter().position(|x| *x == id) {
                                        Some(i) => { s.remove(i); }
                                        None => s.push(id),
                                    })/>
                                {o.libelle}
                            </label>
                        }
                    }).collect_view()}
                </fieldset>
            })}
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire on_click=voir>"Voir les combinaisons"</Bouton>
            </div>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || resultat.get().map(|r| {
                let niveau = if r.eleves_bloques > 0 { Niveau::Avertissement } else { Niveau::Info };
                let titre = phrase_bloques(&r);
                view! {
                    <Alerte niveau=niveau titre=titre/>
                    {(!r.combinaisons.is_empty()).then(|| view! {
                        <div class="ra-tableau-conteneur"><table class="ra-tableau">
                            <caption class="ui-sr">"Combinaisons de choix, effectifs et élèves bloqués"</caption>
                            <thead><tr>
                                <th scope="col">"Enseignements"</th><th scope="col">"Élèves"</th><th scope="col">"Barrettes"</th>
                            </tr></thead>
                            <tbody>
                                {r.combinaisons.into_iter().map(|c| view! {
                                    <tr>
                                        <td>{c.enseignements.join(", ")}</td>
                                        <td>{c.effectif}</td>
                                        <td>{if c.bloquee {
                                            format!("Bloquée : {}", c.eleves.join(", "))
                                        } else {
                                            "Compatible".to_string()
                                        }}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table></div>
                    })}
                }
            })}
        </section>
    }
}

#[component]
pub(super) fn Scenarios(annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.get();
        let id = annee.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => Some(session::client().scenarios_structure(id).await),
                None => None,
            }
        }
    });
    let en_cours = RwSignal::new(None::<ScenarioDto>);
    Effect::new(move |_| {
        annee.track();
        en_cours.set(None);
    });
    view! {
        <section class="ra-section" aria-labelledby="hr-sc">
            <h2 id="hr-sc" class="vs-section-titre">"Scénarios pour la structure"</h2>
            <p class="texte-attenue">"Un scénario sert à comparer des besoins en heures. Il ne modifie ni les classes ni les cours."</p>
            {move || match donnees.get().flatten() {
                None => view! { <Squelette lignes=3 libelle="Chargement des scénarios…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! {
                    <Comparaison d=d.clone() en_cours=en_cours version=version ecriture=ecriture/>
                    {move || view! {
                        <Saisie d=d.clone() depart=en_cours.get() annee=annee en_cours=en_cours version=version ecriture=ecriture/>
                    }}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Comparaison(
    d: ScenariosDto,
    en_cours: RwSignal<Option<ScenarioDto>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let presente_le = RwSignal::new(String::new());
    let pdf = RwSignal::new(None::<(String, String)>);
    let seance = RwSignal::new(String::new());
    let seances = LocalResource::new(|| async { session::client().seances().await });
    let dotation = d.dotation;
    let synthese = format!(
        "Structure actuelle : {} h de besoins pour {} h de dotation.",
        afficher_heures(d.besoin_actuel),
        afficher_heures(dotation),
    );
    if d.scenarios.is_empty() {
        return view! { <p>{synthese}</p> <p>"Aucun scénario enregistré."</p> }.into_any();
    }
    view! {
        <p>{synthese}</p>
        <ChampTexte id="hr-sc-presente" libelle="Date de présentation aux instances (au moment de retenir)" valeur=presente_le genre="date"/>
        {move || match seances.get() {
            Some(Ok(l)) => {
                let mut o = vec![(String::new(), "Aucune".to_string())];
                o.extend(l.into_iter().filter(|s| s.etat == "preparation" || s.etat == "convoquee").map(|s| {
                    (s.id.to_string(), format!("{} du {}", s.instance_libelle, s.date_seance.format("%d/%m/%Y")))
                }));
                view! { <Selection id="hr-sc-seance" libelle="Séance d'instance (pour l'ordre du jour)" valeur=seance options=o/> }.into_any()
            }
            _ => ().into_any(),
        }}
        {move || pdf.get().map(|(href, nom)| view! {
            <p><a class="ui-btn ui-btn--primaire" href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a></p>
        })}
        <div class="ra-tableau-conteneur"><table class="ra-tableau">
            <caption class="ui-sr">"Comparaison des scénarios : besoins en heures et écart à la dotation"</caption>
            <thead><tr>
                <th scope="col">"Scénario"</th><th scope="col">"Besoins"</th><th scope="col">"Écart à la dotation"</th>
                <th scope="col">"Retenu"</th><th scope="col">"Actions"</th>
            </tr></thead>
            <tbody>
                {d.scenarios.into_iter().map(|s| {
                    let id = s.id;
                    let retenu = s.retenu;
                    let mention = match (s.retenu, s.presente_le) {
                        (true, Some(j)) => format!("Oui, présenté le {}", j.format("%d/%m/%Y")),
                        (true, None) => "Oui".to_string(),
                        _ => "Non".to_string(),
                    };
                    let modifie = s.clone();
                    view! {
                        <tr>
                            <td>{s.libelle}</td>
                            <td>{format!("{} h", afficher_heures(s.besoin))}</td>
                            <td>{format!("{} h", afficher_heures(s.ecart))}</td>
                            <td>{mention}</td>
                            <td>
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    en_cours.set(Some(modifie.clone()));
                                })>"Modifier"</Bouton>
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    spawn_local(async move {
                                        match session::client().presentation_scenario(id).await {
                                            Ok(f) => {
                                                pdf.try_set(Some((format!("data:application/pdf;base64,{}", f.pdf_base64), f.nom)));
                                            }
                                            Err(e) => {
                                                ecriture.erreur.try_set(Some(message_echec(e)));
                                            }
                                        }
                                    });
                                })>"Trame PDF"</Bouton>
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    let Ok(s) = seance.get_untracked().parse::<Uuid>() else {
                                        ecriture.erreur.set(Some("Choisissez la séance.".to_string()));
                                        return;
                                    };
                                    ecriture.lancer(async move {
                                        session::client().inscrire_scenario(id, s).await?;
                                        Ok("Inscrit à l'ordre du jour.".to_string())
                                    });
                                })>"Inscrire à la séance"</Bouton>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        let jour = presente_le.get_untracked().parse().ok();
                                        ecriture.lancer(async move {
                                            session::client().retenir_scenario(id, jour).await?;
                                            version.try_update(|v| *v += 1);
                                            Ok("Scénario retenu.".to_string())
                                        });
                                    })>"Retenir"</Bouton>
                                {(!retenu).then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().supprimer_scenario(id).await?;
                                            version.try_update(|v| *v += 1);
                                            Ok("Scénario supprimé.".to_string())
                                        });
                                    })>"Supprimer"</Bouton>
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table></div>
    }
    .into_any()
}

/// Champ vide : la valeur actuelle est gardée. `None` : saisie illisible.
pub fn lire_nombre(s: &str) -> Option<Option<u16>> {
    let s = s.trim();
    if s.is_empty() {
        return Some(None);
    }
    s.parse().ok().map(Some)
}

/// Niveau saisi : identifiant, libellé, nombre actuel de classes, champ.
type ChampNiveau = (Uuid, String, u16, RwSignal<String>);
/// Offre saisie : identifiant, libellé, en classe entière, champs du nombre et du dédoublement.
type ChampOffre = (Uuid, String, bool, RwSignal<String>, RwSignal<String>);

#[component]
fn Saisie(
    d: ScenariosDto,
    depart: Option<ScenarioDto>,
    annee: RwSignal<String>,
    en_cours: RwSignal<Option<ScenarioDto>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = depart.as_ref().map(|s| s.id);
    let contenu = depart
        .as_ref()
        .map(|s| s.contenu.clone())
        .unwrap_or_default();
    let libelle = RwSignal::new(
        depart
            .as_ref()
            .map(|s| s.libelle.clone())
            .unwrap_or_default(),
    );
    let niveaux: Vec<ChampNiveau> = d
        .niveaux
        .into_iter()
        .map(|n| {
            let v = contenu
                .classes
                .get(&n.id)
                .map(u16::to_string)
                .unwrap_or_default();
            (n.id, n.libelle, n.classes, RwSignal::new(v))
        })
        .collect();
    let offres: Vec<ChampOffre> = d
        .offres
        .into_iter()
        .map(|o| {
            let n = contenu
                .structures
                .get(&o.id)
                .map(u16::to_string)
                .unwrap_or_default();
            let h = contenu
                .dedoublements
                .get(&o.id)
                .map(|h| afficher_heures(*h))
                .unwrap_or_default();
            (
                o.id,
                o.libelle,
                o.en_classe,
                RwSignal::new(n),
                RwSignal::new(h),
            )
        })
        .collect();
    let saisie_niveaux: Vec<(Uuid, RwSignal<String>)> =
        niveaux.iter().map(|n| (n.0, n.3)).collect();
    let saisie_offres: Vec<(Uuid, RwSignal<String>, RwSignal<String>)> =
        offres.iter().map(|o| (o.0, o.3, o.4)).collect();
    let enregistrer = Callback::new(move |_| {
        let Ok(annee_id) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        let mut c = ContenuScenarioDto::default();
        let mut lisible = true;
        for (n, v) in &saisie_niveaux {
            match lire_nombre(&v.get_untracked()) {
                Some(Some(x)) => {
                    c.classes.insert(*n, x);
                }
                Some(None) => {}
                None => lisible = false,
            }
        }
        for (o, n, h) in &saisie_offres {
            match lire_nombre(&n.get_untracked()) {
                Some(Some(x)) => {
                    c.structures.insert(*o, x);
                }
                Some(None) => {}
                None => lisible = false,
            }
            let h = h.get_untracked();
            if !h.trim().is_empty() {
                match lire_heures(&h) {
                    Some(x) => {
                        c.dedoublements.insert(*o, x);
                    }
                    None => lisible = false,
                }
            }
        }
        let nom = libelle.get_untracked();
        if !lisible || nom.trim().is_empty() {
            ecriture.erreur.set(Some(
                "Donnez un nom au scénario et saisissez des nombres positifs.".to_string(),
            ));
            return;
        }
        let saisie = ScenarioSaisieDto {
            annee_id,
            libelle: nom,
            contenu: c,
        };
        ecriture.lancer(async move {
            session::client().enregistrer_scenario(id, &saisie).await?;
            en_cours.try_set(None);
            version.try_update(|v| *v += 1);
            Ok("Scénario enregistré.".to_string())
        });
    });
    let titre = if id.is_some() {
        "Modifier le scénario"
    } else {
        "Nouveau scénario"
    };
    view! {
        <details class="stl-ajout" open=id.is_some()>
            <summary>{titre}</summary>
            <ChampTexte id="hr-sc-libelle" libelle="Nom du scénario" valeur=libelle/>
            <p class="texte-attenue">"Laissez un champ vide pour garder la situation actuelle."</p>
            {niveaux.into_iter().map(|(nid, nom, actuel, v)| view! {
                <ChampTexte id=format!("hr-sc-n-{nid}") libelle=format!("{nom} : nombre de classes (aujourd'hui {actuel})") valeur=v genre="number"/>
            }).collect_view()}
            {offres.into_iter().map(|(oid, nom, en_classe, n, h)| {
                let quoi = if en_classe { "classes" } else { "groupes" };
                view! {
                    <ChampTexte id=format!("hr-sc-o-{oid}") libelle=format!("{nom} : nombre de {quoi}") valeur=n genre="number"/>
                    <ChampTexte id=format!("hr-sc-d-{oid}") libelle=format!("{nom} : heures dédoublées") valeur=h/>
                }
            }).collect_view()}
            <div class="ra-actions">
                <Bouton on_click=enregistrer en_cours=ecriture.en_cours>"Enregistrer le scénario"</Bouton>
                {id.is_some().then(|| view! {
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| en_cours.set(None))>"Abandonner"</Bouton>
                })}
            </div>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_des_nombres_et_phrase_des_blocages() {
        assert_eq!(lire_nombre(""), Some(None));
        assert_eq!(lire_nombre(" 4 "), Some(Some(4)));
        assert_eq!(lire_nombre("-1"), None);
        let mut c = CombinaisonsDto::default();
        assert!(phrase_bloques(&c).starts_with("Aucun choix"));
        c.combinaisons
            .push(ent_types::structure_previsions::CombinaisonDto {
                enseignements: vec![],
                effectif: 2,
                bloquee: true,
                eleves: vec![],
            });
        c.eleves_bloques = 2;
        assert!(phrase_bloques(&c).starts_with("2 élèves"));
    }
}
