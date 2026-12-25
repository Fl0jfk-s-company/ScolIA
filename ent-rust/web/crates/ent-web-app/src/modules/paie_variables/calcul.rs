//! Du mois arrêté au calcul de la paie (RH12c), dans le détail d'une période arrêtée : aperçu de ce qui reste à traiter, calcul, et
//! liaison des natures d'absence avec le traitement de paie. Le serveur reste l'autorité (droit `paie.calculer`, période arrêtée).

use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Traitements permis : (code, libellé).
pub const TRAITEMENTS: [(&str, &str); 3] = [
    ("non_remuneree", "Absence non rémunérée (retenue)"),
    (
        "arret",
        "Arrêt (retenue, maintien légal si la règle le prévoit)",
    ),
    (
        "sans_retenue",
        "Congé payé ou absence sans incidence (salaire maintenu)",
    ),
];

/// Méthodes de retenue : (code, libellé). Choix de l'employeur sur avis de l'expert paie (À CONFIRMER).
pub const METHODES: [(&str, &str); 3] = [
    ("heures_reelles", "Heures réelles"),
    ("jours_ouvres", "Jours ouvrés"),
    ("jours_calendaires", "Jours calendaires"),
];

/// Maintien de salaire : (code, libellé).
pub const MAINTIENS: [(&str, &str); 3] = [
    ("aucun", "Aucun maintien"),
    ("legal", "Maintien légal (d'après les arrêts déclarés)"),
    (
        "conventionnel",
        "Maintien conventionnel EPNL (valeurs à saisir au référentiel)",
    ),
];

pub fn libelle_maintien(code: &str) -> &'static str {
    match code {
        "legal" => "maintien légal",
        "conventionnel" => "maintien conventionnel",
        _ => "sans maintien",
    }
}

pub fn libelle_methode(code: &str) -> &'static str {
    METHODES
        .iter()
        .find(|t| t.0 == code)
        .map_or("Méthode inconnue", |t| t.1)
}

pub fn libelle_traitement(code: &str) -> &'static str {
    // Ancienne valeur encore présente dans les liaisons : le calcul la refuse.
    if code == "conge" {
        return "Congé (ancien réglage, à relier : le calcul le refuse)";
    }
    TRAITEMENTS
        .iter()
        .find(|t| t.0 == code)
        .map_or("Traitement inconnu", |t| t.1)
}

const NATURE_REFUSEE: &str =
    "Code de nature invalide : 2 à 60 minuscules, chiffres ou _, en commençant par une lettre.";

/// Nature saisie : minuscules, chiffres et `_`, 2 à 60 caractères, commençant par une lettre.
pub fn nature_valide(n: &str) -> bool {
    let n = n.trim();
    (2..=60).contains(&n.len())
        && n.starts_with(|c: char| c.is_ascii_lowercase())
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub fn phrase_pret(salaries: u32) -> String {
    match salaries {
        0 => "Aucune variable : le calcul partira avec les seuls éléments du contrat.".into(),
        1 => "Variables de 1 salarié prêtes pour le calcul.".into(),
        n => format!("Variables de {n} salariés prêtes pour le calcul."),
    }
}

#[component]
pub fn CalculDuMois(periode: Uuid, ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let apercu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_apercu_periode(periode).await }
    });
    let liaisons = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_liaisons_absence().await }
    });
    let nature = RwSignal::new(String::new());
    let traitement = RwSignal::new("non_remuneree".to_string());
    let lier = Callback::new(move |_| {
        let (n, t) = (nature.get_untracked(), traitement.get_untracked());
        if !nature_valide(&n) {
            ecriture.erreur.set(Some(NATURE_REFUSEE.into()));
            return;
        }
        nature.set(String::new());
        ecriture.lancer(async move {
            session::client()
                .paie_definir_liaison_absence(n.trim(), &t)
                .await?;
            version.update(|v| *v += 1);
            Ok("Nature d'absence liée.".to_string())
        });
    });
    let regles = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_regles_absence().await }
    });
    let nature_regle = RwSignal::new(String::new());
    let methode = RwSignal::new("heures_reelles".to_string());
    let maintien = RwSignal::new("aucun".to_string());
    let regler = Callback::new(move |_| {
        let (n, m, t) = (
            nature_regle.get_untracked(),
            methode.get_untracked(),
            maintien.get_untracked(),
        );
        if !nature_valide(&n) {
            ecriture.erreur.set(Some(NATURE_REFUSEE.into()));
            return;
        }
        nature_regle.set(String::new());
        ecriture.lancer(async move {
            session::client()
                .paie_definir_regle_absence(n.trim(), &m, &t)
                .await?;
            version.update(|v| *v += 1);
            Ok("Règle de la nature enregistrée.".to_string())
        });
    });
    let calculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let c = session::client().paie_calculer_periode(periode).await?;
            Ok(format!(
                "Calcul lancé : {} bulletin(s) à contrôler dans « Calculs de paie ».",
                c.bulletins.len()
            ))
        });
    });
    let options_methodes: Vec<(String, String)> = METHODES
        .iter()
        .map(|t| (t.0.to_string(), t.1.to_string()))
        .collect();
    let options_maintiens: Vec<(String, String)> = MAINTIENS
        .iter()
        .map(|t| (t.0.to_string(), t.1.to_string()))
        .collect();
    let options: Vec<(String, String)> = TRAITEMENTS
        .iter()
        .map(|t| (t.0.to_string(), t.1.to_string()))
        .collect();
    view! {
        <section class="rh-section" aria-labelledby="pv-calcul">
            <h3 id="pv-calcul" class="vs-section-titre">"Calculer la paie de ce mois"</h3>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=2 libelle="Contrôle avant le calcul…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                Some(Ok(a)) if a.blocages.is_empty() => view! {
                    <p>{phrase_pret(a.salaries_avec_variables)}</p>
                    <div class="rh-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=calculer>"Calculer la paie"</Bouton>
                    </div>
                }.into_any(),
                Some(Ok(a)) => view! {
                    <p>"Avant de calculer, il reste à traiter :"</p>
                    <ul class="rh-liste">
                        {a.blocages.into_iter().map(|b| view! { <li class="rh-carte">{b}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h4 class="vs-section-titre">"Natures d'absence et paie"</h4>
            {move || match liaisons.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des liaisons…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liaisons.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune liaison" message="Liez chaque nature d'absence du mois à son traitement de paie."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| view! {
                            <li class="rh-carte"><strong>{x.nature_code.clone()}</strong>" : "{libelle_traitement(&x.traitement)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="pv-nature" libelle="Nature d'absence (code du socle absences)" valeur=nature/>
            <Selection id="pv-traitement" libelle="Traitement de paie" valeur=traitement options=options requis=true/>
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=lier>"Lier cette nature"</Bouton>
            </div>
            <h4 class="vs-section-titre">"Retenue des absences en jours"</h4>
            <p class="texte-attenue">"Une absence comptée en jours n'est calculée que si sa nature a une méthode de retenue. À faire valider par l'expert paie."</p>
            {move || match regles.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des règles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune règle" message="Aucune méthode de retenue n'est encore choisie."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| view! {
                            <li class="rh-carte"><strong>{x.nature_code.clone()}</strong>" : "{libelle_methode(&x.methode_retenue)}" · "{libelle_maintien(&x.maintien)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="pv-nature-regle" libelle="Nature d'absence" valeur=nature_regle/>
            <Selection id="pv-methode" libelle="Méthode de retenue" valeur=methode options=options_methodes requis=true/>
            <Selection id="pv-maintien" libelle="Maintien de salaire" valeur=maintien options=options_maintiens requis=true/>
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=regler>"Enregistrer la règle"</Bouton>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natures_et_phrases() {
        assert!(nature_valide("maladie"));
        assert!(nature_valide("conges_payes"));
        assert!(!nature_valide("Maladie"));
        assert!(!nature_valide("a"));
        assert!(!nature_valide("1abc"));
        assert!(libelle_traitement("conge").contains("à relier"));
        assert!(libelle_traitement("sans_retenue").contains("salaire maintenu"));
        assert!(TRAITEMENTS.iter().all(|t| t.0 != "conge"));
        assert_eq!(libelle_methode("jours_ouvres"), "Jours ouvrés");
        assert_eq!(libelle_methode("x"), "Méthode inconnue");
        assert_eq!(libelle_maintien("conventionnel"), "maintien conventionnel");
        assert_eq!(libelle_maintien("aucun"), "sans maintien");
        assert_eq!(libelle_traitement("x"), "Traitement inconnu");
        assert!(phrase_pret(0).starts_with("Aucune"));
        assert_eq!(
            phrase_pret(3),
            "Variables de 3 salariés prêtes pour le calcul."
        );
    }
}
