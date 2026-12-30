//! Questions du quotidien : cours d'un jour, salles libres, menu de la cantine, feuille de semaine. Chacune passe par le
//! service de l'écran correspondant, donc avec ses droits ; aucune ne lit de donnée d'élève.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Timelike};
use serde_json::json;
use uuid::Uuid;

use crate::copilote::{Perimetre, ReponseCopilote};
use crate::copilote_garde::{ClasseResolue, CAP_SALLES, COPILOTE_PLAFOND_LISTE};
use crate::edt_admin::CibleEdt;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};

type Reponse = Result<(ReponseCopilote, i64), EntDbError>;

fn simple(intention: &str, question: &str, texte: impl Into<String>, total: usize) -> Reponse {
    let total = i64::try_from(total).unwrap_or(i64::MAX);
    Ok((
        ReponseCopilote::new(intention, question, texte, json!({ "total": total })),
        total,
    ))
}

fn refus(intention: &str, question: &str) -> Reponse {
    Ok((ReponseCopilote::refus(intention, question), 0))
}

pub(crate) fn date_fr(j: NaiveDate) -> String {
    const JOURS: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    format!(
        "{} {}",
        JOURS[j.weekday().num_days_from_monday() as usize],
        j.format("%d/%m")
    )
}

fn h(t: NaiveTime) -> String {
    format!("{} h {:02}", t.hour(), t.minute())
}

impl PgEnt {
    pub(crate) async fn copilote_edt(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
        demain: bool,
    ) -> Reponse {
        const I: &str = "emploi_du_temps";
        let jour = if demain {
            jour + Duration::days(1)
        } else {
            jour
        };
        let (cible, de_qui) = match perimetre {
            Perimetre::Classe(texte) => match self
                .copilote_resoudre_classe(etab, texte, jour)
                .await?
            {
                ClasseResolue::Une { id, code } => (CibleEdt::Classe(id), format!("de la {code}")),
                ClasseResolue::Aucune => {
                    return simple(
                        I,
                        question,
                        format!("Je ne trouve pas la classe « {texte} » cette année."),
                        0,
                    )
                }
                ClasseResolue::Ambigue(choix) => {
                    let codes: Vec<String> = choix.into_iter().map(|c| c.1).collect();
                    return simple(
                        I,
                        question,
                        format!(
                            "Plusieurs classes correspondent : {}. Précisez laquelle.",
                            codes.join(", ")
                        ),
                        0,
                    );
                }
            },
            Perimetre::Etablissement => (CibleEdt::Personnel(user), "de vos cours".to_string()),
            _ => {
                return simple(
                    I,
                    question,
                    "Précisez la classe (ex. : « emploi du temps de la 3B demain »).",
                    0,
                )
            }
        };
        let a = Acteur {
            etablissement_id: etab,
            user_id: user,
            role,
        };
        let semaine = match self.edt_semaine(&a, cible, jour).await {
            Ok(s) => s,
            Err(EntDbError::Forbidden) => return refus(I, question),
            Err(e) => return Err(e),
        };
        if let Some(f) = semaine.jours_fermes.iter().find(|f| f.jour == jour) {
            return simple(
                I,
                question,
                format!(
                    "Le {}, l'établissement est fermé ({}).",
                    date_fr(jour),
                    f.libelle
                ),
                0,
            );
        }
        let mut seances: Vec<_> = semaine
            .seances
            .into_iter()
            .filter(|s| s.jour == jour)
            .collect();
        seances.sort_by(|a, b| (a.heure_debut, &a.classe).cmp(&(b.heure_debut, &b.classe)));
        if seances.is_empty() {
            return simple(
                I,
                question,
                format!(
                    "Aucun cours à l'emploi du temps {de_qui} le {}.",
                    date_fr(jour)
                ),
                0,
            );
        }
        let lignes: Vec<String> = seances
            .iter()
            .take(COPILOTE_PLAFOND_LISTE)
            .map(|s| {
                let mut l = format!("{} {}", h(s.heure_debut), s.matiere_libelle);
                if matches!(perimetre, Perimetre::Etablissement) {
                    l.push_str(&format!(" avec la {}", s.classe));
                }
                if let Some(salle) = s.salle.as_deref().filter(|x| !x.is_empty()) {
                    l.push_str(&format!(" en {salle}"));
                }
                // L'état seul : le motif d'une annulation reste dans l'écran de ceux qui peuvent le lire.
                if s.statut != "prevue" {
                    l.push_str(&format!(
                        " ({})",
                        s.statut
                            .replace("annulee", "annulé")
                            .replace("remplacee", "remplacé")
                            .replace("deplacee", "déplacé")
                            .replace("ajoutee", "ajouté")
                    ));
                }
                l
            })
            .collect();
        simple(
            I,
            question,
            format!(
                "Emploi du temps {de_qui}, {} : {}.",
                date_fr(jour),
                lignes.join(" ; ")
            ),
            seances.len(),
        )
    }

    pub(crate) async fn copilote_salles(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        demain: bool,
        heure: Option<u32>,
        places: Option<i32>,
    ) -> Reponse {
        const I: &str = "salles_libres";
        if !self
            .copilote_capacite_autorisee(etab, user, role, CAP_SALLES, false)
            .await?
        {
            return refus(I, question);
        }
        let jour = if demain {
            jour + Duration::days(1)
        } else {
            jour
        };
        let minutes = match heure {
            Some(m) => m,
            None if demain => {
                return simple(
                    I,
                    question,
                    "Précisez l'heure (ex. : « quelles salles sont libres demain à 14h ? »).",
                    0,
                )
            }
            None => {
                let t = PgEnt::maintenant_local().time();
                t.hour() * 60 + t.minute()
            }
        };
        // Un créneau d'une heure, borné à la fin de la journée.
        let a_minutes = |m: u32| NaiveTime::from_hms_opt(m / 60, m % 60, 0);
        let (Some(debut), Some(fin)) = (
            a_minutes(minutes.min(23 * 60 + 58)),
            a_minutes((minutes + 60).min(23 * 60 + 59)),
        ) else {
            return simple(I, question, "Je ne comprends pas cette heure.", 0);
        };
        let a = Acteur {
            etablissement_id: etab,
            user_id: user,
            role,
        };
        let q = ent_types::agenda::RechercheSalle {
            jour,
            heure_debut: debut,
            heure_fin: fin,
            capacite_min: places,
            type_salle: None,
        };
        let salles = match self.agenda_rechercher_salles(&a, q).await {
            Ok(v) => v,
            Err(EntDbError::Forbidden) => return refus(I, question),
            Err(e) => return Err(e),
        };
        let quand = format!("le {} de {} à {}", date_fr(jour), h(debut), h(fin));
        if salles.is_empty() {
            return simple(
                I,
                question,
                format!("Aucune salle réservable n'est libre {quand}."),
                0,
            );
        }
        let noms: Vec<String> = salles
            .iter()
            .take(COPILOTE_PLAFOND_LISTE)
            .map(|s| {
                let accord = if s.mode == "sur_validation" {
                    " (sur accord)"
                } else {
                    ""
                };
                match s.capacite {
                    Some(c) => format!("{} ({c} places){accord}", s.code),
                    None => format!("{}{accord}", s.code),
                }
            })
            .collect();
        // Une salle sans capacité saisie passe le filtre des places : le dire.
        let inconnues = salles.iter().filter(|s| s.capacite.is_none()).count();
        let reserve = match places {
            Some(p) if inconnues > 0 => format!(" Capacité non renseignée pour {inconnues} d'entre elles : vérifiez qu'elles tiennent {p} personnes."),
            _ => String::new(),
        };
        simple(
            I,
            question,
            format!(
                "{} salle(s) libre(s) {quand} : {}.{reserve}",
                salles.len(),
                noms.join(", ")
            ),
            salles.len(),
        )
    }

    pub(crate) async fn copilote_menu(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        demain: bool,
    ) -> Reponse {
        const I: &str = "menu_cantine";
        // Les familles lisent le menu sur leur écran ; le copilote, lui, reste au personnel.
        if !ent_auth::Role::parse(role).is_some_and(|r| r.is_staff()) {
            return refus(I, question);
        }
        let jour = if demain {
            jour + Duration::days(1)
        } else {
            jour
        };
        let menus = match self
            .list_menus_cantine_for_actor(etab, user, role, jour, jour)
            .await
        {
            Ok(v) => v,
            Err(EntDbError::Forbidden) => return refus(I, question),
            Err(e) => return Err(e),
        };
        // Un brouillon n'est pas « le menu » : seul le publié est annoncé.
        let Some(m) = menus.into_iter().find(|m| m.publie) else {
            return simple(
                I,
                question,
                format!("Aucun menu publié pour le {}.", date_fr(jour)),
                0,
            );
        };
        let plats: Vec<&str> = [m.entree.as_str(), m.plat.as_str(), m.dessert.as_str()]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        let notes = if m.notes.is_empty() {
            String::new()
        } else {
            format!(" {}", m.notes)
        };
        simple(
            I,
            question,
            format!("Menu du {} : {}.{notes}", date_fr(jour), plats.join(", ")),
            1,
        )
    }

    pub(crate) async fn copilote_programme(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        prochaine: bool,
    ) -> Reponse {
        const I: &str = "programme_semaine";
        // La feuille de semaine est ouverte à tout compte de l'établissement ; le copilote reste au personnel.
        if !ent_auth::Role::parse(role).is_some_and(|r| r.is_staff()) {
            return refus(I, question);
        }
        let lundi = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()))
            + Duration::days(if prochaine { 7 } else { 0 });
        let sources = ["semaine_etablissement".to_string()];
        let vue = self
            .agenda_vue(
                etab,
                user,
                role,
                lundi,
                lundi + Duration::days(6),
                &sources,
                None,
            )
            .await?;
        if !vue.sources_indisponibles.is_empty() {
            return simple(
                I,
                question,
                "La feuille de semaine ne peut pas être lue pour le moment.",
                0,
            );
        }
        if vue.elements.is_empty() {
            return simple(
                I,
                question,
                format!(
                    "Rien n'est inscrit sur la feuille de semaine du {}.",
                    lundi.format("%d/%m")
                ),
                0,
            );
        }
        let lignes: Vec<String> = vue
            .elements
            .iter()
            .take(COPILOTE_PLAFOND_LISTE)
            .map(|e| {
                let heure = e
                    .heure_debut
                    .map(|t| format!(" {}", h(t)))
                    .unwrap_or_default();
                let lieu = e
                    .lieu
                    .as_deref()
                    .filter(|x| !x.is_empty())
                    .map(|x| format!(" ({x})"))
                    .unwrap_or_default();
                let annule = if e.statut == "annule" {
                    " [annulé]"
                } else {
                    ""
                };
                format!("{}{heure} : {}{lieu}{annule}", date_fr(e.jour), e.titre)
            })
            .collect();
        simple(
            I,
            question,
            format!(
                "Semaine du {} : {}.",
                lundi.format("%d/%m"),
                lignes.join(" ; ")
            ),
            vue.elements.len(),
        )
    }
}
