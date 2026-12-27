//! Gestes d'orientation : vœux et résultats d'affectation, admission, réorientation, consentements des anciens,
//! reconduction d'une année à l'autre et modification d'une activité. Le serveur juge chaque appel.

use chrono::NaiveDate;
use ent_web_api::{ActiviteOri, ApiError, ResultatEleveOri, VoeuEleveOri};
use ent_web_ui::{Bouton, ChampTexte, Confirmation, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::ChoixEleve;
use super::modele::instant_depuis_saisie;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn opt(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|x| !x.is_empty())
}

/// Une saisie incomplète se dit : un bouton ne reste jamais sans effet.
fn manque(ecriture: Ecriture, message: &str) {
    ecriture.erreur.set(Some(message.to_string()));
}

pub fn libelle_issue(i: &str) -> &'static str {
    match i {
        "affecte" => "Affecté",
        "liste_supplementaire" => "Liste supplémentaire",
        _ => "Non affecté",
    }
}

// ── Vœux et résultats ──

/// Côté équipe : on choisit l'élève, puis on agit sur son dossier d'affectation.
#[component]
pub fn AffectationDossier() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section class="fgc-section" aria-labelledby="ori-aff-dos">
            <h2 id="ori-aff-dos" class="vs-section-titre">"Vœux et résultats d'un élève"</h2>
            <ChoixEleve id="ori-aff-dos-eleve".to_string() choisi=choisi/>
            {move || choisi.get().map(|(e, _)| view! { <Affectation eleve=e famille=false/> })}
        </section>
    }
}

/// Vœux et résultats d'un élève, pour la famille (`famille`) ou pour l'équipe.
#[component]
pub fn Affectation(eleve: Uuid, famille: bool) -> impl IntoView {
    let voeux =
        LocalResource::new(move || async move { session::client().ori_voeux_eleve(eleve).await });
    // Hors campagne, ni vœu ni résultat : une phrase, pas une erreur ni des boutons sans effet.
    let hors_campagne = Memo::new(move |_| matches!(voeux.get(), Some(Err(ApiError::Conflit(_)))));
    view! {
        {move || if hors_campagne.get() {
            view! { <p class="texte-attenue">"Vœux d'affectation : aucune campagne n'est ouverte cette année."</p> }.into_any()
        } else {
            view! { <AffectationOuverte eleve=eleve famille=famille voeux=voeux/> }.into_any()
        }}
    }
}

#[component]
fn AffectationOuverte(
    eleve: Uuid,
    famille: bool,
    voeux: LocalResource<Result<Vec<VoeuEleveOri>, ApiError>>,
) -> impl IntoView {
    let resultats =
        LocalResource::new(
            move || async move { session::client().ori_resultats_eleve(eleve).await },
        );
    let formations = LocalResource::new(|| async { session::client().ori_formations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        voeux.refetch();
        resultats.refetch();
    }));
    let options = Signal::derive(move || {
        formations
            .get()
            .and_then(Result::ok)
            .map(|l| {
                std::iter::once((String::new(), "Choisir une formation".to_string()))
                    .chain(l.iter().filter(|f| !f.archive).map(|f| {
                        (
                            f.id.to_string(),
                            format!("{} — {}", f.libelle, f.etablissement_libelle),
                        )
                    }))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3 class="vs-sous-titre">"Vœux d'affectation"</h3>
        {move || match voeux.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des vœux…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| voeux.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun vœu saisi."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|v| view! { <Voeu v=v famille=famille ecriture=ecriture/> }).collect_view().into_any(),
        }}
        {move || {
            let o = options.get();
            (!o.is_empty()).then(|| view! { <NouveauVoeu eleve=eleve options=o ecriture=ecriture/> })
        }}
        {if famille {
            view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_saisie_demander(eleve).await?;
                            Ok("Demande de saisie transmise au secrétariat.".to_string())
                        });
                    })>"Demander au collège de saisir les vœux"</Bouton>
                </div>
            }.into_any()
        } else {
            view! { <CorrectionSaisie eleve=eleve ecriture=ecriture/> }.into_any()
        }}
        <h3 class="vs-sous-titre">"Résultats"</h3>
        {move || match resultats.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des résultats…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun résultat connu."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|r| view! { <Resultat r=r famille=famille ecriture=ecriture/> }).collect_view()}</ul> }.into_any(),
        }}
        {famille.then(|| view! { {move || view! { <DeclarerResultat eleve=eleve options=options.get() ecriture=ecriture/> }} })}
    }
}

#[component]
fn Voeu(v: VoeuEleveOri, famille: bool, ecriture: Ecriture) -> impl IntoView {
    let id = v.id;
    let le = RwSignal::new(String::new());
    let retrait = !famille || v.origine == "famille";
    let demarche = v.demarche_requise && v.demarche_faite_le.is_none();
    view! {
        <div class="voy-carte">
            <p><strong>{format!("Vœu {} — {}", v.rang, v.formation)}</strong> " · " {v.etablissement.clone()}</p>
            {v.demarche_faite_le.map(|d| view! { <p>"Démarche auprès de l'établissement faite le " {d.format("%d/%m/%Y").to_string()}</p> })}
            {demarche.then(|| view! {
                <p>"Cette formation demande une démarche auprès de l'établissement d'accueil."</p>
                {(!famille).then(|| view! {
                <ChampTexte id=format!("ori-voeu-{id}-le") libelle="Démarche faite le" valeur=le genre="date"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some(d) = date(&le.get_untracked()) else { return manque(ecriture, "Indiquez la date de la démarche.") };
                        ecriture.lancer(async move {
                            session::client().ori_voeu_demarche(id, d).await?;
                            Ok("Démarche enregistrée.".to_string())
                        });
                    })>"Enregistrer la démarche"</Bouton>
                </div>
                })}
            })}
            {retrait.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_voeu_retirer(id).await?;
                            Ok("Vœu retiré.".to_string())
                        });
                    })>"Retirer ce vœu"</Bouton>
                </div>
            })}
        </div>
    }
}

#[component]
fn NouveauVoeu(eleve: Uuid, options: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let formation = RwSignal::new(String::new());
    let rang = RwSignal::new("1".to_string());
    view! {
        <details>
            <summary>"Ajouter un vœu"</summary>
            <Selection id=format!("ori-voeu-{eleve}-formation") libelle="Formation" valeur=formation options=options/>
            <ChampTexte id=format!("ori-voeu-{eleve}-rang") libelle="Rang (1 = préféré)" valeur=rang genre="number"/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (Ok(f), Ok(r)) = (formation.get_untracked().parse::<Uuid>(), rang.get_untracked().trim().parse::<i16>()) else { return manque(ecriture, "Choisissez la formation et son rang.") };
                    ecriture.lancer(async move {
                        session::client().ori_voeu_ajouter(eleve, f, r).await?;
                        Ok("Vœu ajouté.".to_string())
                    });
                })>"Ajouter ce vœu"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn CorrectionSaisie(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Corriger une saisie déjà cochée"</summary>
            <ZoneTexte id=format!("ori-corr-{eleve}") libelle="Motif de la correction" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(m) = opt(&motif.get_untracked()) else { return manque(ecriture, "Écrivez le motif.") };
                    ecriture.lancer(async move {
                        session::client().ori_saisie_corriger(eleve, &m).await?;
                        Ok("La saisie est à refaire sur le téléservice.".to_string())
                    });
                })>"Rouvrir la saisie"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Resultat(r: ResultatEleveOri, famille: bool, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let le = RwSignal::new(String::new());
    let a_confirmer = !famille && !r.confirme && r.actif;
    let inscriptible = r.actif && r.issue == "affecte" && r.inscrit_le.is_none();
    view! {
        <li>
            <strong>{format!("Tour {} — {}", r.tour, libelle_issue(&r.issue))}</strong>
            {r.formation.clone().map(|f| view! { " : " {f} })}
            {r.rang_liste.map(|n| view! { " (rang " {n} ")" })}
            {(!r.confirme).then_some(" · à confirmer par le secrétariat")}
            {r.inscrit_le.map(|d| view! { " · inscription déclarée le " {d.format("%d/%m/%Y").to_string()} })}
            {a_confirmer.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_resultat_confirmer(id).await?;
                            Ok("Résultat confirmé.".to_string())
                        });
                    })>"Confirmer ce résultat"</Bouton>
                </div>
            })}
            {inscriptible.then(|| view! {
                <ChampTexte id=format!("ori-res-{id}-le") libelle="Inscrit le (vide : aujourd'hui)" valeur=le genre="date"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let d = date(&le.get_untracked());
                        ecriture.lancer(async move {
                            session::client().ori_inscription_declarer(id, d).await?;
                            Ok("Inscription enregistrée.".to_string())
                        });
                    })>"Déclarer l'inscription"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn DeclarerResultat(
    eleve: Uuid,
    options: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let tour = RwSignal::new("1".to_string());
    let issue = RwSignal::new("affecte".to_string());
    let formation = RwSignal::new(String::new());
    let rang = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Annoncer un résultat"</summary>
            <Selection id=format!("ori-decl-{eleve}-tour") libelle="Tour" valeur=tour options=vec![
                ("1".to_string(), "Premier tour".to_string()),
                ("2".to_string(), "Deuxième tour".to_string()),
                ("3".to_string(), "Troisième tour".to_string()),
            ]/>
            <Selection id=format!("ori-decl-{eleve}-issue") libelle="Réponse reçue" valeur=issue options=vec![
                ("affecte".to_string(), "Affecté".to_string()),
                ("liste_supplementaire".to_string(), "Liste supplémentaire".to_string()),
                ("non_affecte".to_string(), "Non affecté".to_string()),
            ]/>
            {move || (issue.get() != "non_affecte").then(|| view! {
                <Selection id=format!("ori-decl-{eleve}-formation") libelle="Formation" valeur=formation options=options.clone()/>
            })}
            {move || (issue.get() == "liste_supplementaire").then(|| view! {
                <ChampTexte id=format!("ori-decl-{eleve}-rang") libelle="Rang sur la liste" valeur=rang genre="number"/>
            })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(t) = tour.get_untracked().parse::<i16>() else { return };
                    let i = issue.get_untracked();
                    let f = formation.get_untracked().parse::<Uuid>().ok().filter(|_| i != "non_affecte");
                    let r = rang.get_untracked().trim().parse::<i16>().ok().filter(|_| i == "liste_supplementaire");
                    ecriture.lancer(async move {
                        session::client().ori_resultat_declarer(eleve, t, &i, f, r).await?;
                        Ok("Résultat transmis : le secrétariat le confirmera.".to_string())
                    });
                })>"Annoncer"</Bouton>
            </div>
        </details>
    }
}

// ── Élève : admission après les résultats, consentements une fois parti ──

#[component]
pub fn Admission() -> impl IntoView {
    let admission = LocalResource::new(|| async { session::client().ori_mon_admission().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| admission.refetch()));
    let etat = RwSignal::new("accepte".to_string());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3 class="vs-sous-titre">"Mon admission après le bac"</h3>
        {move || match admission.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| admission.refetch())/> }.into_any(),
            Some(Ok(a)) => view! {
                <p>
                    {match a.as_ref().and_then(|a| a.etat.as_deref()) {
                        Some("accepte") => "Vous avez déclaré avoir accepté une proposition.",
                        Some("en_attente") => "Vous avez déclaré être en attente.",
                        Some("sans_proposition") => "Vous avez déclaré être sans proposition.",
                        Some("demission") => "Vous avez déclaré avoir démissionné de la procédure.",
                        _ => "Vous n'avez encore rien déclaré.",
                    }}
                    {a.and_then(|a| a.voeux_confirmes_le).map(|d| view! { " Vœux confirmés le " {d.format("%d/%m/%Y").to_string()} "." })}
                </p>
            }.into_any(),
        }}
        <Selection id="ori-adm-etat" libelle="Ma situation" valeur=etat options=vec![
            ("accepte".to_string(), "J'ai accepté une proposition".to_string()),
            ("en_attente".to_string(), "Je suis en attente".to_string()),
            ("sans_proposition".to_string(), "Je n'ai aucune proposition".to_string()),
            ("demission".to_string(), "J'ai quitté la procédure".to_string()),
        ]/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let e = etat.get_untracked();
                ecriture.lancer(async move {
                    session::client().ori_admission_declarer(&e).await?;
                    Ok("Situation enregistrée.".to_string())
                });
            })>"Déclarer"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_voeux_confirmes().await?;
                    Ok("Confirmation des vœux notée.".to_string())
                });
            })>"J'ai confirmé mes vœux"</Bouton>
        </div>
    }
}

#[component]
pub fn Consentements() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_mes_consentements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let confirmer = RwSignal::new(false);
    let effacer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().ori_devenir_effacer().await?;
            Ok("Votre situation après l'établissement est effacée.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3 class="vs-sous-titre">"Après l'établissement"</h3>
        <p>"Vous choisissez seul ce que l'établissement peut vous demander plus tard ; vous pouvez revenir dessus."</p>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => [
                ("recontact_intervention", "Me recontacter pour témoigner auprès des élèves"),
                ("questionnaire_devenir", "M'envoyer le questionnaire sur mon devenir"),
            ].into_iter().map(|(nature, libelle)| {
                let donne = l.iter().any(|c| c.nature == nature);
                view! {
                    <div class="fgc-actions">
                        <span>{libelle} " : " <strong>{if donne { "accepté" } else { "non" }}</strong></span>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                if donne {
                                    session::client().ori_consentement_retirer(nature).await?;
                                    Ok("Accord retiré.".to_string())
                                } else {
                                    session::client().ori_consentir(nature).await?;
                                    Ok("Accord enregistré.".to_string())
                                }
                            });
                        })>{if donne { "Retirer mon accord" } else { "J'accepte" }}</Bouton>
                    </div>
                }
            }).collect_view().into_any(),
        }}
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>
                "Effacer ma situation après l'établissement"
            </Bouton>
        </div>
        <Confirmation ouvert=confirmer id="ori-effacer" titre="Effacer votre situation ?"
            message="La formation et l'établissement déclarés sont supprimés et ne pourront pas être retrouvés."
            libelle_confirmer="Effacer" on_confirmer=effacer/>
    }
}

// ── Réorientation demandée par l'élève ou sa famille ──

#[component]
pub fn ReorientationDemande(eleve: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().ori_reorientations_eleve(eleve).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let motif = RwSignal::new(String::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3 class="vs-sous-titre">"Réorientation"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|r| {
                        let id = r.id;
                        let ouverte = r.la_mienne && matches!(r.etat.as_str(), "demandee" | "instruite");
                        view! {
                            <li>
                                {r.motif.clone()} " — "
                                {match r.etat.as_str() {
                                    "demandee" => "demandée",
                                    "instruite" => "à l'étude",
                                    "procedure_ouverte" => "procédure ouverte",
                                    "refusee" => "refusée",
                                    _ => "retirée",
                                }}
                                {r.decision_motif.clone().map(|m| view! { " : " {m} })}
                                {ouverte.then(|| view! {
                                    " " <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().ori_reorientation_abandonner(id).await?;
                                            Ok("Demande retirée.".to_string())
                                        });
                                    })>"Retirer ma demande"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <details>
            <summary>"Demander une réorientation"</summary>
            <ZoneTexte id=format!("ori-reo-{eleve}") libelle="Pourquoi" valeur=motif/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(m) = opt(&motif.get_untracked()) else { return manque(ecriture, "Écrivez le motif.") };
                    ecriture.lancer(async move {
                        session::client().ori_reorientation_demander(eleve, &m).await?;
                        Ok("Demande envoyée à l'équipe.".to_string())
                    });
                })>"Envoyer la demande"</Bouton>
            </div>
        </details>
    }
}

// ── Reconduction d'une année à l'autre ──

#[derive(Clone, Copy)]
pub enum Reconduction {
    Referentiels,
    Plan,
}

#[component]
pub fn CopieAnnee(quoi: Reconduction, ecriture: Ecriture) -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let de = RwSignal::new(String::new());
    let vers = RwSignal::new(String::new());
    let (prefixe, titre) = match quoi {
        Reconduction::Referentiels => (
            "ori-copie-ref",
            "Reprendre les référentiels d'une autre année",
        ),
        Reconduction::Plan => ("ori-copie-plan", "Reprendre le plan d'une autre année"),
    };
    view! {
        <details>
            <summary>{titre}</summary>
            {move || match annees.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une année".to_string()))
                        .chain(l.iter().map(|a| (a.id.to_string(), a.libelle.clone())))
                        .collect();
                    view! {
                        <Selection id=format!("{prefixe}-de") libelle="Depuis l'année" valeur=de options=options.clone()/>
                        <Selection id=format!("{prefixe}-vers") libelle="Vers l'année" valeur=vers options=options/>
                        <p class="texte-attenue">"Ce qui existe déjà dans l'année d'arrivée est conservé."</p>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let (Ok(d), Ok(v)) = (de.get_untracked().parse::<Uuid>(), vers.get_untracked().parse::<Uuid>()) else { return manque(ecriture, "Choisissez les deux années.") };
                                ecriture.lancer(async move {
                                    match quoi {
                                        Reconduction::Referentiels => session::client().ori_referentiels_copier(d, v).await?,
                                        Reconduction::Plan => session::client().ori_plan_copier(d, v).await?,
                                    }
                                    Ok("Année reconduite.".to_string())
                                });
                            })>"Copier"</Bouton>
                        </div>
                    }.into_any()
                }
            }}
        </details>
    }
}

/// Élèves d'un niveau sans aucune activité d'orientation.
#[component]
pub fn SansActivite(niveau: Uuid) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || async move {
        if !ouvert.get() {
            return None;
        }
        Some(session::client().ori_sans_activite(niveau).await)
    });
    view! {
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Voir les élèves sans activité"</Bouton>
        </div>
        {move || match liste.get().flatten() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Tous les élèves du niveau ont au moins une activité."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul>{l.into_iter().map(|e| view! { <li>{format!("{} {}", e.prenom, e.nom)}</li> }).collect_view()}</ul> }.into_any(),
        }}
    }
}

// ── Modifier une activité, retirer un encadrant ou un public ──

#[component]
pub fn ModifierActivite(a: ActiviteOri, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let version = a.version;
    let ancien_debut = a.debut;
    let ancienne_fin = a.fin;
    let titre = RwSignal::new(a.titre.clone());
    let description = RwSignal::new(a.description.clone().unwrap_or_default());
    let lieu = RwSignal::new(a.lieu.clone().unwrap_or_default());
    let capacite = RwSignal::new(a.capacite.map(|c| c.to_string()).unwrap_or_default());
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Modifier l'activité"</summary>
            <ChampTexte id=format!("ori-mod-{id}-titre") libelle="Titre" valeur=titre requis=true/>
            <ZoneTexte id=format!("ori-mod-{id}-desc") libelle="Description" valeur=description/>
            <ChampTexte id=format!("ori-mod-{id}-lieu") libelle="Lieu" valeur=lieu/>
            <ChampTexte id=format!("ori-mod-{id}-cap") libelle="Capacité" valeur=capacite genre="number"/>
            <p class="texte-attenue">"Jour et heures : à remplir seulement pour déplacer l'activité."</p>
            <ChampTexte id=format!("ori-mod-{id}-jour") libelle="Nouveau jour" valeur=jour genre="date"/>
            <ChampTexte id=format!("ori-mod-{id}-debut") libelle="Début (heure de Paris)" valeur=debut genre="time"/>
            <ChampTexte id=format!("ori-mod-{id}-fin") libelle="Fin (heure de Paris)" valeur=fin genre="time"/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (j, d, f) = (jour.get_untracked(), debut.get_untracked(), fin.get_untracked());
                    let (di, fi) = if j.trim().is_empty() && d.trim().is_empty() && f.trim().is_empty() {
                        (ancien_debut, ancienne_fin)
                    } else {
                        let (Some(di), Some(fi)) = (instant_depuis_saisie(&j, &d), instant_depuis_saisie(&j, &f)) else { return manque(ecriture, "Pour déplacer l'activité, indiquez le jour, le début et la fin.") };
                        (di, fi)
                    };
                    let t = titre.get_untracked().trim().to_string();
                    let desc = opt(&description.get_untracked());
                    let l = opt(&lieu.get_untracked());
                    let saisie = capacite.get_untracked();
                    let c = saisie.trim().parse().ok();
                    if c.is_none() && !saisie.trim().is_empty() {
                        return manque(ecriture, "La capacité est un nombre, ou reste vide.");
                    }
                    ecriture.lancer(async move {
                        session::client().ori_activite_modifier(id, &t, desc, di, fi, l, c, version).await?;
                        Ok("Activité modifiée.".to_string())
                    });
                })>"Enregistrer"</Bouton>
            </div>
        </details>
    }
}

/// Encadrants et public visé, avec leur retrait.
#[component]
pub fn EquipeRetraits(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let equipe = LocalResource::new(move || async move { session::client().ori_equipe(id).await });
    view! {
        {move || match equipe.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de l'équipe…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| equipe.refetch())/> }.into_any(),
            Some(Ok(e)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {e.encadrants.into_iter().map(|m| {
                        let user = m.id;
                        view! {
                            <li>"Encadrant : " {m.libelle} " "
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().ori_encadrant_retirer(id, user).await?;
                                        Ok("Encadrant retiré.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                    {e.publics.into_iter().map(|m| {
                        let public = m.id;
                        view! {
                            <li>"Public visé : " {m.libelle} " "
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().ori_public_retirer(id, public).await?;
                                        Ok("Public retiré.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
