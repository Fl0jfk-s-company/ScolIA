//! **Absence annoncée à l'accueil** (socle 12, AS13) : on recopie ou on dicte ce que la famille vient de dire, l'ENT propose l'élève et
//! les jours, la personne complète, puis confirme la carte. Rien n'est écrit avant la confirmation, et la phrase n'est pas conservée.

use chrono::NaiveDate;
use ent_web_api::ia_types::{
    CandidatAbsenceIaDto, ParametreIaBody, PreparerBrouillonIaBody, PropositionAbsenceIaDto,
    TEXTE_IA_MAX,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_navigate;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

const COMMANDE: &str = "assiduite.absence.declarer";
/// Longueur lue par le serveur.
const PHRASE_MAX: usize = 1000;

/// Phrase affichée quand l'ENT ne traite pas la demande.
pub fn refus_lisible(code: &str) -> &'static str {
    match code {
        "qualification" => "Justifier ou effacer une absence se fait à l'écran de la vie scolaire, pas par une phrase.",
        "motif" => "L'assistant ne donne pas le motif d'une absence ni d'information de santé.",
        _ => "Cette phrase contient des consignes : elle n'est pas traitée.",
    }
}

/// Ce que la personne a choisi ou corrigé.
pub struct Choix<'a> {
    pub eleve: &'a str,
    pub appelant: &'a str,
    pub debut: &'a str,
    pub fin: &'a str,
    pub moment: &'a str,
    pub motif: &'a str,
}

/// La demande de carte, ou ce qu'il reste à compléter.
pub fn demande(c: &Choix<'_>) -> Result<PreparerBrouillonIaBody, &'static str> {
    let uuid = |nom: &str, v: &str, manque| {
        Uuid::parse_str(v)
            .map(|u| ParametreIaBody {
                nom: nom.to_string(),
                uuid: Some(u),
                ..Default::default()
            })
            .map_err(|_| manque)
    };
    let date = |nom: &str, v: &str, manque| {
        NaiveDate::parse_from_str(v, "%Y-%m-%d")
            .map(|d| ParametreIaBody {
                nom: nom.to_string(),
                date: Some(d),
                ..Default::default()
            })
            .map_err(|_| manque)
    };
    let code = |nom: &str, v: &str, manque: &'static str| {
        (!v.is_empty())
            .then(|| ParametreIaBody {
                nom: nom.to_string(),
                code: Some(v.to_string()),
                ..Default::default()
            })
            .ok_or(manque)
    };
    let parametres = vec![
        uuid("eleve_id", c.eleve, "Choisissez l'élève.")?,
        uuid(
            "appelant_id",
            c.appelant,
            "Choisissez le responsable qui prévient.",
        )?,
        date("debut", c.debut, "Indiquez le premier jour.")?,
        date("fin", c.fin, "Indiquez le dernier jour.")?,
        code(
            "moment",
            c.moment,
            "Choisissez la journée ou la demi-journée.",
        )?,
        code("motif", c.motif, "Choisissez le motif.")?,
    ];
    if c.debut != c.fin && c.moment != "journee" {
        return Err("Une demi-journée ne porte que sur un seul jour.");
    }
    Ok(PreparerBrouillonIaBody {
        commande: COMMANDE.to_string(),
        parametres,
    })
}

#[component]
pub fn PageAbsenceIa() -> impl IntoView {
    view! {
        <Title text="Absence annoncée"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Enregistrer une absence annoncée".to_string()
            sous_titre="Recopiez ou dictez ce que la famille vient de dire. L'ENT propose l'élève et les jours ; rien n'est enregistré avant votre confirmation.".to_string()
        />
        <super::formation::PorteIa><Formulaire etape=None/></super::formation::PorteIa>
    }
}

/// La phrase puis la proposition. `etape` : l'étape d'un enchaînement (plan, rang) pour laquelle la carte se prépare.
#[component]
pub(super) fn Formulaire(etape: Option<(Uuid, i32)>) -> impl IntoView {
    let phrase = RwSignal::new(String::new());
    let lu = RwSignal::new(None::<PropositionAbsenceIaDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let lire = move |_| {
        let t = phrase.get().trim().to_string();
        if t.is_empty() || t.chars().count() > PHRASE_MAX.min(TEXTE_IA_MAX) {
            ecriture.erreur.set(Some(
                "Écrivez une phrase de 1 000 caractères au plus.".into(),
            ));
            return;
        }
        lu.set(None);
        ecriture.lancer(async move {
            session::client()
                .ia_lire_absence(t)
                .await
                .map_err(super::modele::erreur_assistant)
                .map(|p| {
                    lu.set(Some(p));
                    "Phrase lue : vérifiez la proposition.".to_string()
                })
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-phrase">
            <h2 id="ia-phrase">"Ce que la famille a dit"</h2>
            <ZoneTexte id="ia-absence".to_string() libelle="Phrase".to_string() valeur=phrase requis=true
                aide="Par exemple : « Léo sera absent demain matin ». Le texte n'est envoyé à aucun modèle et n'est pas gardé.".to_string()/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(lire)>
                "Lire la phrase"
            </Bouton>
        </section>
        {move || lu.get().map(|p| match p.refus.clone() {
            Some(r) => view! {
                <Alerte niveau=Niveau::Avertissement titre=refus_lisible(&r).to_string()/>
            }.into_any(),
            None if p.eleves.is_empty() => view! {
                <Alerte niveau=Niveau::Info titre="Aucun élève reconnu. Ajoutez son prénom et son nom à la phrase.".to_string()/>
            }.into_any(),
            None => view! { <Proposition p=p etape=etape/> }.into_any(),
        })}
    }
}

fn libelle_eleve(e: &CandidatAbsenceIaDto) -> String {
    match &e.classe {
        Some(c) => format!("{} {} ({c})", e.prenom, e.nom),
        None => format!("{} {}", e.prenom, e.nom),
    }
}

#[component]
fn Proposition(p: PropositionAbsenceIaDto, etape: Option<(Uuid, i32)>) -> impl IntoView {
    let seul = (!p.a_choisir).then(|| p.eleves.first().map(|e| e.id.to_string()));
    let eleve = RwSignal::new(seul.flatten().unwrap_or_default());
    let appelant = RwSignal::new(String::new());
    let iso = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    let debut = RwSignal::new(iso(p.debut));
    let fin = RwSignal::new(iso(p.fin));
    let moment = RwSignal::new(p.moment.clone());
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let navigate = use_navigate();
    let preparer = move |_| {
        let b = demande(&Choix {
            eleve: &eleve.get(),
            appelant: &appelant.get(),
            debut: &debut.get(),
            fin: &fin.get(),
            moment: &moment.get(),
            motif: &motif.get(),
        });
        let b = match b {
            Ok(b) => b,
            Err(m) => {
                ecriture.erreur.set(Some(m.into()));
                return;
            }
        };
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            let client = session::client();
            let (carte, retour) = match etape {
                Some((plan, rang)) => (
                    client.ia_plan_preparer(plan, rang, &b.parametres).await,
                    format!("?plan={plan}"),
                ),
                None => (
                    client.ia_preparer_brouillon(&b).await.map(|r| r.id),
                    String::new(),
                ),
            };
            carte.map_err(super::modele::erreur_assistant).map(|id| {
                navigate(
                    &format!("/web/assistant/brouillons/{id}{retour}"),
                    Default::default(),
                );
                "Carte préparée : vérifiez-la avant de confirmer.".to_string()
            })
        });
    };
    let eleves = p.eleves.clone();
    let mut options_eleves = vec![(String::new(), "Choisir l'élève".to_string())];
    options_eleves.extend(
        p.eleves
            .iter()
            .map(|e| (e.id.to_string(), libelle_eleve(e))),
    );
    let mut motifs = vec![(String::new(), "Choisir le motif".to_string())];
    motifs.extend(p.motifs.iter().map(|m| (m.code.clone(), m.libelle.clone())));
    let moments = vec![
        ("journee".to_string(), "Journée entière".to_string()),
        ("matin".to_string(), "Matin".to_string()),
        ("apres_midi".to_string(), "Après-midi".to_string()),
    ];
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-proposition">
            <h2 id="ia-proposition">"Proposition à vérifier"</h2>
            <Selection id="ia-eleve".to_string() libelle="Élève".to_string() valeur=eleve options=options_eleves requis=true/>
            {move || {
                let choisi = eleve.get();
                let responsables = eleves
                    .iter()
                    .find(|e| e.id.to_string() == choisi)
                    .map(|e| e.appelants.clone())
                    .unwrap_or_default();
                if !choisi.is_empty() && responsables.is_empty() {
                    return view! {
                        <Alerte niveau=Niveau::Avertissement titre="Aucun responsable avec un compte pour cet élève : passez par l'écran des absences.".to_string()/>
                    }.into_any();
                }
                let mut options = vec![(String::new(), "Choisir le responsable".to_string())];
                options.extend(responsables.iter().map(|a| (a.id.to_string(), a.nom.clone())));
                view! {
                    <Selection id="ia-appelant".to_string() libelle="Qui prévient ?".to_string() valeur=appelant options=options requis=true/>
                }.into_any()
            }}
            <ChampTexte id="ia-debut".to_string() libelle="Du".to_string() valeur=debut genre="date" requis=true/>
            <ChampTexte id="ia-fin".to_string() libelle="Au".to_string() valeur=fin genre="date" requis=true/>
            <Selection id="ia-moment".to_string() libelle="Durée".to_string() valeur=moment options=moments requis=true/>
            <Selection id="ia-motif".to_string() libelle="Motif".to_string() valeur=motif options=motifs requis=true/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(preparer)>
                "Préparer la confirmation"
            </Bouton>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choix<'a>(debut: &'a str, fin: &'a str, moment: &'a str, motif: &'a str) -> Choix<'a> {
        Choix {
            eleve: "00000000-0000-4000-8000-000000000001",
            appelant: "00000000-0000-4000-8000-000000000002",
            debut,
            fin,
            moment,
            motif,
        }
    }

    #[test]
    fn la_demande_est_complete_ou_dit_ce_qui_manque() {
        let ok = demande(&choix("2026-12-29", "2026-12-29", "matin", "autre")).unwrap();
        assert_eq!(ok.commande, COMMANDE);
        assert_eq!(ok.parametres.len(), 6);
        assert!(demande(&choix("2026-12-29", "2026-12-29", "matin", "")).is_err());
        assert!(demande(&choix("", "2026-12-29", "journee", "autre")).is_err());
        assert!(demande(&choix("2026-12-29", "2026-12-30", "matin", "autre")).is_err());
    }
}
