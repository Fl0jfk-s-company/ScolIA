//! Socle 5, lot S3 : reprise du calendrier scolaire officiel depuis le fichier iCalendar publié par le
//! ministère (`Zone-A.ics`, `Zone-B.ics`, `Zone-C.ics`, Corse, outre-mer). L'établissement dépose le
//! fichier qu'il a téléchargé : rien n'est saisi à la main et rien ne part à l'extérieur.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime};
use serde::Serialize;

use super::structure_calendrier::{EvenementSaisie, LigneOfficielle};
use super::*;
use crate::ref_commun::Acteur;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeriodeIcs {
    pub libelle: String,
    pub du: NaiveDate,
    /// Absent pour le « début des vacances d'été » (le fichier n'en donne pas la fin).
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneImportIcs {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `ajoutee`, `deja_la` ou `hors_annee`.
    pub etat: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct RapportImportIcs {
    pub lignes: Vec<LigneImportIcs>,
    pub ajoutees: usize,
    pub ecrit: bool,
}

fn refus(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn date_ics(v: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v.get(..8)?, "%Y%m%d").ok()
}

/// Un événement d'un fichier iCalendar, pour la reprise dans l'agenda (X15).
#[derive(Debug, Clone, PartialEq)]
pub struct EvenementIcs {
    pub titre: String,
    pub description: Option<String>,
    pub lieu: Option<String>,
    pub debut: MomentIcs,
    pub fin: Option<MomentIcs>,
    /// Événement répété (`RRULE`) : il n'est pas repris à l'aveugle.
    pub repete: bool,
}

/// Date seule (journée entière), heure murale, ou heure universelle (suffixe `Z`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MomentIcs {
    Jour(NaiveDate),
    Local(NaiveDateTime),
    Utc(NaiveDateTime),
}

fn moment_ics(v: &str) -> Option<MomentIcs> {
    let v = v.trim();
    if v.len() == 8 {
        return date_ics(v).map(MomentIcs::Jour);
    }
    let utc = v.ends_with('Z');
    let h = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    Some(if utc {
        MomentIcs::Utc(h)
    } else {
        MomentIcs::Local(h)
    })
}

/// Lignes repliées : une ligne qui commence par une espace ou une tabulation prolonge la précédente.
fn deplier(texte: &str) -> Vec<String> {
    let mut lignes: Vec<String> = Vec::new();
    for l in texte.lines() {
        match (
            l.strip_prefix(' ').or_else(|| l.strip_prefix('\t')),
            lignes.last_mut(),
        ) {
            (Some(suite), Some(derniere)) => derniere.push_str(suite.trim_end_matches('\r')),
            _ => lignes.push(l.trim_end_matches('\r').to_string()),
        }
    }
    lignes
}

fn texte_ics(v: &str) -> String {
    v.replace("\\n", "\n")
        .replace("\\N", "\n")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
        .trim()
        .to_string()
}

pub fn lire_evenements_ics(texte: &str) -> Vec<EvenementIcs> {
    let mut sortie = Vec::new();
    let (mut titre, mut description, mut lieu, mut debut, mut fin, mut repete) =
        (String::new(), None, None, None, None, false);
    // Les rappels (VALARM) imbriqués dans un événement ont leur propre DESCRIPTION : on les saute.
    let mut rappel = false;
    for l in &deplier(texte) {
        let (nom, valeur) = l.split_once(':').unwrap_or((l, ""));
        let cle = nom.split(';').next().unwrap_or_default();
        if cle == "BEGIN" && valeur == "VALARM" {
            rappel = true;
        } else if cle == "END" && valeur == "VALARM" {
            rappel = false;
        }
        if rappel {
            continue;
        }
        match cle {
            "BEGIN" if valeur == "VEVENT" => {
                (titre, description, lieu, debut, fin, repete) =
                    (String::new(), None, None, None, None, false)
            }
            "SUMMARY" => titre = texte_ics(valeur),
            "DESCRIPTION" => description = Some(texte_ics(valeur)).filter(|v| !v.is_empty()),
            "LOCATION" => lieu = Some(texte_ics(valeur)).filter(|v| !v.is_empty()),
            "DTSTART" => debut = moment_ics(valeur),
            "DTEND" => fin = moment_ics(valeur),
            "RRULE" | "RECURRENCE-ID" => repete = true,
            "END" if valeur == "VEVENT" => {
                if let (false, Some(debut)) = (titre.is_empty(), debut) {
                    sortie.push(EvenementIcs {
                        titre: titre.clone(),
                        description: description.clone(),
                        lieu: lieu.clone(),
                        debut,
                        fin,
                        repete,
                    });
                }
            }
            _ => {}
        }
    }
    sortie
}

/// Lit les périodes de vacances et de pont d'un fichier iCalendar (`DTEND` exclu, RFC 5545).
pub fn lire_ics(texte: &str) -> Vec<PeriodeIcs> {
    let lignes = deplier(texte);
    let mut sortie = Vec::new();
    let (mut libelle, mut du, mut au) = (String::new(), None, None);
    for l in &lignes {
        let (nom, valeur) = l.split_once(':').unwrap_or((l, ""));
        match nom.split(';').next().unwrap_or_default() {
            "BEGIN" if valeur == "VEVENT" => (libelle, du, au) = (String::new(), None, None),
            "SUMMARY" => libelle = valeur.replace("\\,", ",").trim().to_string(),
            "DTSTART" => du = date_ics(valeur),
            "DTEND" => au = date_ics(valeur).and_then(|d| d.checked_sub_days(Days::new(1))),
            "END" if valeur == "VEVENT" => {
                let bas = libelle.to_lowercase();
                if let Some(du) = du {
                    if bas.contains("vacances") || bas.contains("pont") {
                        sortie.push(PeriodeIcs {
                            libelle: libelle.clone(),
                            du,
                            au: au.filter(|a| *a >= du),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    sortie.sort_by_key(|p| p.du);
    sortie
}

/// Lignes du référentiel officiel de la plateforme, à partir du même fichier.
pub fn lignes_officielles(
    texte: &str,
    zone: &str,
    annee_libelle: &str,
    source: &str,
    version: &str,
) -> Vec<LigneOfficielle> {
    lire_ics(texte)
        .into_iter()
        .map(|p| LigneOfficielle {
            zone: zone.to_string(),
            annee_libelle: annee_libelle.to_string(),
            type_ligne: if p.libelle.to_lowercase().contains("pont") {
                "pont_national"
            } else {
                "vacances"
            }
            .into(),
            // Le fichier ne donne pas la fin de l'été : jusqu'au 31 août.
            au: p.au.unwrap_or_else(|| {
                NaiveDate::from_ymd_opt(p.du.year(), 8, 31)
                    .filter(|f| *f >= p.du)
                    .unwrap_or(p.du)
            }),
            libelle: p.libelle,
            du: p.du,
            source: source.to_string(),
            source_version: version.to_string(),
        })
        .collect()
}

impl PgEnt {
    /// Aperçu (`apercu`) puis reprise : chaque période dans l'année choisie devient un événement du
    /// calendrier (origine « import »), sauf si une période de même nom y commence déjà. Rejouable.
    pub async fn structure_calendrier_importer_ics(
        &self,
        a: &Acteur<'_>,
        annee_id: uuid::Uuid,
        texte: &str,
        apercu: bool,
    ) -> Result<RapportImportIcs, EntDbError> {
        if texte.len() > 512 * 1024 {
            return Err(refus("fichier trop volumineux (512 Ko au plus)"));
        }
        let periodes = lire_ics(texte);
        if periodes.is_empty() {
            return Err(refus(
                "aucune période de vacances dans ce fichier : déposez le calendrier scolaire officiel au format .ics",
            ));
        }
        // Droit d'écriture exigé dès l'aperçu : l'écran ne s'ouvre qu'à la gestion du référentiel.
        self.exiger_referentiel(a, ent_auth::Action::ReferentielGerer)
            .await?;
        let existants = self
            .structure_calendrier_evenements(a, annee_id, None, false)
            .await?;
        let annee = self.structure_annee_bornes(a, annee_id).await?;
        let mut lignes = Vec::new();
        let mut ajoutees = 0;
        for p in periodes {
            let au = p.au.unwrap_or_else(|| {
                if p.libelle.to_lowercase().contains("été") {
                    annee.1.max(p.du)
                } else {
                    p.du
                }
            });
            let etat = if au < annee.0 || p.du > annee.1 {
                "hors_annee"
            } else if existants.iter().any(|e| {
                // Même premier jour : des vacances déjà adoptées ou saisies sous un autre nom ne se doublent pas.
                e.du == p.du
                    && (matches!(e.type_evenement.as_str(), "vacances" | "pont")
                        || e.libelle.to_lowercase() == p.libelle.to_lowercase())
            }) {
                "deja_la"
            } else {
                "ajoutee"
            };
            if etat == "ajoutee" {
                ajoutees += 1;
                if !apercu {
                    let pont = p.libelle.to_lowercase().contains("pont");
                    let r = self
                        .structure_calendrier_evenement_creer(
                            a,
                            EvenementSaisie {
                                annee_id,
                                type_evenement: if pont { "pont" } else { "vacances" }.into(),
                                libelle: p.libelle.clone(),
                                du: p.du,
                                au,
                                du_demi: None,
                                au_demi: None,
                                effet: None,
                                cibles: vec![],
                                publie_familles: true,
                                publie_personnels: false,
                                motif: None,
                                jour_reference: None,
                            },
                        )
                        .await?;
                    self.structure_calendrier_marquer_importe(a, r.evenement.id)
                        .await?;
                }
            }
            lignes.push(LigneImportIcs {
                libelle: p.libelle,
                du: p.du,
                au,
                etat,
            });
        }
        Ok(RapportImportIcs {
            lignes,
            ajoutees,
            ecrit: !apercu && ajoutees > 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_le_fichier_du_ministere() {
        let f = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261017\r\nDTEND;VALUE=DATE:20261102\r\nSUMMARY:Vacances de la \r\n Toussaint\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20270703\r\nSUMMARY:Début des Vacances d'Été\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260901\r\nSUMMARY:Rentrée scolaire des élèves\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let p = lire_ics(f);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].libelle, "Vacances de la Toussaint");
        assert_eq!(p[0].au, NaiveDate::from_ymd_opt(2026, 11, 1));
        assert_eq!(p[1].au, None);
    }
}
