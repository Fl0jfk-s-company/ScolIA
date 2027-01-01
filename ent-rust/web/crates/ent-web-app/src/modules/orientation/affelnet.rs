//! Affelnet : campagne, liste de saisie du secrétariat, résultats par tour, affectés non inscrits.
//! ScolIA prépare et trace : il ne transmet rien au téléservice. Le serveur juge les droits.

use ent_web_api::{BilanImportOri, CampagneAffOri, CorrespondanceAffOri, LigneSaisieOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_manque(m: &str) -> String {
    match m.split_once(':') {
        Some(("code_bcn_manquant", r)) => format!("code BCN manquant au vœu {r}"),
        Some(("uai_manquant", r)) => format!("UAI manquant au vœu {r}"),
        _ if m == "aucun_voeu" => "aucun vœu".to_string(),
        _ => m.to_string(),
    }
}

fn libelle_issue(i: &str) -> &'static str {
    match i {
        "affecte" => "Affecté",
        "liste_supplementaire" => "Liste supplémentaire",
        _ => "Non affecté",
    }
}

#[component]
pub fn Affelnet() -> impl IntoView {
    view! {
        <Campagne/>
        <Preparer/>
        <Saisie/>
        <Resultats/>
        <Import/>
        <NonInscrits/>
    }
}

#[component]
fn Campagne() -> impl IntoView {
    let campagne = LocalResource::new(|| async { session::client().ori_aff_campagne().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| campagne.refetch()));
    let nb = RwSignal::new(String::new());
    let prevenir = RwSignal::new(true);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-aff">
            <h2 id="ori-aff" class="vs-section-titre">"Affelnet : campagne de l'année"</h2>
            <Alerte niveau=Niveau::Info titre="ScolIA prépare les vœux et trace la saisie : la transmission reste faite dans le téléservice par le secrétariat."/>
            {move || match campagne.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagne.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <Synthese c=c/> }.into_any(),
            }}
            <details>
                <summary>"Ouvrir la campagne de l'année"</summary>
                <ChampTexte id="ori-aff-nb" libelle="Nombre de vœux au plus (10 par défaut)" valeur=nb genre="number"/>
                <Case id="ori-aff-prevenir" libelle="Prévenir les élèves de 3ᵉ et leurs responsables" coche=prevenir/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let n = nb.get_untracked().trim().parse::<i16>().ok();
                        let p = prevenir.get_untracked();
                        ecriture.lancer(async move {
                            session::client().ori_aff_ouvrir(n, p).await?;
                            Ok("Campagne ouverte.".to_string())
                        });
                    })>"Ouvrir"</Bouton>
                </div>
            </details>
        </section>
    }
}

#[component]
fn Synthese(c: CampagneAffOri) -> impl IntoView {
    view! {
        <p>
            <Badge libelle=format!("{} élève(s) avec vœux", c.eleves_avec_voeux) ton=TonEtat::Neutre/> " "
            <Badge libelle=format!("{} saisi(s)", c.saisis) ton=TonEtat::Ok/> " "
            <Badge libelle=format!("{} saisie(s) demandée(s) non faite(s)", c.saisies_demandees_non_saisies) ton=TonEtat::Avertissement/> " "
            <Badge libelle=format!("{} affecté(s)", c.affectes) ton=TonEtat::Ok/> " "
            <Badge libelle=format!("{} en liste supplémentaire", c.liste_supplementaire) ton=TonEtat::Neutre/> " "
            <Badge libelle=format!("{} non affecté(s)", c.non_affectes) ton=TonEtat::Avertissement/> " "
            <Badge libelle=format!("{} affecté(s) non inscrit(s)", c.affectes_non_inscrits) ton=TonEtat::Avertissement/>
        </p>
        <p>"Jusqu'à " {c.nb_voeux_max} " vœux par élève."</p>
    }
}

#[component]
fn Saisie() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_aff_liste_saisie().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-aff-saisie">
            <h2 id="ori-aff-saisie" class="vs-section-titre">"Liste de saisie du secrétariat"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à saisir" message="Aucun élève n'a de vœux ni de demande de saisie."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|e| view! { <LigneSaisie e=e ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneSaisie(e: LigneSaisieOri, ecriture: Ecriture) -> impl IntoView {
    let eleve = e.eleve_id;
    let saisi = e.saisi_le.is_some();
    let bloque = !e.manque.is_empty();
    view! {
        <details>
            <summary>
                <strong>{e.nom.clone()} " " {e.prenom.clone()}</strong> " "
                {e.ine.clone().map(|i| format!("(INE {i}) "))}
                {if saisi {
                    view! { <Badge libelle="Saisi dans Affelnet" ton=TonEtat::Ok/> }.into_any()
                } else if bloque {
                    view! { <Badge libelle="Incomplet" ton=TonEtat::Avertissement/> }.into_any()
                } else {
                    view! { <Badge libelle="À saisir" ton=TonEtat::Neutre/> }.into_any()
                }}
                {e.saisie_demandee.then(|| view! { " " <Badge libelle="Saisie demandée par la famille" ton=TonEtat::Neutre/> })}
                {e.coherence.clone().map(|c| view! { " " <Badge libelle={if c == "ecart_decision" { "Écart avec la décision d'orientation" } else { "En attente de la décision" }} ton=TonEtat::Avertissement/> })}
            </summary>
            <ol>{e.voeux.iter().map(|v| view! {
                <li>
                    {v.formation.clone()} " — " {v.etablissement.clone()}
                    {v.demarche_requise.then_some(" (démarche directe auprès du privé)")}
                </li>
            }).collect_view()}</ol>
            {bloque.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Saisie impossible : {}", e.manque.iter().map(|m| libelle_manque(m)).collect::<Vec<_>>().join(", "))/>
            })}
            {(!saisi && !bloque).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_aff_cocher(eleve).await?;
                            Ok("Saisie cochée.".to_string())
                        });
                    })>"Marquer comme saisi dans Affelnet"</Bouton>
                </div>
            })}
        </details>
    }
}

#[component]
fn Resultats() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let tour = RwSignal::new("1".to_string());
    let issue = RwSignal::new("affecte".to_string());
    let formation = RwSignal::new(String::new());
    let rang = RwSignal::new(String::new());
    let formations = LocalResource::new(|| async { session::client().ori_formations().await });
    let resultats = LocalResource::new(move || {
        let e = eleve.get().map(|(i, _)| i);
        async move {
            match e {
                Some(i) => session::client().ori_aff_resultats(i).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| resultats.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-aff-res">
            <h2 id="ori-aff-res" class="vs-section-titre">"Résultats par tour"</h2>
            <ChoixEleve id="ori-aff-res".to_string() choisi=eleve/>
            {move || match resultats.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! { <p>"Aucun résultat saisi."</p> }.into_any(),
                Some(Ok(Some(l))) => view! { <ul>{l.into_iter().filter(|r| r.actif).map(|r| view! {
                    <li>
                        "Tour " {r.tour} " : " {libelle_issue(&r.issue)}
                        {r.formation.clone().map(|f| format!(" — {f}"))}
                        {r.etablissement.clone().map(|f| format!(" ({f})"))}
                        {r.rang_liste.map(|n| format!(", rang {n}"))}
                        {(r.declare_par == "famille" && !r.confirme).then_some(" — déclaré par la famille, à confirmer")}
                    </li>
                }).collect_view()}</ul> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
            <Selection id="ori-aff-tour" libelle="Tour" valeur=tour options=vec![
                ("1".to_string(), "Tour 1".to_string()),
                ("2".to_string(), "Tour 2".to_string()),
                ("3".to_string(), "Tour 3".to_string()),
            ]/>
            <Selection id="ori-aff-issue" libelle="Résultat" valeur=issue options=vec![
                ("affecte".to_string(), "Affecté".to_string()),
                ("liste_supplementaire".to_string(), "Liste supplémentaire".to_string()),
                ("non_affecte".to_string(), "Non affecté".to_string()),
            ]/>
            {move || (issue.get() == "affecte").then(|| match formations.get() {
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l.iter().filter(|f| !f.archive).map(|f| (f.id.to_string(), format!("{} — {}", f.libelle, f.etablissement_libelle))).collect();
                    view! { <Selection id="ori-aff-form" libelle="Formation d'affectation" valeur=formation options=options/> }.into_any()
                }
                _ => ().into_any(),
            })}
            {move || (issue.get() == "liste_supplementaire").then(|| view! {
                <ChampTexte id="ori-aff-rang" libelle="Rang sur la liste" valeur=rang genre="number"/>
            })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some((e, _)) = eleve.get_untracked() else { return };
                    let Ok(t) = tour.get_untracked().parse::<i16>() else { return };
                    let i = issue.get_untracked();
                    let f = if i == "affecte" { formation.get_untracked().parse::<Uuid>().ok() } else { None };
                    let r = if i == "liste_supplementaire" { rang.get_untracked().trim().parse::<i16>().ok() } else { None };
                    ecriture.lancer(async move {
                        session::client().ori_aff_resultat_saisir(e, t, &i, f, r).await?;
                        Ok("Résultat enregistré.".to_string())
                    });
                })>"Enregistrer le résultat"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn NonInscrits() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_aff_non_inscrits().await });
    view! {
        <section class="fgc-section" aria-labelledby="ori-aff-ni">
            <h2 id="ori-aff-ni" class="vs-section-titre">"Affectés pas encore inscrits"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout le monde est inscrit" message="Aucun élève affecté n'attend son inscription."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|n| view! {
                    <li>
                        <strong>{n.nom} " " {n.prenom}</strong> " — tour " {n.tour}
                        {n.formation.map(|f| format!(" : {f}"))}
                        {n.etablissement.map(|f| format!(" ({f})"))}
                    </li>
                }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Preparer() -> impl IntoView {
    let correspondances =
        LocalResource::new(|| async { session::client().ori_aff_correspondances().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| correspondances.refetch()));
    let relance = RwSignal::new(false);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-aff-prep">
            <h2 id="ori-aff-prep" class="vs-section-titre">"Préparer depuis les fiches de dialogue"</h2>
            <p>"Les vœux sont recopiés des vœux définitifs quand chaque destination a une seule formation reliée. Les vœux déjà saisis ne sont jamais écrasés."</p>
            <details>
                <summary>"Relier les formations aux destinations"</summary>
                {move || match correspondances.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| correspondances.refetch())/> }.into_any(),
                    Some(Ok(c)) => {
                        let mut options = vec![(String::new(), "Aucune".to_string())];
                        options.extend(c.destinations.iter().map(|d| (d.id.to_string(), d.libelle.clone())));
                        c.formations.into_iter().map(|f| view! { <Liaison f=f options=options.clone() ecriture=ecriture/> }).collect_view().into_any()
                    }
                }}
            </details>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let p = session::client().ori_aff_preparer().await?;
                        Ok(format!(
                            "{} élève(s) préparé(s), {} vœu(x) créé(s) ; {} sans correspondance unique, {} déjà saisi(s).",
                            p.eleves_prepares, p.voeux_crees, p.sans_correspondance, p.deja_saisis
                        ))
                    });
                })>"Préparer les vœux"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| relance.set(true))>
                    "Relancer les familles sans saisie"
                </Bouton>
            </div>
            <Confirmation
                ouvert=relance
                id="ori-aff-relance"
                titre="Relancer les familles"
                message="Les familles attendues à Affelnet qui n'ont rien saisi recevront un avis (une fois par jour au plus)."
                libelle_confirmer="Envoyer"
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let n = session::client().ori_aff_relancer().await?;
                        Ok(format!("{n} famille(s) relancée(s)."))
                    });
                })
            />
        </section>
    }
}

#[component]
fn Liaison(
    f: CorrespondanceAffOri,
    options: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let formation = f.formation_id;
    let initiale = f.destination_id.map(|d| d.to_string()).unwrap_or_default();
    let choix = RwSignal::new(initiale.clone());
    Effect::new(move |_| {
        let v = choix.get();
        if v != initiale {
            let destination = v.parse::<Uuid>().ok();
            ecriture.lancer(async move {
                session::client()
                    .ori_aff_destination(formation, destination)
                    .await?;
                Ok("Correspondance enregistrée.".to_string())
            });
        }
    });
    view! {
        <Selection id=format!("ori-aff-dest-{formation}") libelle=format!("{} — {}", f.formation, f.etablissement) valeur=choix options=options/>
    }
}

#[component]
fn Import() -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let bilan = RwSignal::new(None::<BilanImportOri>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-aff-imp">
            <h2 id="ori-aff-imp" class="vs-section-titre">"Importer des résultats depuis un tableur"</h2>
            <p>"Collez les lignes, colonnes séparées par des points-virgules : ine;tour;issue;code_bcn;uai;rang. Issue : affecte, liste_supplementaire ou non_affecte. Chaque ligne est jugée seule."</p>
            <ZoneTexte id="ori-aff-imp-texte" libelle="Lignes à importer" valeur=contenu/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let texte = contenu.get_untracked();
                    if texte.trim().is_empty() {
                        ecriture.erreur.set(Some("Collez au moins une ligne.".to_string()));
                        return;
                    }
                    ecriture.lancer(async move {
                        let b = session::client().ori_aff_importer(&texte).await?;
                        let message = format!("{} résultat(s) enregistré(s), {} ligne(s) refusée(s).", b.enregistres, b.rejets.len());
                        bilan.set(Some(b));
                        Ok(message)
                    });
                })>"Importer"</Bouton>
            </div>
            {move || bilan.get().filter(|b| !b.rejets.is_empty()).map(|b| view! {
                <ul>{b.rejets.into_iter().map(|r| view! { <li>"Ligne " {r.ligne} " : " {r.motif}</li> }).collect_view()}</ul>
            })}
        </section>
    }
}
