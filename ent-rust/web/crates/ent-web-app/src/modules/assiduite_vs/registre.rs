//! Registre d'appel (socle 12, lot AS11b, AS-193, RA-01) et export des absences d'un apprenti pour son employeur (AS-189,
//! RA-31). Le registre montre, par classe et par période de 31 jours au plus, ce que chaque appel a relevé, sans motif. La
//! consultation est ouverte à la vie scolaire, à la direction et au secrétariat ; l'export est réservé à la direction et au
//! secrétariat (le serveur décide). Aucun texte libre ne figure dans ces vues.

use chrono::{Duration, NaiveDate};
use ent_web_api::{adresse_export_employeur, adresse_registre_csv, LigneRegistreAppel};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::temps::aujourdhui;

/// « Présent », « Retard 7 min », « Localisé : infirmerie » ; un état inconnu est rendu tel quel.
pub fn libelle_ligne(l: &LigneRegistreAppel) -> String {
    let base = match l.etat.as_str() {
        "present" => "Présent",
        "absent" => "Absent",
        "retard" => "Retard",
        "localise" => "Localisé",
        "attendu_ailleurs" => "Attendu ailleurs",
        "present_dispense" => "Présent, dispensé de pratique",
        "non_pointe" => "Non pointé",
        autre => autre,
    };
    match (l.minutes_retard, l.lieu_code.as_deref()) {
        (Some(m), _) => format!("{base} {m} min"),
        (None, Some(lieu)) if l.etat != "attendu_ailleurs" => format!("{base} : {lieu}"),
        _ => base.to_string(),
    }
}

/// « 08:00–09:00 » ; une heure absente est omise.
pub fn libelle_heures(l: &LigneRegistreAppel) -> String {
    match (l.heure_debut.as_deref(), l.heure_fin.as_deref()) {
        (Some(d), Some(f)) => format!("{d}–{f}"),
        (Some(d), None) => d.to_string(),
        _ => String::new(),
    }
}

#[component]
pub fn PageRegistreAppel() -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let du = RwSignal::new((aujourdhui() - Duration::days(6)).to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let requete = RwSignal::new(None::<(String, NaiveDate, NaiveDate)>);
    let liste = LocalResource::new(move || {
        let r = requete.get();
        async move {
            match r {
                None => Ok(None),
                Some((c, d, f)) => crate::noyau::session::client()
                    .registre_appel(&c, d, f)
                    .await
                    .map(Some),
            }
        }
    });
    let afficher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c = classe.get_untracked();
        let (d, f) = (
            NaiveDate::parse_from_str(&du.get_untracked(), "%Y-%m-%d"),
            NaiveDate::parse_from_str(&au.get_untracked(), "%Y-%m-%d"),
        );
        match (c.trim().is_empty(), d, f) {
            (false, Ok(d), Ok(f)) if f >= d && (f - d).num_days() < 31 => {
                erreur.set(None);
                requete.set(Some((c.trim().to_string(), d, f)));
            }
            _ => erreur.set(Some(
                "Indiquez la classe et une période de 31 jours au plus.".into(),
            )),
        }
    };
    view! {
        <Title text="Registre d'appel"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Registre d'appel".to_string()
            sous_titre="Ce que chaque appel a relevé, classe par classe. Aucun motif n'y figure.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <form on:submit=afficher novalidate=true>
            <ChampTexte id="reg-classe" libelle="Classe (ex. 4B)" valeur=classe requis=true/>
            <ChampTexte id="reg-du" libelle="Du" valeur=du genre="date" requis=true/>
            <ChampTexte id="reg-au" libelle="Au" valeur=au genre="date" requis=true/>
            {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true>"Afficher le registre"</Bouton>
        </form>
        {move || match (liste.get(), requete.get()) {
            (None, _) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            (Some(Ok(None)), _) => ().into_any(),
            (Some(Ok(Some(l))), _) if l.is_empty() => view! { <EtatVide titre="Aucun appel" message="Aucun appel n'a été fait pour cette classe sur cette période."/> }.into_any(),
            (Some(Ok(Some(l))), Some((c, d, f))) => {
                let lien = adresse_registre_csv(&c, d, f);
                view! {
                    <p>
                        <a class="ui-btn ui-btn--secondaire" href=lien download="registre-appel.csv">"Exporter en CSV"</a>
                        <span class="texte-attenue">" Export réservé à la direction et au secrétariat."</span>
                    </p>
                    <table class="jvs-tableau"><caption class="ui-sr">"Registre d'appel"</caption>
                        <thead><tr><th scope="col">"Jour"</th><th scope="col">"Heures"</th><th scope="col">"Matière"</th><th scope="col">"Élève"</th><th scope="col">"Relevé"</th><th scope="col">"Appel"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|r| view! {
                                <tr>
                                    <td>{r.jour.format("%d/%m/%Y").to_string()}</td>
                                    <td>{libelle_heures(&r)}</td>
                                    <td>{r.matiere.clone().unwrap_or_default()}</td>
                                    <td>{r.eleve_nom.clone()}</td>
                                    <td>{libelle_ligne(&r)}</td>
                                    <td>{if r.etat_appel == "valide" { "validé" } else { "en cours" }}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }
            _ => ().into_any(),
        }}
        <h2 class="vs-section-titre">"Absences d'un apprenti pour son employeur"</h2>
        <ExportEmployeur/>
        <super::gestes::FeuilleSecours/>
        <super::gestes::TracesExport/>
        <Alerte niveau=Niveau::Info titre="À savoir">
            <p>"Le registre d'appel se conserve dix ans. L'export pour l'employeur ne contient ni motif ni texte libre : seulement les demi-journées (justifiées ou non) et les retards, pour un élève sous contrat d'apprentissage."</p>
        </Alerte>
    }
}

#[component]
fn ExportEmployeur() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new((aujourdhui() - Duration::days(30)).to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    view! {
        {move || match eleve.get() {
            None => view! {
                <RechercheEleve
                    id="emp-eleve-q"
                    libelle="Apprenti (nom, prénom ou classe)"
                    action="Exporter les absences de"
                    on_choisir=Callback::new(move |e| eleve.set(Some(e)))
                />
            }.into_any(),
            Some((id, nom)) => view! {
                <p><strong>{nom}</strong> " " <a href="#" on:click=move |ev| { ev.prevent_default(); eleve.set(None); }>"Changer d'élève"</a></p>
                <ChampTexte id="emp-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="emp-au" libelle="Au" valeur=au genre="date"/>
                {move || {
                    let (d, f) = (
                        NaiveDate::parse_from_str(&du.get(), "%Y-%m-%d"),
                        NaiveDate::parse_from_str(&au.get(), "%Y-%m-%d"),
                    );
                    match (d, f) {
                        (Ok(d), Ok(f)) if f >= d => view! {
                            <a class="ui-btn ui-btn--secondaire" href=adresse_export_employeur(id, d, f) download="absences-apprenti.csv">"Exporter en CSV"</a>
                        }.into_any(),
                        _ => view! { <p class="texte-attenue">"Indiquez une période valable."</p> }.into_any(),
                    }
                }}
            }.into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(etat: &str, minutes: Option<i32>, lieu: Option<&str>) -> LigneRegistreAppel {
        LigneRegistreAppel {
            jour: NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
            heure_debut: Some("08:00".into()),
            heure_fin: Some("09:00".into()),
            classe: "4B".into(),
            matiere: Some("EPS".into()),
            type_activite: "cours".into(),
            etat_appel: "valide".into(),
            eleve_nom: "Léa".into(),
            etat: etat.into(),
            minutes_retard: minutes,
            lieu_code: lieu.map(String::from),
        }
    }

    #[test]
    fn le_releve_se_lit() {
        assert_eq!(libelle_ligne(&ligne("absent", None, None)), "Absent");
        assert_eq!(
            libelle_ligne(&ligne("retard", Some(7), None)),
            "Retard 7 min"
        );
        assert_eq!(
            libelle_ligne(&ligne("localise", None, Some("infirmerie"))),
            "Localisé : infirmerie"
        );
        assert_eq!(
            libelle_ligne(&ligne("attendu_ailleurs", None, Some("sortie"))),
            "Attendu ailleurs"
        );
        assert_eq!(libelle_heures(&ligne("present", None, None)), "08:00–09:00");
    }
}
