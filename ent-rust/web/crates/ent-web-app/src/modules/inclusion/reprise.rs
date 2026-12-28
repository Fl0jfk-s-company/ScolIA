//! Reprise de l'ancien suivi d'accompagnement (`/web/inclusion/reprise`, socle 34 S12) : aperçu puis
//! confirmation. Le serveur juge les droits ; rien n'est effacé.

use ent_web_api::inclusion_reprise::{AgentProposable, ApercuReprise};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::json;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;

const TYPES: [(&str, &str); 3] = [
    ("individuelle", "Individuelle"),
    ("mutualisee", "Mutualisée"),
    ("collective", "Collective"),
];

fn libelle_statut(c: &str) -> &'static str {
    match c {
        "planifiee" => "Planifiée",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "—",
    }
}

fn libelle_kind_ancien(c: &str) -> &'static str {
    match c {
        "pap" => "PAP",
        "pps" => "PPS",
        "ppre" => "PPRE",
        _ => "Dispositif",
    }
}

/// Heures par semaine saisies (« 12 », « 7,5 ») en minutes, de 0 à 60 h.
fn minutes(s: &str) -> Option<i32> {
    let h: f64 = s.trim().replace(',', ".").parse().ok()?;
    (0.0..=60.0).contains(&h).then(|| (h * 60.0).round() as i32)
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn options_agents(agents: &[AgentProposable]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "— choisir —".to_string()))
        .chain(agents.iter().map(|a| (a.id.to_string(), a.nom.clone())))
        .collect()
}

// ───────────── Reprise de l'ancien suivi ─────────────

#[component]
pub fn PageRepriseInclusion() -> impl IntoView {
    let apercu =
        LocalResource::new(|| async { session::client().inclusion_reprise_apercu().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| apercu.refetch()));
    view! {
        <Title text="Reprise de l'ancien suivi"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Reprise de l'ancien suivi d'accompagnement".to_string()
            sous_titre="Vérifiez la liste, puis confirmez. Rien n'est effacé : les anciennes données restent consultables.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match apercu.get() {
            None => view! { <Squelette lignes=6 libelle="Préparation de l'aperçu…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
            Some(Ok(a)) if a.dispositifs.is_empty() && a.aesh.is_empty() && a.reunions.is_empty() => view! {
                <EtatVide titre="Rien à reprendre" message="Tout ce qui pouvait l'être a été repris."/>
                <NonCouverts n=a.non_couverts/>
            }.into_any(),
            Some(Ok(a)) => view! { <Apercu a=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn NonCouverts(n: i64) -> impl IntoView {
    (n > 0).then(|| view! {
        <Alerte
            niveau=Niveau::Avertissement
            titre=format!("{n} dispositif(s) actif(s) non repris (ULIS, autre, GEVA-Sco, PAI) : ils restent dans l'ancien suivi.")
        />
    })
}

#[component]
fn Apercu(a: ApercuReprise, ecriture: Ecriture) -> impl IntoView {
    let dossiers = RwSignal::new(false);
    let reunions = RwSignal::new(false);
    let empreinte = a.empreinte.clone();
    let (nb_d, nb_r) = (a.dispositifs.len(), a.reunions.len());
    let mut choix = Vec::new();
    let lignes_aesh = a
        .aesh
        .iter()
        .map(|x| {
            let id = x.id;
            let agent = RwSignal::new(x.agent_propose.map(|g| g.to_string()).unwrap_or_default());
            let genre = RwSignal::new("individuelle".to_string());
            let heures = RwSignal::new(x.heures_hebdo.map(|h| h.to_string()).unwrap_or_default());
            choix.push((id, agent, genre, heures));
            let fin_prevue = x.date_fin.map(|d| format!("Fin prévue le {} : à terminer à cette date, la reprise ne l'arrête pas seule.", d.format("%d/%m/%Y")));
            view! {
                <fieldset>
                    <legend>{format!("{} {} : « {} »", x.prenom, x.nom, x.aesh_nom)}</legend>
                    {fin_prevue.map(|t| view! { <p>{t}</p> })}
                    <Selection id=format!("rp-a-{id}") libelle="Accompagnant correspondant (laisser vide pour ne pas reprendre)" valeur=agent options=options_agents(&a.agents)/>
                    <Selection id=format!("rp-t-{id}") libelle="Type" valeur=genre options=options(&TYPES)/>
                    <ChampTexte id=format!("rp-h-{id}") libelle="Heures par semaine" valeur=heures inputmode="decimal"/>
                </fieldset>
            }
        })
        .collect_view();
    let choix = StoredValue::new(choix);
    let appliquer = move |_| {
        let mut aesh = Vec::new();
        for (id, agent, genre, heures) in choix.get_value() {
            let Ok(g) = agent.get_untracked().parse::<Uuid>() else {
                continue;
            };
            let h = heures.get_untracked();
            let m = if h.trim().is_empty() {
                Some(0)
            } else {
                minutes(&h)
            };
            let Some(m) = m else {
                ecriture.erreur.set(Some(
                    "Heures par semaine : un nombre de 0 à 60.".to_string(),
                ));
                return;
            };
            aesh.push(json!({
                "affectation_id": id,
                "agent_id": g,
                "type_accompagnement": genre.get_untracked(),
                "minutes_notifiees": m,
            }));
        }
        if aesh.is_empty() && !dossiers.get_untracked() && !reunions.get_untracked() {
            ecriture.erreur.set(Some(
                "Cochez ou choisissez ce que vous reprenez.".to_string(),
            ));
            return;
        }
        let corps = json!({
            "empreinte": empreinte.clone(),
            "dossiers": dossiers.get_untracked(),
            "reunions": reunions.get_untracked(),
            "aesh": aesh,
        });
        ecriture.lancer(async move {
            let f = session::client().inclusion_reprise_appliquer(corps).await?;
            Ok(format!(
                "Reprise faite : {} dispositif(s), {} accompagnement(s), {} réunion(s).",
                f.dossiers, f.aesh, f.reunions
            ))
        });
    };
    view! {
        <NonCouverts n=a.non_couverts/>
        <h2 class="vs-section-titre">{format!("Dispositifs ({nb_d})")}</h2>
        <ul>
            {a.dispositifs.iter().map(|d| {
                let revision = d.date_revision.map(|r| format!(", révision le {}", date_complete(r))).unwrap_or_default();
                let lien = if d.dossier_existant { " (relié au dossier déjà ouvert)" } else { " (dossier en préparation)" };
                view! { <li>{format!("{} {} : {}{revision}{lien}", d.prenom, d.nom, libelle_kind_ancien(&d.kind))}</li> }
            }).collect_view()}
        </ul>
        <Case id="rp-dossiers" libelle="Reprendre ces dispositifs" coche=dossiers/>
        <h2 class="vs-section-titre">{format!("Réunions et comptes rendus ({nb_r})")}</h2>
        <ul>
            {a.reunions.iter().map(|r| view! {
                <li>{format!("{} {} : {} ({})", r.prenom, r.nom, date_complete(r.date_reunion), libelle_statut(&r.statut))}</li>
            }).collect_view()}
        </ul>
        <Case id="rp-reunions" libelle="Reprendre ces réunions" coche=reunions/>
        <h2 class="vs-section-titre">"Accompagnants"</h2>
        {lignes_aesh}
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(appliquer)>"Confirmer la reprise"</Bouton>
        </div>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn heures_et_libelles() {
        assert_eq!(super::minutes("7,5"), Some(450));
        assert_eq!(super::minutes("61"), None);
        assert_eq!(super::libelle_kind_ancien("pps"), "PPS");
        assert_eq!(super::libelle_statut("tenue"), "Tenue");
    }
}
