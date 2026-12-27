//! Hypothèses modifiables : taux par niveau, « et si », réglages et argent. Un seul envoi remplace le tout.

use ent_types::simulateur::{
    ModifierScenarioBody, SimAjustementDto, SimBudgetDto, SimNiveauDto, SimScenarioDto,
};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{centiemes, geste, lire_centiemes, Geste};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[derive(Clone, Copy)]
struct Ligne {
    suivant: RwSignal<String>,
    montee: RwSignal<String>,
    redoublement: RwSignal<String>,
    entrants: RwSignal<String>,
    par_division: RwSignal<String>,
    heures: RwSignal<String>,
}

impl Ligne {
    fn nouvelle(n: &SimNiveauDto) -> Self {
        Self {
            suivant: RwSignal::new(
                n.niveau_suivant_id
                    .map(|i| i.to_string())
                    .unwrap_or_default(),
            ),
            montee: RwSignal::new(centiemes(n.taux_montee_bp)),
            redoublement: RwSignal::new(centiemes(n.taux_redoublement_bp)),
            entrants: RwSignal::new(n.entrants_annuels.to_string()),
            par_division: RwSignal::new(n.eleves_par_division.to_string()),
            heures: RwSignal::new(centiemes(n.heures_par_division_centiemes)),
        }
    }

    /// `None` si un champ est illisible. Un niveau touché devient « saisie ».
    fn lire(&self, base: &SimNiveauDto) -> Option<SimNiveauDto> {
        let mut n = base.clone();
        n.niveau_suivant_id = self.suivant.get_untracked().parse::<Uuid>().ok();
        n.taux_montee_bp = lire_centiemes(&self.montee.get_untracked())?;
        n.taux_redoublement_bp = lire_centiemes(&self.redoublement.get_untracked())?;
        n.entrants_annuels = self.entrants.get_untracked().trim().parse().ok()?;
        n.eleves_par_division = self.par_division.get_untracked().trim().parse().ok()?;
        n.heures_par_division_centiemes = lire_centiemes(&self.heures.get_untracked())?;
        if n != *base {
            n.origine = "saisie".to_string();
        }
        Some(n)
    }
}

#[component]
pub fn Hypotheses(s: SimScenarioDto, recharger: Callback<()>) -> impl IntoView {
    let lignes: Vec<Ligne> = s.niveaux.iter().map(Ligne::nouvelle).collect();
    let lignes = StoredValue::new(lignes);
    let ajustements = RwSignal::new(s.ajustements.clone());
    let libelle = RwSignal::new(s.resume.libelle.clone());
    let note = RwSignal::new(s.note.clone());
    let horizon = RwSignal::new(s.resume.horizon.to_string());
    let reference = RwSignal::new(s.resume.reference);
    let heures_poste = RwSignal::new(s.heures_poste.to_string());
    let marge = RwSignal::new(s.marge_heures_pct.to_string());
    let argent = s.argent_visible;
    let b = s.budget.unwrap_or_default();
    let avec_budget = s.budget.is_some();
    let recette = RwSignal::new(if avec_budget {
        centiemes(b.recette_par_eleve_centimes)
    } else {
        String::new()
    });
    let cout_division = RwSignal::new(if avec_budget {
        centiemes(b.cout_par_division_centimes)
    } else {
        String::new()
    });
    let cout_heure = RwSignal::new(if avec_budget {
        centiemes(b.cout_heure_annuelle_centimes)
    } else {
        String::new()
    });
    let evolution = RwSignal::new(if avec_budget {
        b.evolution_pct.to_string()
    } else {
        "0".to_string()
    });
    let ecriture = Ecriture::nouveau(recharger);
    let id = s.resume.id;
    let version = s.resume.version;
    let niveaux = StoredValue::new(s.niveaux.clone());

    let choix_niveaux: Vec<(String, String)> = s
        .niveaux
        .iter()
        .map(|n| (n.niveau_id.to_string(), n.libelle.clone()))
        .collect();
    let geste_niveau = RwSignal::new(
        choix_niveaux
            .first()
            .map(|x| x.0.clone())
            .unwrap_or_default(),
    );
    let geste_annee = RwSignal::new("1".to_string());
    let annees: Vec<(String, String)> = (1..=s.resume.horizon)
        .map(|r| (r.to_string(), format!("Année +{r}")))
        .collect();
    let ajouter = move |g: Geste| {
        if let (Ok(n), Ok(a)) = (
            geste_niveau.get_untracked().parse::<Uuid>(),
            geste_annee.get_untracked().parse::<u32>(),
        ) {
            ajustements.update(|l| l.push(geste(g, n, a)));
        }
    };
    let vingt_huit = move |_| {
        let cible = geste_niveau.get_untracked();
        let rang = niveaux.with_value(|l| l.iter().position(|n| n.niveau_id.to_string() == cible));
        if let Some(ligne) = rang.and_then(|i| lignes.with_value(|l| l.get(i).copied())) {
            ligne.par_division.set("28".to_string());
        }
    };

    let enregistrer = move |_| {
        let lus: Option<Vec<SimNiveauDto>> = niveaux.with_value(|base| {
            lignes.with_value(|l| l.iter().zip(base).map(|(l, b)| l.lire(b)).collect())
        });
        let budget = if !argent
            || (recette.get_untracked().trim().is_empty()
                && cout_division.get_untracked().trim().is_empty()
                && cout_heure.get_untracked().trim().is_empty())
        {
            Ok(None)
        } else {
            let lire = |x: RwSignal<String>| {
                let t = x.get_untracked();
                if t.trim().is_empty() {
                    Some(0)
                } else {
                    lire_centiemes(&t)
                }
            };
            match (
                lire(recette),
                lire(cout_division),
                lire(cout_heure),
                evolution.get_untracked().trim().parse(),
            ) {
                (Some(r), Some(d), Some(h), Ok(e)) => Ok(Some(SimBudgetDto {
                    recette_par_eleve_centimes: r,
                    cout_par_division_centimes: d,
                    cout_heure_annuelle_centimes: h,
                    evolution_pct: e,
                })),
                _ => Err(()),
            }
        };
        let (Some(lus), Ok(budget), Ok(h), Ok(hp), Ok(m)) = (
            lus,
            budget,
            horizon.get_untracked().parse::<u32>(),
            heures_poste.get_untracked().trim().parse::<i64>(),
            marge.get_untracked().trim().parse::<i64>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Un des nombres saisis est illisible.".to_string()));
            return;
        };
        let body = ModifierScenarioBody {
            version,
            libelle: libelle.get_untracked().trim().to_string(),
            note: note.get_untracked(),
            horizon: h,
            reference: reference.get_untracked(),
            heures_poste: hp,
            marge_heures_pct: m,
            niveaux: lus,
            // Un horizon raccourci abandonne les ajustements au-delà.
            ajustements: ajustements
                .get_untracked()
                .into_iter()
                .filter(|a: &SimAjustementDto| a.annee_rang <= h)
                .collect(),
            budget,
        };
        ecriture.lancer(async move {
            session::client().simulateur_modifier(id, &body).await?;
            Ok("Scénario recalculé.".to_string())
        });
    };

    let suivants = choix_niveaux.clone();
    view! {
        <section class="classe-section" aria-labelledby="sim-hypotheses">
            <h2 id="sim-hypotheses">"Hypothèses"</h2>
            {s.niveaux.iter().enumerate().map(|(i, n)| {
                let l = lignes.with_value(|l| l[i]);
                let mut options = vec![(String::new(), "Sortie".to_string())];
                options.extend(suivants.iter().filter(|(v, _)| *v != n.niveau_id.to_string()).cloned());
                view! {
                    <details>
                        <summary>{n.libelle.clone()}</summary>
                        <Selection id=format!("sim-suivant-{i}") libelle="Niveau suivant" valeur=l.suivant options=options/>
                        <ChampTexte id=format!("sim-montee-{i}") libelle="Montée (%)" valeur=l.montee inputmode="decimal"/>
                        <ChampTexte id=format!("sim-redoublement-{i}") libelle="Redoublement (%)" valeur=l.redoublement inputmode="decimal"/>
                        <ChampTexte id=format!("sim-entrants-{i}") libelle="Nouveaux arrivants par an" valeur=l.entrants inputmode="numeric"/>
                        <ChampTexte id=format!("sim-pardiv-{i}") libelle="Élèves par division" valeur=l.par_division inputmode="numeric"/>
                        <ChampTexte id=format!("sim-heures-{i}") libelle="Heures par division" valeur=l.heures inputmode="decimal"/>
                    </details>
                }
            }).collect_view()}

            <h3>"Et si…"</h3>
            <Selection id="sim-geste-niveau" libelle="Niveau" valeur=geste_niveau options=choix_niveaux.clone()/>
            <Selection id="sim-geste-annee" libelle="À partir de" valeur=geste_annee options=annees/>
            <div class="ui-barre-action">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ajouter(Geste::TrenteElevesDeMoins))>"30 élèves de moins"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ajouter(Geste::FermerUneClasse))>"Fermer une classe"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ajouter(Geste::OptionTroisHeures))>"Ouvrir une option de 3 h"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(vingt_huit)>"28 par classe"</Bouton>
            </div>
            <ul class="ui-liste" aria-label="Ajustements">
                {move || {
                    let noms = niveaux.with_value(|l| l.iter().map(|n| (n.niveau_id, n.libelle.clone())).collect::<Vec<_>>());
                    ajustements.get().into_iter().enumerate().map(|(i, a)| {
                        let niveau = noms.iter().find(|(x, _)| *x == a.niveau_id).map(|(_, l)| l.clone()).unwrap_or_default();
                        let texte = format!("{} · {niveau} · année +{}", a.libelle, a.annee_rang);
                        view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal">{texte.clone()}</span>
                                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Retirer : {texte}")
                                    on_click=Callback::new(move |_| ajustements.update(|l| { if i < l.len() { l.remove(i); } }))>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()
                }}
            </ul>

            <h3>"Réglages"</h3>
            <ChampTexte id="sim-libelle" libelle="Nom" valeur=libelle/>
            <ZoneTexte id="sim-note" libelle="Note" valeur=note/>
            <Selection id="sim-horizon-mod" libelle="Horizon" valeur=horizon
                options=vec![
                    ("3".to_string(), "3 ans".to_string()),
                    ("4".to_string(), "4 ans".to_string()),
                    ("5".to_string(), "5 ans".to_string()),
                ]/>
            <Case id="sim-reference" libelle="Scénario de référence" coche=reference/>
            <ChampTexte id="sim-poste" libelle="Heures d'un poste" valeur=heures_poste inputmode="numeric"/>
            <ChampTexte id="sim-marge" libelle="Marge d'heures (%)" valeur=marge inputmode="numeric"/>
            {argent.then(|| view! {
                <h3>"Argent (facultatif, estimation)"</h3>
                <ChampTexte id="sim-recette" libelle="Recette par élève et par an (€)" valeur=recette inputmode="decimal"/>
                <ChampTexte id="sim-cout-div" libelle="Coût par division et par an (€)" valeur=cout_division inputmode="decimal"/>
                <ChampTexte id="sim-cout-heure" libelle="Coût annuel d'une heure hebdomadaire (€)" valeur=cout_heure inputmode="decimal"/>
                <ChampTexte id="sim-evolution" libelle="Évolution par an (%)" valeur=evolution inputmode="numeric"/>
            })}
            <div class="ui-barre-action">
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer et recalculer"</Bouton>
            </div>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}
