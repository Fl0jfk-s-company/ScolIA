//! Trouver un créneau commun (socle 19, lot AG2) : choisir des collègues, puis soit chercher les plages où tous sont
//! libres, soit vérifier qui est libre à une heure donnée. Le serveur calcule d'après l'emploi du temps, sans motif.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::{DisponibilitePersonne, PlageCommune};
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

/// Recherche de créneau commun : bornes du serveur (2 à 20 personnes, 28 jours au plus).
pub fn composer_commun(
    nb: usize,
    du: &str,
    au: &str,
    duree: &str,
) -> Result<(NaiveDate, NaiveDate, i64), String> {
    if !(2..=20).contains(&nb) {
        return Err("Choisissez de 2 à 20 personnes.".into());
    }
    let du: NaiveDate = du
        .parse()
        .map_err(|_| "Indiquez le premier jour.".to_string())?;
    let au: NaiveDate = au
        .parse()
        .map_err(|_| "Indiquez le dernier jour.".to_string())?;
    if au < du || (au - du).num_days() >= 28 {
        return Err("La période va de 1 à 28 jours.".into());
    }
    let duree: i64 = duree
        .parse()
        .map_err(|_| "Indiquez la durée.".to_string())?;
    Ok((du, au, duree))
}

/// Vérification d'une heure : 1 à 60 personnes.
pub fn composer_dispo(
    nb: usize,
    jour: &str,
    debut: &str,
    fin: &str,
) -> Result<(NaiveDate, NaiveTime, NaiveTime), String> {
    if !(1..=60).contains(&nb) {
        return Err("Choisissez de 1 à 60 personnes.".into());
    }
    let jour: NaiveDate = jour.parse().map_err(|_| "Indiquez le jour.".to_string())?;
    let heure = |t: &str| {
        NaiveTime::parse_from_str(t, "%H:%M").map_err(|_| "Indiquez les heures.".to_string())
    };
    let (d, f) = (heure(debut)?, heure(fin)?);
    if f <= d {
        return Err("La fin doit suivre le début.".into());
    }
    Ok((jour, d, f))
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "libre" => "Libre",
        "occupe" => "Occupé",
        _ => "Non communiqué",
    }
}

#[component]
pub fn PageCreneauCommun() -> impl IntoView {
    let ctx = session::use_session();
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    view! {
        <Title text="Trouver un créneau commun"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Trouver un créneau commun".to_string()
            sous_titre="D'après l'emploi du temps : libre ou occupé, jamais le motif.".to_string()
        />
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des collègues…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                // Santé et social : occupation protégée, non proposés. « Moi » en tête.
                let mut personnes: Vec<(Uuid, String)> = Vec::new();
                if let Some(s) = ctx.securite.get_untracked() {
                    personnes.push((s.user_id, "Moi".to_string()));
                }
                for c in l {
                    if !matches!(c.role.as_str(), "infirmerie" | "psy") && personnes.iter().all(|(id, _)| *id != c.user_id) {
                        personnes.push((c.user_id, c.nom));
                    }
                }
                view! { <Recherche personnes=personnes/> }.into_any()
            }
        }}
    }
}

#[component]
fn Recherche(personnes: Vec<(Uuid, String)>) -> impl IntoView {
    let coches: Vec<(Uuid, String, RwSignal<bool>)> = personnes
        .into_iter()
        .map(|(id, nom)| (id, nom, RwSignal::new(false)))
        .collect();
    let coches = StoredValue::new(coches);
    let choisies = move || {
        coches.with_value(|l| {
            l.iter()
                .filter(|(_, _, c)| c.get_untracked())
                .map(|(id, _, _)| *id)
                .collect::<Vec<_>>()
        })
    };
    let nom_de = move |id: Uuid| {
        coches.with_value(|l| {
            l.iter()
                .find(|(i, _, _)| *i == id)
                .map(|(_, n, _)| n.clone())
        })
    };
    let filtre = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let duree = RwSignal::new("60".to_string());
    let jour = RwSignal::new(String::new());
    let h_debut = RwSignal::new("17:00".to_string());
    let h_fin = RwSignal::new("18:00".to_string());
    let erreur = RwSignal::new(None::<String>);
    let plages = RwSignal::new(None::<Vec<PlageCommune>>);
    let dispos = RwSignal::new(None::<Vec<DisponibilitePersonne>>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let durees: Vec<(String, String)> = [
        ("30", "30 minutes"),
        ("60", "1 heure"),
        ("90", "1 h 30"),
        ("120", "2 heures"),
    ]
    .iter()
    .map(|(v, l)| (v.to_string(), l.to_string()))
    .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
        <ChampTexte id="cre-filtre" libelle="Filtrer les collègues par nom" valeur=filtre/>
        <fieldset class="agd-sources">
            <legend>"Participants"</legend>
            {coches.get_value().into_iter().map(|(id, nom, coche)| {
                let minuscule = nom.to_lowercase();
                view! {
                    <div hidden=move || !minuscule.contains(&filtre.get().trim().to_lowercase())>
                        <Case id=format!("cre-{id}") libelle=nom coche=coche/>
                    </div>
                }
            }).collect_view()}
        </fieldset>

        <form on:submit=move |ev| {
            ev.prevent_default();
            let ids = choisies();
            match composer_commun(ids.len(), &du.get_untracked(), &au.get_untracked(), &duree.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok((d, a, min)) => {
                    erreur.set(None);
                    plages.set(None);
                    ecriture.lancer(async move {
                        let v = session::client().agenda_creneau_commun(&ids, d, a, min).await?;
                        plages.set(Some(v));
                        Ok("Recherche terminée.".to_string())
                    });
                }
            }
        }>
            <h2>"Chercher un créneau libre pour tous"</h2>
            <ChampTexte id="cre-du" libelle="Du" genre="date" valeur=du requis=true/>
            <ChampTexte id="cre-au" libelle="Au (28 jours au plus)" genre="date" valeur=au requis=true/>
            <Selection id="cre-duree" libelle="Durée" valeur=duree options=durees/>
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Chercher"</Bouton>
        </form>
        {move || plages.get().map(|l| if l.is_empty() {
            view! { <EtatVide titre="Aucun créneau commun" message="Élargissez la période, réduisez la durée ou le nombre de personnes."/> }.into_any()
        } else {
            view! {
                <ul class="agd-elements">
                    {l.into_iter().map(|p| view! {
                        <li class="agd-element">{format!("{} : {}–{}", date_longue(p.jour), p.debut.format("%H:%M"), p.fin.format("%H:%M"))}</li>
                    }).collect_view()}
                </ul>
            }.into_any()
        })}

        <form on:submit=move |ev| {
            ev.prevent_default();
            let ids = choisies();
            match composer_dispo(ids.len(), &jour.get_untracked(), &h_debut.get_untracked(), &h_fin.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok((j, d, f)) => {
                    erreur.set(None);
                    dispos.set(None);
                    ecriture.lancer(async move {
                        let v = session::client().agenda_disponibilites(&ids, j, d, f).await?;
                        dispos.set(Some(v));
                        Ok("Vérification terminée.".to_string())
                    });
                }
            }
        }>
            <h2>"Qui est libre à une heure donnée ?"</h2>
            <ChampTexte id="cre-jour" libelle="Jour" genre="date" valeur=jour requis=true/>
            <ChampTexte id="cre-h-debut" libelle="De" genre="time" valeur=h_debut requis=true/>
            <ChampTexte id="cre-h-fin" libelle="À" genre="time" valeur=h_fin requis=true/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Vérifier"</Bouton>
        </form>
        {move || dispos.get().map(|l| view! {
            <ul class="agd-elements">
                {l.into_iter().map(|d| {
                    let nom = nom_de(d.user_id).or(d.nom).unwrap_or_else(|| "(sans nom)".to_string());
                    view! { <li class="agd-element">{format!("{nom} : {}", libelle_etat(&d.etat))}</li> }
                }).collect_view()}
            </ul>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bornes_de_la_recherche() {
        assert!(composer_commun(1, "2026-01-05", "2026-01-09", "60").is_err());
        assert!(composer_commun(2, "2026-01-05", "2026-02-09", "60").is_err());
        assert!(composer_commun(2, "2026-01-05", "2026-01-09", "60").is_ok());
        assert!(composer_dispo(1, "2026-01-05", "10:00", "09:00").is_err());
        assert!(composer_dispo(1, "2026-01-05", "09:00", "10:00").is_ok());
        assert_eq!(libelle_etat("non_communique"), "Non communiqué");
    }
}
