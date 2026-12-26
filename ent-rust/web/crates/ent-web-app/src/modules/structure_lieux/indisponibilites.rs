//! Salles indisponibles (travaux, examens, réquisition) et plages d'ouverture hebdomadaires d'une salle
//! (socle 5, lot S2). Heures saisies à l'heure de Paris ; le serveur décide des droits et signale les cours
//! de l'emploi du temps à déplacer.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use ent_types::structure::SalleDetailDto;
use ent_web_api::{Disponibilite, Indisponibilite};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, EtatVide, Niveau, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::Commun;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, lire_heure, paris_vers_utc};

const MOTIFS: [(&str, &str); 6] = [
    ("travaux", "Travaux"),
    ("examen", "Examen"),
    ("evenement", "Événement"),
    ("requisition", "Réquisition"),
    ("securite", "Sécurité"),
    ("autre", "Autre"),
];

const JOURS: [(&str, &str); 6] = [
    ("1", "Lundi"),
    ("2", "Mardi"),
    ("3", "Mercredi"),
    ("4", "Jeudi"),
    ("5", "Vendredi"),
    ("6", "Samedi"),
];

/// Date (« 2027-01-15 ») et heure (« 08:00 ») saisies, à l'heure de Paris.
pub fn instant(date: &str, heure: &str) -> Option<NaiveDateTime> {
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
    let h: NaiveTime = lire_heure(heure.trim())?;
    Some(d.and_time(h))
}

fn libelle_motif(code: &str) -> &'static str {
    MOTIFS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Autre")
}

fn nom_jour(j: i16) -> &'static str {
    JOURS
        .iter()
        .find(|(c, _)| c.parse::<i16>().ok() == Some(j))
        .map(|(_, l)| *l)
        .unwrap_or("Dimanche")
}

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, v)| (c.to_string(), v.to_string()))
        .collect()
}

#[component]
pub(super) fn SectionIndisponibilites(
    salles: Vec<SalleDetailDto>,
    commun: Commun,
    // Tenu par la page : la liste des salles se recharge après chaque écriture.
    salle: RwSignal<String>,
) -> impl IntoView {
    let mut choix = vec![(String::new(), "Choisir une salle…".to_string())];
    choix.extend(salles.iter().map(|s| (s.id.to_string(), s.code.clone())));
    let (du_j, du_h, au_j, au_h) = (
        RwSignal::new(String::new()),
        RwSignal::new("08:00".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new("18:00".to_string()),
    );
    let (motif, precision) = (
        RwSignal::new("travaux".to_string()),
        RwSignal::new(String::new()),
    );
    // Autres salles du même lot (examens, réquisition) : cochées une à une.
    let autres: Vec<(Uuid, String, RwSignal<bool>)> = salles
        .iter()
        .map(|s| (s.id, s.code.clone(), RwSignal::new(false)))
        .collect();
    let autres = StoredValue::new(autres);
    let (jour, debut, fin) = (
        RwSignal::new("1".to_string()),
        RwSignal::new("08:00".to_string()),
        RwSignal::new("18:00".to_string()),
    );
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.get();
        commun.ecriture.en_cours.get();
        let id = salle.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => {
                    let c = session::client();
                    Some((
                        c.indisponibilites_salle(id).await,
                        c.disponibilites_salle(id).await,
                    ))
                }
                None => None,
            }
        }
    });
    let ecriture = commun.ecriture;
    let declarer = move |_| {
        let Ok(id) = salle.get_untracked().parse::<Uuid>() else {
            ecriture
                .erreur
                .set(Some("Choisissez la salle.".to_string()));
            return;
        };
        let (Some(du), Some(au)) = (
            instant(&du_j.get_untracked(), &du_h.get_untracked()),
            instant(&au_j.get_untracked(), &au_h.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez le début et la fin.".to_string()));
            return;
        };
        if au <= du {
            ecriture
                .erreur
                .set(Some("La fin doit suivre le début.".to_string()));
            return;
        }
        let mut salles = vec![id];
        autres.with_value(|l| {
            salles.extend(
                l.iter()
                    .filter(|(i, _, c)| *i != id && c.get_untracked())
                    .map(|(i, _, _)| *i),
            )
        });
        let m = motif.get_untracked();
        let p = precision.get_untracked();
        ecriture.lancer(async move {
            let r = session::client()
                .declarer_indisponibilite(
                    &salles,
                    paris_vers_utc(du),
                    paris_vers_utc(au),
                    &m,
                    Some(p.trim()).filter(|p| !p.is_empty()),
                )
                .await?;
            version.try_update(|v| *v += 1);
            let n = r.indisponibilites.len();
            Ok(match r.creneaux_touches {
                0 => format!("{n} salle(s) indisponible(s) enregistrée(s)."),
                c => format!(
                    "{n} salle(s) indisponible(s) enregistrée(s). {c} créneau(x) d'emploi du temps à déplacer."
                ),
            })
        });
    };
    let ajouter_plage = move |_| {
        let (Ok(id), Ok(j), Some(d), Some(f)) = (
            salle.get_untracked().parse::<Uuid>(),
            jour.get_untracked().parse::<i16>(),
            lire_heure(&debut.get_untracked()),
            lire_heure(&fin.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez la salle et les heures.".to_string()));
            return;
        };
        ecriture.lancer(async move {
            session::client().ajouter_disponibilite(id, j, d, f).await?;
            version.try_update(|v| *v += 1);
            Ok("Plage d'ouverture ajoutée.".to_string())
        });
    };
    view! {
        <section class="stl-section" aria-labelledby="stl-indispo">
            <h2 id="stl-indispo" class="vs-section-titre">"Salles indisponibles et plages d'ouverture"</h2>
            <Selection id="stl-indispo-salle" libelle="Salle" valeur=salle options=choix/>
            {move || match donnees.get().flatten() {
                None => ().into_any(),
                Some((Ok(i), Ok(d))) => view! {
                    <ListeIndispo liste=i version=version commun=commun/>
                    <ListeDispo liste=d version=version commun=commun/>
                }.into_any(),
                Some((Err(e), _)) | Some((_, Err(e))) => view! {
                    <Alerte niveau=Niveau::Erreur titre=e.to_string()/>
                }.into_any(),
            }}
            {move || commun.gerer.get().then(|| view! {
                <h3>"Rendre indisponible"</h3>
                <ChampTexte id="stl-du" libelle="Du" valeur=du_j genre="date"/>
                <ChampTexte id="stl-du-h" libelle="à partir de" valeur=du_h genre="time"/>
                <ChampTexte id="stl-au" libelle="Au" valeur=au_j genre="date"/>
                <ChampTexte id="stl-au-h" libelle="jusqu'à" valeur=au_h genre="time"/>
                <Selection id="stl-motif" libelle="Motif" valeur=motif options=options(&MOTIFS)/>
                <ChampTexte id="stl-precision" libelle="Précision (facultatif)" valeur=precision/>
                <details>
                    <summary>"Aussi d'autres salles en même temps"</summary>
                    {autres.with_value(|l| l.iter().map(|(i, code, c)| view! {
                        <Case id=format!("stl-lot-{i}") libelle=code.clone() coche=*c/>
                    }).collect_view())}
                </details>
                <Bouton on_click=Callback::new(declarer) en_cours=ecriture.en_cours>"Enregistrer l'indisponibilité"</Bouton>
                <h3>"Ajouter une plage d'ouverture"</h3>
                <Selection id="stl-jour" libelle="Jour" valeur=jour options=options(&JOURS)/>
                <ChampTexte id="stl-debut" libelle="De" valeur=debut genre="time"/>
                <ChampTexte id="stl-fin" libelle="À" valeur=fin genre="time"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter_plage)>"Ajouter la plage"</Bouton>
            })}
        </section>
    }
}

#[component]
fn ListeIndispo(
    liste: Vec<Indisponibilite>,
    version: RwSignal<u32>,
    commun: Commun,
) -> impl IntoView {
    let ecriture = commun.ecriture;
    let actives: Vec<Indisponibilite> = liste
        .into_iter()
        .filter(|i| i.annulee_le.is_none())
        .collect();
    if actives.is_empty() {
        return view! { <EtatVide titre="Aucune indisponibilité" message="Cette salle n'a pas d'indisponibilité à venir."/> }.into_any();
    }
    view! {
        <ul>
            {actives.into_iter().map(|i| {
                let id = i.id;
                let lot = i.lot_id.is_some();
                view! {
                    <li>
                        {format!(
                            "{} : du {} au {}{}",
                            libelle_motif(&i.motif_code),
                            date_heure_paris(i.du),
                            date_heure_paris(i.au),
                            i.motif.map(|m| format!(" ({m})")).unwrap_or_default(),
                        )}
                        {move || commun.gerer.get().then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().annuler_indisponibilite(id, false).await?;
                                    version.try_update(|v| *v += 1);
                                    Ok("Indisponibilité annulée.".to_string())
                                });
                            })>"Annuler"</Bouton>
                            {lot.then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().annuler_indisponibilite(id, true).await?;
                                        version.try_update(|v| *v += 1);
                                        Ok("Indisponibilité annulée pour toutes les salles du lot.".to_string())
                                    });
                                })>"Annuler tout le lot"</Bouton>
                            })}
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn ListeDispo(liste: Vec<Disponibilite>, version: RwSignal<u32>, commun: Commun) -> impl IntoView {
    let ecriture = commun.ecriture;
    if liste.is_empty() {
        return view! { <p>"Aucune plage particulière : la salle suit les horaires de l'établissement."</p> }.into_any();
    }
    view! {
        <ul>
            {liste.into_iter().map(|d| {
                let id = d.id;
                view! {
                    <li>
                        {format!(
                            "{} de {} à {}",
                            nom_jour(d.jour_semaine),
                            d.heure_debut.format("%H:%M"),
                            d.heure_fin.format("%H:%M"),
                        )}
                        {move || commun.gerer.get().then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().annuler_disponibilite(id).await?;
                                    version.try_update(|v| *v += 1);
                                    Ok("Plage retirée.".to_string())
                                });
                            })>"Retirer"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_et_heure_saisies() {
        assert!(instant("2027-01-15", "08:00").is_some());
        assert!(instant("", "08:00").is_none());
        assert_eq!(libelle_motif("examen"), "Examen");
    }
}
