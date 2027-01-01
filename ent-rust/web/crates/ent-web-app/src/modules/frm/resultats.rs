//! Résultats des formulaires (socle 18, lots FO4 et FO6) : agrégats par question, ventilation par classe ou niveau, suivi par
//! cible, export CSV, publication aux répondants ; participation à un sondage anonyme.
//!
//! L'écran n'ajoute aucune règle : seuil d'anonymat, masquage des cellules, droits (auteur, co-auteur, `formulaires.gerer`),
//! destinataire d'un formulaire confidentiel, colonnes C2 et neutralisation des formules sont décidés par le serveur.

use std::collections::{HashMap, HashSet};

use ent_types::frm::{ReponseAnonymeBody, ResultatQuestionFrm, ResultatsFrm};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{questions_visibles, valeur_depuis_saisie, SaisieReponse};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

/// Part d'un nombre dans un total, en pourcentage entier (0 si le total est nul).
pub fn pourcentage(nombre: i64, total: i64) -> i64 {
    if total <= 0 {
        0
    } else {
        (nombre * 100 + total / 2) / total
    }
}

/// Texte d'une cellule : le nombre, ou « moins de 5 » quand le serveur l'a masquée.
pub fn libelle_cellule(nombre: Option<i64>, seuil: Option<i64>) -> String {
    match nombre {
        Some(n) => n.to_string(),
        None => format!("moins de {}", seuil.unwrap_or(5)),
    }
}

/// Adresse « data: » d'un contenu CSV, encodée en pourcentage (aucun script, téléchargement par le navigateur).
pub fn adresse_donnees_csv(contenu: &str) -> String {
    let mut s = String::from("data:text/csv;charset=utf-8,%EF%BB%BF");
    for o in contenu.bytes() {
        if o.is_ascii_alphanumeric() || matches!(o, b'-' | b'_' | b'.' | b'~') {
            s.push(o as char);
        } else {
            s.push_str(&format!("%{o:02X}"));
        }
    }
    s
}

fn identifiant(params: Memo<Option<Uuid>>) -> Option<Uuid> {
    params.get()
}

#[component]
pub fn PageFrmResultats() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|p| p.get("id").and_then(|i| i.parse::<Uuid>().ok())));
    let resultats = LocalResource::new(move || {
        let i = id.get();
        async move {
            match i {
                Some(i) => session::client().frm_resultats(i).await,
                None => Err(ApiError::Introuvable("formulaire invalide".into())),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| resultats.refetch()));
    view! {
        <Title text="Résultats d'un formulaire"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <a href=navigation::FORMULAIRES_FRM>"Formulaires"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Résultats"</span>
        </nav>
        <RetourEcriture ecriture=ecriture/>
        {move || match (resultats.get(), identifiant(id)) {
            (None, _) => view! { <Squelette lignes=4 libelle="Chargement des résultats…"/> }.into_any(),
            (Some(Err(e)), _) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/>
            }
            .into_any(),
            (Some(Ok(r)), Some(i)) => view! { <Resultats r=r id=i ecriture=ecriture/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Resultats(r: ResultatsFrm, id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let anonyme = r.confidentialite == "anonyme";
    let seuil = r.seuil;
    let clos = r.statut == "clos";
    let publies = r.resultats_publies;
    let confidentiel = r.confidentialite == "confidentiel";
    let repondants = r.repondants;
    let cibles = r.cibles;
    let questions = r.questions.clone();
    let export = RwSignal::new(None::<String>);
    let erreur_export = RwSignal::new(None::<String>);
    view! {
        <EnTetePage
            surtitre="Résultats".to_string()
            titre=r.titre.clone()
            sous_titre=match repondants {
                Some(n) => format!("{n} répondant{} sur {cibles} destinataire{}", if n > 1 { "s" } else { "" }, if cibles > 1 { "s" } else { "" }),
                None => format!("Moins de {} répondants : aucun résultat n'est affiché.", seuil.unwrap_or(5)),
            }
        >
            <Badge
                libelle=if anonyme { "Sondage anonyme" } else if confidentiel { "Confidentiel" } else { "Nominatif" }
                ton=if anonyme { TonEtat::Info } else { TonEtat::Neutre }
            />
        </EnTetePage>
        {anonyme.then(|| view! {
            <Alerte niveau=Niveau::Info
                titre="Sondage anonyme : ni le nom, ni la classe d'un répondant ne sont conservés avec sa réponse. Les petits effectifs sont masqués. Une panne brutale du serveur peut faire perdre des réponses envoyées juste avant.".to_string()/>
        })}
        <section class="ra-section" aria-labelledby="frm-res-actions">
            <h2 id="frm-res-actions" class="vs-section-titre">"Actions"</h2>
            <div class="jvs-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    erreur_export.set(None);
                    leptos::task::spawn_local(async move {
                        match session::client().frm_exporter(id).await {
                            Ok(e) => export.set(Some(adresse_donnees_csv(&e.contenu))),
                            Err(e) => erreur_export.set(Some(e.to_string())),
                        }
                    });
                })>"Préparer l'export CSV"</Bouton>
                {move || export.get().map(|href| view! {
                    <a class="ui-btn ui-btn--primaire" href=href download="resultats.csv">"Télécharger le CSV"</a>
                })}
                {(!confidentiel && clos).then(|| {
                    let publier = !publies;
                    view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().frm_publier_resultats(id, publier).await?;
                                Ok(if publier { "Résultats publiés aux répondants." } else { "Publication retirée." }.to_string())
                            });
                        })>{if publies { "Retirer la publication" } else { "Publier les résultats aux répondants" }}</Bouton>
                    }
                })}
            </div>
            {move || erreur_export.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <p class="texte-attenue">"L'export est journalisé. Les colonnes sensibles sont exclues sauf pour la direction."</p>
        </section>
        <section class="ra-section" aria-labelledby="frm-res-questions">
            <h2 id="frm-res-questions" class="vs-section-titre">"Par question"</h2>
            {if questions.is_empty() {
                view! { <EtatVide titre="Aucune question" message="Ce formulaire n'a pas de question qui attend une réponse."/> }.into_any()
            } else {
                view! {
                    <div>
                        {questions.into_iter().map(|q| view! { <BlocQuestion q=q seuil=seuil id=id ventilable=!anonyme && !confidentiel/> }).collect_view()}
                    </div>
                }.into_any()
            }}
        </section>
        {(!anonyme).then(|| view! { <Suivi id=id/> })}
    }
}

#[component]
fn BlocQuestion(
    q: ResultatQuestionFrm,
    seuil: Option<i64>,
    id: Uuid,
    ventilable: bool,
) -> impl IntoView {
    let total = q.nb_reponses.unwrap_or(0);
    let a_choix = matches!(
        q.type_question.as_str(),
        "choix_unique" | "choix_multiple" | "liste" | "oui_non"
    );
    let qid = q.question_id;
    view! {
        <article class="jvs-ligne frm-resultat">
            <div>
                <h3>{q.libelle.clone()}</h3>
                {if q.masque {
                    view! { <p class="texte-attenue">{format!("Moins de {} réponses : masqué.", seuil.unwrap_or(5))}</p> }.into_any()
                } else {
                    view! {
                        <p class="texte-attenue">{format!("{total} réponse{}", if total > 1 { "s" } else { "" })}</p>
                        {q.moyenne.map(|m| view! { <p>{format!("Moyenne : {m:.2}")}</p> })}
                        <ul class="frm-barres">
                            {q.options.iter().map(|o| {
                                let part = o.nombre.map(|n| pourcentage(n, total)).unwrap_or(0);
                                view! {
                                    <li>
                                        <span>{o.libelle.clone()}</span>
                                        <progress max="100" value=part aria-label=format!("{} : {}", o.libelle, libelle_cellule(o.nombre, seuil))></progress>
                                        <span>{libelle_cellule(o.nombre, seuil)}</span>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {q.grille.iter().map(|l| view! {
                            <div>
                                <p><strong>{l.libelle.clone()}</strong></p>
                                <ul class="frm-barres">
                                    {l.options.iter().map(|o| view! {
                                        <li><span>{o.libelle.clone()}</span><span>{libelle_cellule(o.nombre, seuil)}</span></li>
                                    }).collect_view()}
                                </ul>
                            </div>
                        }).collect_view()}
                        {(!q.textes.is_empty()).then(|| view! {
                            <ul>{q.textes.iter().map(|t| view! { <li>{t.clone()}</li> }).collect_view()}</ul>
                        })}
                    }.into_any()
                }}
                {(ventilable && a_choix && !q.masque).then(|| view! { <Ventilation id=id question=qid/> })}
            </div>
        </article>
    }
}

#[component]
fn Ventilation(id: Uuid, question: Uuid) -> impl IntoView {
    let par = RwSignal::new(String::new());
    let vue = LocalResource::new(move || {
        let p = par.get();
        async move {
            if p.is_empty() {
                return Ok(None);
            }
            session::client()
                .frm_ventilation(id, question, &p)
                .await
                .map(Some)
        }
    });
    view! {
        <Selection
            id=format!("frm-vent-{question}")
            libelle="Ventiler par"
            valeur=par
            options=vec![
                (String::new(), "— Pas de ventilation —".to_string()),
                ("classe".to_string(), "Classe".to_string()),
                ("niveau".to_string(), "Niveau".to_string()),
            ]
        />
        {move || match vue.get() {
            None | Some(Ok(None)) => ().into_any(),
            Some(Err(e)) => view! { <p class="ui-champ__erreur" role="alert">{e.to_string()}</p> }.into_any(),
            Some(Ok(Some(v))) => view! {
                <table class="ui-table">
                    <caption class="sr-only">"Ventilation"</caption>
                    <thead><tr><th scope="col">"Groupe"</th><th scope="col">"Répondants"</th><th scope="col">"Choix"</th></tr></thead>
                    <tbody>
                        {v.cellules.into_iter().map(|c| view! {
                            <tr>
                                <td>{c.groupe.clone()}</td>
                                <td>{c.repondants}</td>
                                <td>{c.options.iter().filter(|o| o.nombre.unwrap_or(0) > 0)
                                    .map(|o| format!("{} : {}", o.libelle, libelle_cellule(o.nombre, None)))
                                    .collect::<Vec<_>>().join(" · ")}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}

#[component]
fn Suivi(id: Uuid) -> impl IntoView {
    let suivi = LocalResource::new(move || async move { session::client().frm_suivi(id).await });
    let seulement_manquants = RwSignal::new("tous".to_string());
    view! {
        <section class="ra-section" aria-labelledby="frm-suivi">
            <h2 id="frm-suivi" class="vs-section-titre">"Qui a répondu"</h2>
            {move || match suivi.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <p class="texte-attenue">{e.to_string()}</p> }.into_any(),
                Some(Ok(s)) => {
                    let nb = (s.repondus, s.cibles);
                    view! {
                        <p>{format!("{} réponse{} sur {} destinataire{}.", nb.0, if nb.0 > 1 { "s" } else { "" }, nb.1, if nb.1 > 1 { "s" } else { "" })}</p>
                        <Selection
                            id="frm-suivi-filtre"
                            libelle="Afficher"
                            valeur=seulement_manquants
                            options=vec![
                                ("tous".to_string(), "Tous les destinataires".to_string()),
                                ("manquants".to_string(), "Ceux qui n'ont pas répondu".to_string()),
                            ]
                        />
                        <table class="ui-table">
                            <caption class="sr-only">"Suivi des réponses"</caption>
                            <thead><tr><th scope="col">"Élève"</th><th scope="col">"Classe"</th><th scope="col">"État"</th><th scope="col">"Date"</th></tr></thead>
                            <tbody>
                                {move || {
                                    let filtre = seulement_manquants.get() == "manquants";
                                    s.lignes.iter().filter(|l| !filtre || !l.a_repondu).map(|l| view! {
                                        <tr>
                                            <td>{format!("{} {}", l.prenom, l.nom)}</td>
                                            <td>{l.classe.clone().unwrap_or_default()}</td>
                                            <td>{if l.a_repondu { "Répondu" } else { "Pas de réponse" }}</td>
                                            <td>{l.repondu_le.map(|d| d.to_string()).unwrap_or_default()}</td>
                                        </tr>
                                    }).collect_view()
                                }}
                            </tbody>
                        </table>
                    }.into_any()
                }
            }}
        </section>
    }
}

// ─── Participation à un sondage anonyme ──────────────────────────────────────────────────────────────

#[component]
pub fn PageFrmRepondreAnonyme() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|p| p.get("id").and_then(|i| i.parse::<Uuid>().ok())));
    let structure = LocalResource::new(move || {
        let i = id.get();
        async move {
            let i = i.ok_or_else(|| ApiError::Introuvable("sondage invalide".into()))?;
            // Le serveur lit la structure pour une cible dont je suis le répondant ; l'élève n'est pas enregistré avec la réponse.
            let liste = session::client().frm_a_repondre().await?;
            let eleve = liste
                .iter()
                .find(|a| a.formulaire_id == i && a.anonyme)
                .map(|a| a.eleve_id)
                .ok_or_else(|| ApiError::Introuvable("sondage introuvable".into()))?;
            session::client().frm_pour_repondre(i, eleve).await
        }
    });
    view! {
        <Title text="Participer à un sondage"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <a href=format!("{}/a-repondre", navigation::FORMULAIRES_FRM)>"Formulaires à traiter"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Sondage anonyme"</span>
        </nav>
        {move || match (structure.get(), id.get()) {
            (None, _) => view! { <Squelette lignes=4 libelle="Chargement du sondage…"/> }.into_any(),
            (Some(Err(e)), _) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| structure.refetch())/>
            }.into_any(),
            (Some(Ok(s)), Some(i)) => view! { <SaisieAnonyme s=s formulaire=i/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn SaisieAnonyme(s: ent_types::frm::FrmStructureDto, formulaire: Uuid) -> impl IntoView {
    let etat: RwSignal<HashMap<Uuid, SaisieReponse>> = RwSignal::new(HashMap::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let erreur = RwSignal::new(None::<String>);
    let fait = RwSignal::new(false);
    let s = StoredValue::new(s);
    let visibles = Memo::new(move |_| {
        let choix: HashMap<Uuid, HashSet<Uuid>> = etat.with(|m| {
            m.iter()
                .map(|(k, v)| (*k, v.options.iter().copied().collect()))
                .collect()
        });
        s.with_value(|s| questions_visibles(s, &choix))
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Alerte niveau=Niveau::Info
            titre="Sondage anonyme : votre réponse n'est pas reliée à votre nom. Vous ne pouvez participer qu'une fois. Un texte libre peut vous identifier : ne signez pas.".to_string()/>
        {move || fait.get().then(|| view! { <p role="status">"Merci, votre participation est enregistrée."</p> })}
        <Show when=move || !fait.get()>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let vis = visibles.get_untracked();
                let saisies = etat.get_untracked();
                let mut valeurs = Vec::new();
                let resultat: Result<(), String> = s.with_value(|s| {
                    for q in s.sections.iter().flat_map(|x| &x.questions) {
                        if !vis.contains(&q.id) { continue; }
                        let r = saisies.get(&q.id).cloned().unwrap_or_default();
                        if let Some(v) = valeur_depuis_saisie(q, &r)? { valeurs.push(v); }
                    }
                    Ok(())
                });
                match resultat {
                    Err(m) => erreur.set(Some(m)),
                    Ok(()) => {
                        erreur.set(None);
                        let body = ReponseAnonymeBody { valeurs };
                        ecriture.lancer(async move {
                            session::client().frm_repondre_anonyme(formulaire, &body).await?;
                            fait.set(true);
                            Ok("Participation enregistrée.".to_string())
                        });
                    }
                }
            }>
                {s.with_value(|s| s.sections.clone()).into_iter().map(|sec| view! {
                    <fieldset class="frm-section">
                        <legend>{sec.titre.clone()}</legend>
                        {sec.questions.into_iter().map(|q| {
                            let qid = q.id;
                            view! {
                                <Show when=move || visibles.with(|v| v.contains(&qid))>
                                    <super::reponse::Champ q=q.clone() etat=etat/>
                                </Show>
                            }
                        }).collect_view()}
                    </fieldset>
                }).collect_view()}
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Envoyer ma participation"</Bouton>
            </form>
        </Show>
    }
}

// ─── Résultats publiés (familles et élèves) ──────────────────────────────────────────────────────────

#[component]
pub fn PageFrmResultatsPublies() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().frm_resultats_a_lire().await });
    view! {
        <Title text="Résultats publiés"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Résultats publiés".to_string()
            sous_titre="Les résultats des sondages et formulaires auxquels vous avez été invité, quand l'établissement les publie.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien de publié" message="Aucun résultat n'a encore été publié."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|r| view! {
                        <li class="jvs-ligne">
                            <a href=format!("{}/{}/publies", navigation::FORMULAIRES_FRM, r.formulaire_id)><strong>{r.titre.clone()}</strong></a>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn PageFrmResultatsPublie() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|p| p.get("id").and_then(|i| i.parse::<Uuid>().ok())));
    let r = LocalResource::new(move || {
        let i = id.get();
        async move {
            match i {
                Some(i) => session::client().frm_resultats_publies(i).await,
                None => Err(ApiError::Introuvable("formulaire invalide".into())),
            }
        }
    });
    view! {
        <Title text="Résultats publiés"/>
        {move || match (r.get(), id.get()) {
            (None, _) => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            (Some(Ok(r)), Some(i)) => view! { <ResultatsPublies r=r id=i/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn ResultatsPublies(r: ResultatsFrm, id: Uuid) -> impl IntoView {
    let seuil = r.seuil;
    view! {
        <EnTetePage
            surtitre="Résultats publiés".to_string()
            titre=r.titre.clone()
            sous_titre=match r.repondants {
                Some(n) => format!("{n} répondants"),
                None => "Trop peu de répondants pour afficher les résultats.".to_string(),
            }
        />
        {r.questions.into_iter().map(|q| view! { <BlocQuestion q=q seuil=seuil id=id ventilable=false/> }).collect_view()}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pourcentages_arrondis() {
        assert_eq!(pourcentage(1, 3), 33);
        assert_eq!(pourcentage(2, 3), 67);
        assert_eq!(pourcentage(0, 0), 0);
        assert_eq!(pourcentage(5, 5), 100);
    }

    #[test]
    fn cellule_masquee_dite_en_clair() {
        assert_eq!(libelle_cellule(Some(7), Some(5)), "7");
        assert_eq!(libelle_cellule(None, Some(5)), "moins de 5");
    }

    #[test]
    fn adresse_csv_encodee() {
        let a = adresse_donnees_csv("a,b\r\n\"é\"");
        assert!(a.starts_with("data:text/csv;charset=utf-8,%EF%BB%BF"));
        assert!(a.ends_with("a%2Cb%0D%0A%22%C3%A9%22"));
        assert!(!a.contains(' ') && !a.contains('"'));
    }
}
