//! Statistiques d'assiduité et rapport au conseil d'administration (socle 12, lot AS11b, AS-190, AS-191, RA-20). Par classe,
//! par niveau et par jour de la semaine ; **jamais un nom d'élève ni de professeur** (R-AS27). Le taux est le nombre de
//! demi-journées d'absence rapporté à l'effectif multiplié par les demi-journées où un appel a été validé. Le serveur décide
//! des droits (`assiduite.suivre`).

use chrono::{Datelike, NaiveDate};
use ent_web_api::StatistiquesAssiduite;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::temps::{aujourdhui, nom_jour};

/// « 2,5 % » ; sans base de calcul (aucun appel validé), « — ».
pub fn taux_texte(t: Option<f64>) -> String {
    match t {
        Some(v) => format!("{v:.1} %").replace('.', ","),
        None => "—".to_string(),
    }
}

/// 1er août de l'année scolaire qui contient `jour`.
pub fn rentree(jour: NaiveDate) -> NaiveDate {
    let an = if jour.month() >= 8 {
        jour.year()
    } else {
        jour.year() - 1
    };
    NaiveDate::from_ymd_opt(an, 8, 1).unwrap_or(jour)
}

/// Nom du jour (1 = lundi … 7 = dimanche).
pub fn jour_semaine(n: i32) -> &'static str {
    use chrono::Weekday::*;
    nom_jour([Mon, Tue, Wed, Thu, Fri, Sat, Sun][(n.clamp(1, 7) - 1) as usize])
}

#[component]
pub fn PageStatistiquesAssiduite() -> impl IntoView {
    let du = RwSignal::new(rentree(aujourdhui()).to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let requete = RwSignal::new(Some((rentree(aujourdhui()), aujourdhui())));
    let stats = LocalResource::new(move || {
        let r = requete.get();
        async move {
            match r {
                None => Ok(None),
                Some((d, f)) => crate::noyau::session::client()
                    .statistiques_assiduite(d, f)
                    .await
                    .map(Some),
            }
        }
    });
    let afficher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (d, f) = (
            NaiveDate::parse_from_str(&du.get_untracked(), "%Y-%m-%d"),
            NaiveDate::parse_from_str(&au.get_untracked(), "%Y-%m-%d"),
        );
        match (d, f) {
            (Ok(d), Ok(f)) if f >= d && (f - d).num_days() < 366 => {
                erreur.set(None);
                requete.set(Some((d, f)));
            }
            _ => erreur.set(Some(
                "Indiquez une période valable de 366 jours au plus.".into(),
            )),
        }
    };
    view! {
        <Title text="Statistiques d'assiduité"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Statistiques d'assiduité".to_string()
            sous_titre="Rapport au conseil d'administration : par classe, par niveau, par jour. Aucun nom n'y figure.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <form on:submit=afficher novalidate=true>
            <ChampTexte id="stat-du" libelle="Du" valeur=du genre="date" requis=true/>
            <ChampTexte id="stat-au" libelle="Au" valeur=au genre="date" requis=true/>
            {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true>"Afficher"</Bouton>
        </form>
        {move || match stats.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| stats.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(s))) if s.classes.is_empty() => view! { <EtatVide titre="Aucune classe" message="Aucun élève n'est rattaché à une classe."/> }.into_any(),
            Some(Ok(Some(s))) => vue(s).into_any(),
        }}
        <Alerte niveau=Niveau::Info titre="Comment lire le taux">
            <p>"Taux = demi-journées d'absence comptées ÷ (effectif × demi-journées où un appel a été validé pour la classe). Sans appel validé sur la période, le taux n'est pas calculé. Aucun classement nominatif n'est publié."</p>
        </Alerte>
    }
}

fn vue(s: StatistiquesAssiduite) -> impl IntoView {
    view! {
        <p>
            <strong>{taux_texte(s.taux)}</strong> " d'absentéisme sur la période · "
            {s.demi_journees_absence} " demi-journées d'absence dont " {s.dont_non_justifiees} " non justifiées · "
            {s.effectif} " élèves"
        </p>
        <h2 class="vs-section-titre">"Par niveau"</h2>
        <table class="jvs-tableau"><caption class="ui-sr">"Absences par niveau"</caption>
            <thead><tr><th scope="col">"Niveau"</th><th scope="col">"Effectif"</th><th scope="col">"Absences"</th><th scope="col">"Non justifiées"</th><th scope="col">"Taux"</th></tr></thead>
            <tbody>
                {s.niveaux.into_iter().map(|n| view! {
                    <tr><td>{n.niveau}</td><td>{n.effectif}</td><td>{n.demi_journees_absence}</td><td>{n.dont_non_justifiees}</td><td>{taux_texte(n.taux)}</td></tr>
                }).collect_view()}
            </tbody>
        </table>
        <h2 class="vs-section-titre">"Par classe"</h2>
        <table class="jvs-tableau"><caption class="ui-sr">"Absences par classe"</caption>
            <thead><tr><th scope="col">"Classe"</th><th scope="col">"Effectif"</th><th scope="col">"Demi-journées de classe"</th><th scope="col">"Absences"</th><th scope="col">"Non justifiées"</th><th scope="col">"Élèves concernés"</th><th scope="col">"Taux"</th></tr></thead>
            <tbody>
                {s.classes.into_iter().map(|c| view! {
                    <tr><td>{c.classe}</td><td>{c.effectif}</td><td>{c.demi_journees_classe}</td><td>{c.demi_journees_absence}</td><td>{c.dont_non_justifiees}</td><td>{c.eleves_concernes}</td><td>{taux_texte(c.taux)}</td></tr>
                }).collect_view()}
            </tbody>
        </table>
        <h2 class="vs-section-titre">"Par jour de la semaine"</h2>
        <table class="jvs-tableau"><caption class="ui-sr">"Absences par jour de la semaine"</caption>
            <thead><tr><th scope="col">"Jour"</th><th scope="col">"Matin"</th><th scope="col">"Après-midi"</th></tr></thead>
            <tbody>
                {s.jours.into_iter().map(|j| view! {
                    <tr><td>{jour_semaine(j.jour_semaine)}</td><td>{j.matin}</td><td>{j.apres_midi}</td></tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_taux_se_lit_en_francais() {
        assert_eq!(taux_texte(Some(2.5)), "2,5 %");
        assert_eq!(taux_texte(Some(0.0)), "0,0 %");
        assert_eq!(taux_texte(None), "—");
    }

    #[test]
    fn la_rentree_est_au_premier_aout() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        assert_eq!(rentree(d(2026, 12, 14)), d(2026, 8, 1));
        assert_eq!(rentree(d(2027, 3, 2)), d(2026, 8, 1));
        assert_eq!(rentree(d(2027, 8, 1)), d(2027, 8, 1));
    }

    #[test]
    fn les_jours_ont_un_nom() {
        assert_eq!(jour_semaine(1), "lundi");
        assert_eq!(jour_semaine(7), "dimanche");
    }
}
