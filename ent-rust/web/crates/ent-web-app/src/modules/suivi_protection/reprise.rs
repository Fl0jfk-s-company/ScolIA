//! `/web/suivi/reprise` (socle 36 SO12) : le psychologue reprend les signalements « bien-être » de l'application actuelle.
//! Les fichiers sont lus **sur ce poste** et ne partent pas : le serveur ne reçoit que l'identifiant, la décision et, pour une
//! transmission, le texte rédigé ici. Rien n'est repris d'office. Le serveur vérifie le droit et le cercle.

use std::collections::HashMap;

use ent_types::reprise_suivi::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EtatVide, Niveau, Selection, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{valider_preoccupation, NUMEROS_URGENCE};
use super::{DangerImmediat, GardePersonnel};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageReprisePsy() -> impl IntoView {
    view! {
        <Title text="Reprendre les anciens signalements"/>
        <GardePersonnel titre="Reprendre les anciens signalements" sous_titre="Signalements de l'application actuelle : vous les lisez, vous décidez pour chacun.">
            <DangerImmediat/>
            <Contenu/>
        </GardePersonnel>
    }
}

#[cfg(target_arch = "wasm32")]
async fn lire_fichiers(input: &web_sys::HtmlInputElement) -> Result<Vec<String>, String> {
    let Some(liste) = input.files() else {
        return Ok(Vec::new());
    };
    let mut textes = Vec::new();
    for i in 0..liste.length() {
        let Some(f) = liste.get(i) else { continue };
        if f.size() > FICHIER_MAX as f64 {
            return Err(format!("« {} » est trop gros.", f.name()));
        }
        let t = wasm_bindgen_futures::JsFuture::from(f.text())
            .await
            .map_err(|_| "Un fichier n'a pas pu être lu.".to_string())?;
        textes.push(t.as_string().unwrap_or_default());
    }
    Ok(textes)
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_fichiers(_input: &web_sys::HtmlInputElement) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// Les signalements de tous les fichiers, sans l'index (sans contenu), sans doublon d'identifiant, les plus anciens d'abord.
pub fn rassembler(textes: &[String]) -> Result<Vec<SignalementLu>, String> {
    let mut vus = HashMap::new();
    let mut index_seul = 0;
    for t in textes {
        match lire_export(t) {
            Ok(l) => {
                for s in l {
                    vus.entry(s.id.clone()).or_insert(s);
                }
            }
            Err(e) if e.contains("index") => index_seul += 1,
            Err(e) => return Err(e),
        }
    }
    if vus.is_empty() {
        return Err(if index_seul > 0 {
            "Vous n'avez choisi que l'index : choisissez aussi les fichiers be-….".into()
        } else {
            "Aucun signalement dans ces fichiers.".into()
        });
    }
    if vus.len() > SIGNALEMENTS_MAX {
        return Err("Trop de signalements à la fois (500 au plus).".into());
    }
    let mut l: Vec<_> = vus.into_values().collect();
    l.sort_by(|a, b| (&a.cree_le, &a.id).cmp(&(&b.cree_le, &b.id)));
    Ok(l)
}

pub fn libelle_gravite(g: &str) -> &'static str {
    match g {
        "high" => "Gravité indiquée : élevée",
        "medium" => "Gravité indiquée : moyenne",
        "low" => "Gravité indiquée : faible",
        _ => "Gravité non indiquée",
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let fichiers = NodeRef::<leptos::html::Input>::new();
    let lus = RwSignal::new(Vec::<SignalementLu>::new());
    let decisions = RwSignal::new(HashMap::<String, String>::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(champ) = fichiers.get_untracked() else {
            return;
        };
        lus.set(Vec::new());
        ecriture.lancer(async move {
            let textes = lire_fichiers(&champ)
                .await
                .map_err(ent_web_api::ApiError::Decodage)?;
            let l = rassembler(&textes).map_err(ent_web_api::ApiError::Decodage)?;
            let deja = session::client()
                .reprise_suivi_ouvrir(l.iter().map(|s| s.id.clone()).collect())
                .await?;
            decisions.set(
                deja.into_iter()
                    .map(|d| (d.origine_id, d.decision))
                    .collect(),
            );
            let n = l.len();
            lus.set(l);
            Ok(format!("{n} signalement(s) lus sur ce poste."))
        });
    };
    let restants = move || {
        lus.with(|l| decisions.with(|d| l.iter().filter(|s| !d.contains_key(&s.id)).count()))
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="rps-fichiers-titre">
            <h2 id="rps-fichiers-titre">"Choisir les fichiers"</h2>
            <p>"Les fichiers restent sur ce poste : ils ne sont pas envoyés à ScolIA. Ne les copiez ni par courriel ni sur une clé partagée."</p>
            <form on:submit=ouvrir novalidate=true>
                <label for="rps-fichiers">"Fichiers de signalement (be-….json)"</label>
                <input id="rps-fichiers" type="file" accept=".json,application/json" multiple=true node_ref=fichiers/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Lire sur ce poste"</Bouton>
            </form>
        </section>
        {move || (!lus.with(Vec::is_empty)).then(|| view! {
            <p>{format!("{} signalement(s) sans décision.", restants())}</p>
            <ul class="jvs-liste">
                {move || lus.get().into_iter().map(|s| {
                    let deja = decisions.with(|d| d.get(&s.id).cloned());
                    view! { <li class="jvs-ligne"><Fiche signalement=s deja=deja decisions=decisions ecriture=ecriture/></li> }
                }).collect_view()}
            </ul>
        })}
        <Bilan version=version ecriture=ecriture/>
    }
}

#[component]
fn Fiche(
    signalement: SignalementLu,
    deja: Option<String>,
    decisions: RwSignal<HashMap<String, String>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let s = StoredValue::new(signalement);
    let titre = s.with_value(|s| {
        let classe = s.classe.as_deref().unwrap_or("classe inconnue");
        format!(
            "{} ({classe}), le {}",
            s.prenom,
            s.cree_le.get(..10).unwrap_or(&s.cree_le)
        )
    });
    let gravite = s.with_value(|s| libelle_gravite(&s.severity));
    let haute = s.with_value(|s| s.severity == "high");
    view! {
        <h3>{titre}</h3>
        <Badge libelle=gravite ton=if haute { TonEtat::Mal } else { TonEtat::Info }/>
        {match deja {
            Some(d) => view! { <Badge libelle=if d == "preoccupation" { "Transmis en préoccupation" } else { "Classé sans suite" } ton=TonEtat::Ok/> }.into_any(),
            None => view! {
                <Badge libelle="À décider" ton=TonEtat::Avertissement/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Lire et décider"</Bouton>
                <Show when=move || ouvert.get()>
                    <Lecture signalement=s/>
                    <Decision signalement=s decisions=decisions ecriture=ecriture/>
                </Show>
            }.into_any(),
        }}
    }
}

#[component]
fn Lecture(signalement: StoredValue<SignalementLu>) -> impl IntoView {
    let s = signalement.get_value();
    view! {
        <dl>
            <dt>"Résumé (produit par une IA, non vérifié)"</dt>
            <dd><pre class="texte-protege">{s.summary.unwrap_or_else(|| "Aucun résumé".to_string())}</pre></dd>
            {s.complement.map(|c| view! { <dt>"Complément"</dt><dd><pre class="texte-protege">{c}</pre></dd> })}
            {(!s.categories.is_empty()).then(|| view! { <dt>"Catégories"</dt><dd>{s.categories.join(", ")}</dd> })}
            {s.note_referent.map(|n| view! { <dt>"Note du référent"</dt><dd><pre class="texte-protege">{n}</pre></dd> })}
        </dl>
    }
}

#[component]
fn Decision(
    signalement: StoredValue<SignalementLu>,
    decisions: RwSignal<HashMap<String, String>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let origine = signalement.with_value(|s| s.id.clone());
    let cle = StoredValue::new(origine);
    let suite = RwSignal::new("preoccupation".to_string());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let cercle = RwSignal::new("psy".to_string());
    let danger = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let motif = RwSignal::new("deja_traite".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let choix = if suite.get_untracked() == "sans_suite" {
            Choix::SansSuite {
                motif_code: motif.get_untracked(),
            }
        } else {
            let Some((eleve_id, _)) = eleve.get_untracked() else {
                erreur.set(Some(
                    "Choisissez l'élève : le prénom du signalement ne suffit pas à l'identifier."
                        .to_string(),
                ));
                return;
            };
            let t = match valider_preoccupation(&texte.get_untracked()) {
                Ok(t) => t,
                Err(m) => {
                    erreur.set(Some(m));
                    return;
                }
            };
            Choix::Preoccupation {
                eleve_id,
                destinataire_cercle: cercle.get_untracked(),
                danger_immediat: danger.get_untracked(),
                texte: t,
            }
        };
        erreur.set(None);
        let libelle = match &choix {
            Choix::SansSuite { .. } => "sans_suite",
            Choix::Preoccupation { .. } => "preoccupation",
        };
        let body = DecisionBody {
            origine_id: cle.get_value(),
            choix,
        };
        ecriture.lancer(async move {
            let rendue = session::client().reprise_suivi_decider(&body).await?;
            decisions.update(|d| {
                d.insert(body.origine_id.clone(), libelle.to_string());
            });
            Ok(match rendue.personne_prevenue {
                Some(false) => "Préoccupation enregistrée. ScolIA n'a pu prévenir personne : prévenez la cellule vous-même et, en cas de danger, appelez le 119.",
                _ => "Décision enregistrée.",
            }
            .to_string())
        });
    };
    let options_suite = vec![
        (
            "preoccupation".to_string(),
            "Transmettre en préoccupation".to_string(),
        ),
        ("sans_suite".to_string(), "Classer sans suite".to_string()),
    ];
    let options_cercle = vec![
        ("psy".to_string(), "Moi (psychologue)".to_string()),
        (
            "protection".to_string(),
            "La cellule protection".to_string(),
        ),
    ];
    let options_motif: Vec<_> = MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let numeros = StoredValue::new(
        NUMEROS_URGENCE
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
            .join(", "),
    );
    let options_cercle = StoredValue::new(options_cercle);
    view! {
        <form on:submit=soumettre novalidate=true>
            <Selection id="rps-suite" libelle="Votre décision" valeur=suite options=options_suite requis=true/>
            <Show when=move || suite.get() == "preoccupation" fallback=move || view! {
                <Selection id="rps-motif" libelle="Motif" valeur=motif options=options_motif.clone() requis=true/>
            }>
                {move || match eleve.get() {
                    Some((_, nom)) => view! {
                        <p>{format!("Élève : {nom} ")}
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer"</Bouton>
                        </p>
                    }.into_any(),
                    None => view! {
                        <RechercheEleve id="rps-eleve" libelle="Élève concerné" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <Selection id="rps-cercle" libelle="À qui l'adresser ?" valeur=cercle options=options_cercle.get_value() requis=true/>
                <ZoneTexte id="rps-texte" libelle="Votre texte" valeur=texte requis=true
                    aide="Rédigez avec vos mots ce qui doit être suivi. Le résumé de l'IA n'est pas recopié."/>
                <Case id="rps-danger" libelle="Je crains un danger immédiat" coche=danger/>
                <Show when=move || danger.get()>
                    <Alerte niveau=Niveau::Avertissement titre=format!("Appelez maintenant : {}. Aucun avis de ScolIA ne remplace un appel.", numeros.get_value())/>
                </Show>
            </Show>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer la décision"</Bouton>
        </form>
    }
}

#[component]
fn Bilan(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let bilan = LocalResource::new(move || {
        version.get();
        async { session::client().reprise_suivi_bilan().await }
    });
    let nombre = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let decide_par = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(n), Ok(d)) = (
            nombre.get_untracked().trim().parse::<i32>(),
            date.get_untracked().parse::<chrono::NaiveDate>(),
        ) else {
            erreur.set(Some(
                "Indiquez le nombre de fichiers détruits et la date.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        let body = DestructionBody {
            nombre: n,
            detruit_le: d,
            decide_par: decide_par.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .reprise_suivi_destruction(&body)
                .await
                .map(|()| "Destruction consignée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="rps-pv-titre">
            <h2 id="rps-pv-titre">"Destruction des fichiers d'origine"</h2>
            {move || match bilan.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
                Some(Ok(b)) => view! {
                    <p>{format!("{} transmis, {} classés sans suite.", b.transmis, b.sans_suite)}</p>
                    {if b.destructions.is_empty() {
                        view! { <EtatVide titre="Aucune destruction consignée" message="Quand les fichiers d'origine sont détruits, consignez-le ici."/> }.into_any()
                    } else {
                        view! {
                            <ul class="jvs-liste">
                                {b.destructions.into_iter().map(|x| view! {
                                    <li class="jvs-ligne">{format!("{} fichier(s) détruits le {}, décision de {}, consigné le {}", x.nombre, x.detruit_le.format("%d/%m/%Y"), x.decide_par, date_heure_paris(x.consigne_le))}</li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                }.into_any(),
            }}
            <form on:submit=soumettre novalidate=true>
                <ChampTexte id="rps-nombre" libelle="Nombre de fichiers détruits" valeur=nombre/>
                <ChampTexte id="rps-date" libelle="Date de destruction" genre="date" valeur=date/>
                <ChampTexte id="rps-decide" libelle="Décidé par" valeur=decide_par/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Consigner la destruction"</Bouton>
            </form>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rassemble_sans_doublon_ni_index() {
        let un =
            r#"{"id":"be-2","createdAt":"2026-02-01","summary":"x","severity":"low"}"#.to_string();
        let autre = r#"{"id":"be-1","createdAt":"2026-01-01","summary":"y"}"#.to_string();
        let index = r#"[{"id":"be-2","createdAt":"2026-02-01"}]"#.to_string();
        let l = rassembler(&[un.clone(), index.clone(), autre, un]).unwrap();
        assert_eq!(
            l.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["be-1", "be-2"]
        );
        assert!(rassembler(&[index]).unwrap_err().contains("index"));
    }
}
