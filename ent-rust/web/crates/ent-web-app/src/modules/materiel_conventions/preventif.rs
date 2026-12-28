//! Entretien préventif récurrent : chaque plan crée une demande d'intervention à l'approche de son échéance.

use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::date;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_types::materiel_conventions::*;

#[component]
pub fn Preventif() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().preventif_tableau().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <section aria-labelledby="prev-titre">
            <h2 id="prev-titre" class="vs-section-titre">"Entretien préventif"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'entretien…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(t)) => view! { <Plans t=t ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Plans(t: PreventifTableauDto, ecriture: Ecriture) -> impl IntoView {
    let s = |v: &str| RwSignal::new(v.to_string());
    let (nom, bien, lieu, periode, prochaine, qui, consigne) =
        (s(""), s(""), s(""), s("365"), s(""), s(""), s(""));
    let erreur = RwSignal::new(None::<String>);
    let avec = |vide: &str, l: &[ConventionsChoixDto]| -> Vec<(String, String)> {
        std::iter::once((String::new(), vide.to_string()))
            .chain(l.iter().map(|x| (x.id.to_string(), x.libelle.clone())))
            .collect()
    };
    let biens = avec("Aucun bien (lieu seulement)", &t.biens);
    let personnes = avec("Personne en particulier", &t.personnes);
    view! {
        {t.plans.is_empty().then(|| view! { <p class="texte-attenue">"Aucun entretien programmé."</p> })}
        <ul class="voy-liste voy-liste--simple">
            {t.plans.into_iter().map(|p| view! { <Plan p=p ecriture=ecriture/> }).collect_view()}
        </ul>
        <details class="fiche-urgence__actions">
            <summary>"Programmer un entretien"</summary>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <ChampTexte id="prev-nom" libelle="Entretien" valeur=nom/>
            <Selection id="prev-bien" libelle="Bien concerné" valeur=bien options=biens/>
            <ChampTexte id="prev-lieu" libelle="Ou lieu" valeur=lieu/>
            <ChampTexte id="prev-periode" libelle="Tous les (jours)" valeur=periode genre="number"/>
            <ChampTexte id="prev-date" libelle="Prochaine échéance" valeur=prochaine genre="date"/>
            <Selection id="prev-qui" libelle="Prévenir" valeur=qui options=personnes/>
            <ZoneTexte id="prev-consigne" libelle="Consigne" valeur=consigne/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (Ok(periodicite_jours), Some(prochaine_le)) = (periode.get_untracked().trim().parse::<i32>(), date(&prochaine.get_untracked()))
                else {
                    erreur.set(Some("Indiquez le rythme et la prochaine échéance.".into()));
                    return;
                };
                erreur.set(None);
                let x = PreventifSaisieDto {
                    libelle: nom.get_untracked(),
                    bien_id: Uuid::parse_str(&bien.get_untracked()).ok(),
                    lieu_libelle: Some(lieu.get_untracked()).filter(|l| !l.trim().is_empty()),
                    periodicite_jours,
                    prochaine_le,
                    responsable_user_id: Uuid::parse_str(&qui.get_untracked()).ok(),
                    consigne: Some(consigne.get_untracked()).filter(|l| !l.trim().is_empty()),
                };
                ecriture.lancer(async move {
                    session::client().preventif_creer(&x).await?;
                    Ok("Entretien programmé.".to_string())
                })
            })>"Programmer"</Bouton>
        </details>
    }
}

#[component]
fn Plan(p: PreventifDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let version = p.version;
    let actif = p.actif;
    let prochaine_le = p.prochaine_le;
    let periode = RwSignal::new(p.periodicite_jours.to_string());
    let prochaine = RwSignal::new(prochaine_le.format("%Y-%m-%d").to_string());
    let periode_actuelle = p.periodicite_jours;
    let texte = format!(
        "{} · {} · tous les {} jours · prochaine le {}{}{}",
        p.libelle,
        p.bien_libelle
            .clone()
            .or_else(|| p.lieu_libelle.clone())
            .unwrap_or_default(),
        p.periodicite_jours,
        prochaine_le.format("%d/%m/%Y"),
        if p.en_attente {
            " · demande en cours"
        } else {
            ""
        },
        if actif { "" } else { " · arrêté" }
    );
    let envoyer = move |actif: bool| {
        let x = PreventifModifDto {
            version,
            periodicite_jours: periode
                .get_untracked()
                .trim()
                .parse()
                .unwrap_or(periode_actuelle),
            prochaine_le: date(&prochaine.get_untracked()).unwrap_or(prochaine_le),
            actif,
        };
        ecriture.lancer(async move {
            session::client().preventif_modifier(id, &x).await?;
            Ok("Entretien mis à jour.".to_string())
        })
    };
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <details class="fiche-urgence__actions">
                <summary>"Modifier"</summary>
                <ChampTexte id=format!("prev-p-{id}") libelle="Tous les (jours)" valeur=periode genre="number"/>
                <ChampTexte id=format!("prev-d-{id}") libelle="Prochaine échéance" valeur=prochaine genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(actif))>"Enregistrer"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(!actif))>{if actif { "Arrêter" } else { "Reprendre" }}</Bouton>
            </details>
        </li>
    }
}
