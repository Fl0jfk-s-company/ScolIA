//! Signalements d'événements (RH18a, RR-35) : arrêt de travail (nature 04), reprise (05), fin de contrat de travail unique (07),
//! dans les 5 jours ouvrés. Rubriques S21.G00.60 et S21.G00.62 : voir `dictionnaire`.

use crate::controle::{controler_texte, nir_valide, siret_valide};
use crate::date::{est_ouvre, Date};
use crate::generation::{nettoyer, rubriques, texte_de};
use crate::types::{latin1, *};
use ent_paie::empreinte::sha256_hex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evenement {
    /// `motif` : table de la norme (01 maladie, 04 accident du travail…). Jamais de diagnostic (R-RH6).
    Arret {
        motif: String,
        dernier_jour_travaille: Date,
        fin_previsionnelle: Option<Date>,
        subrogation: bool,
    },
    Reprise {
        /// Motif de l'arrêt (`S21.G00.60.001`).
        motif: String,
        /// Motif de la reprise (`.011`) : `01` normale, `02` temps partiel thérapeutique.
        motif_reprise: String,
        dernier_jour_travaille: Date,
        date_reprise: Date,
        subrogation: bool,
    },
    FinContrat {
        date_fin: Date,
        /// Code de rupture de la table de la norme (3 chiffres).
        motif_rupture: String,
        dernier_jour_paye: Option<Date>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signalement {
    /// Enveloppe : logiciel, émetteur, établissement, mois du fait. Les organismes et versements sont ignorés.
    pub cadre: Declaration,
    /// Individu concerné (toutes ses données de versement sont ignorées).
    pub individu: Individu,
    /// Numéro du contrat concerné par l'événement.
    pub contrat: String,
    pub evenement: Evenement,
    pub connaissance: Date,
}

/// Dernier jour pour signaler : 5 jours ouvrés (ni week-end ni férié) après la connaissance (R-RH20).
pub fn delai_signalement(connaissance: Date) -> Date {
    let mut d = connaissance;
    let mut restants = 5;
    while restants > 0 {
        d = d.ajouter_jours(1);
        if est_ouvre(&d) {
            restants -= 1;
        }
    }
    d
}

fn code(e: &Evenement) -> &'static str {
    match e {
        Evenement::Arret { .. } => "04",
        Evenement::Reprise { .. } => "05",
        Evenement::FinContrat { .. } => "07",
    }
}

fn anomalie(c: &'static str, g: Gravite, r: &str, m: &str) -> Anomalie {
    Anomalie {
        code: c,
        gravite: g,
        rubrique: r.to_string(),
        ligne: None,
        message: m.to_string(),
    }
}

/// Génère et contrôle le fichier d'un signalement. `depot` : date prévue du dépôt, pour signaler un retard (non bloquant : il faut
/// déposer quand même).
pub fn generer_signalement(s: &Signalement, depot: Date) -> Fichier {
    let mut cadre = s.cadre.clone();
    cadre.organismes.clear();
    cadre.type_declaration = TypeDeclaration::Normale;
    cadre.ordre = 0;
    let mut ind = s.individu.clone();
    ind.bases.clear();
    ind.cotisations.clear();
    ind.versements.clear();
    ind.contrats.retain(|c| c.numero == s.contrat);
    cadre.individus = vec![ind.clone()];
    let mut l = rubriques(&cadre);
    for (n, v) in l.iter_mut() {
        if n == "S20.G00.05.001" {
            *v = code(&s.evenement).to_string();
        }
    }
    let mut ev: Vec<(String, String)> = Vec::new();
    let mut p = |n: &str, v: String| ev.push((n.to_string(), nettoyer(&v)));
    match &s.evenement {
        Evenement::Arret {
            motif,
            dernier_jour_travaille,
            fin_previsionnelle,
            subrogation,
        } => {
            p("S21.G00.60.001", motif.clone());
            p("S21.G00.60.002", dernier_jour_travaille.jjmmaaaa());
            if let Some(f) = fin_previsionnelle {
                p("S21.G00.60.003", f.jjmmaaaa());
            }
            p(
                "S21.G00.60.004",
                if *subrogation { "01" } else { "02" }.into(),
            );
        }
        Evenement::Reprise {
            motif,
            motif_reprise,
            dernier_jour_travaille,
            date_reprise,
            subrogation,
        } => {
            p("S21.G00.60.001", motif.clone());
            p("S21.G00.60.002", dernier_jour_travaille.jjmmaaaa());
            p(
                "S21.G00.60.004",
                if *subrogation { "01" } else { "02" }.into(),
            );
            p("S21.G00.60.010", date_reprise.jjmmaaaa());
            p("S21.G00.60.011", motif_reprise.clone());
        }
        Evenement::FinContrat {
            date_fin,
            motif_rupture,
            dernier_jour_paye,
        } => {
            p("S21.G00.62.001", date_fin.jjmmaaaa());
            p("S21.G00.62.002", motif_rupture.clone());
            if let Some(d) = dernier_jour_paye {
                p("S21.G00.62.006", d.jjmmaaaa());
            }
        }
    }
    l.extend(ev);
    let total = l.len() + 2;
    l.push(("S90.G00.90.001".into(), total.to_string()));
    l.push(("S90.G00.90.002".into(), "1".into()));
    let texte = texte_de(&l);

    let mut an = Vec::new();
    if !siret_valide(&cadre.etablissement.siren, &cadre.etablissement.nic) {
        an.push(anomalie(
            "SIRET_ETABLISSEMENT_INVALIDE",
            Gravite::Bloquante,
            "S21.G00.11.001",
            "SIRET de l'établissement invalide (clé de Luhn)",
        ));
    }
    if !nir_valide(&ind.nir) {
        an.push(anomalie(
            "NIR_CLE_INVALIDE",
            Gravite::NonBloquante,
            "S21.G00.30.001",
            "clé du NIR invalide : NIR provisoire ou erreur de saisie",
        ));
    }
    if ind.contrats.is_empty() {
        an.push(anomalie(
            "INDIVIDU_SANS_CONTRAT",
            Gravite::Bloquante,
            "S21.G00.40.009",
            "le contrat du signalement n'existe pas pour cet individu",
        ));
    }
    let debut = ind.contrats.first().map(|c| c.debut);
    match &s.evenement {
        Evenement::Arret {
            dernier_jour_travaille,
            fin_previsionnelle,
            ..
        } => {
            if let Some(f) = fin_previsionnelle {
                if f <= dernier_jour_travaille {
                    an.push(anomalie(
                        "ARRET_DATES",
                        Gravite::Bloquante,
                        "S21.G00.60.003",
                        "fin prévisionnelle non postérieure au dernier jour travaillé",
                    ));
                }
            }
            if debut.is_some_and(|d| *dernier_jour_travaille < d) {
                an.push(anomalie(
                    "ARRET_AVANT_CONTRAT",
                    Gravite::Bloquante,
                    "S21.G00.60.002",
                    "dernier jour travaillé avant le début du contrat",
                ));
            }
        }
        Evenement::Reprise {
            dernier_jour_travaille,
            date_reprise,
            ..
        } => {
            if date_reprise <= dernier_jour_travaille {
                an.push(anomalie(
                    "REPRISE_DATES",
                    Gravite::Bloquante,
                    "S21.G00.60.010",
                    "reprise non postérieure au dernier jour travaillé",
                ));
            }
        }
        Evenement::FinContrat {
            date_fin,
            dernier_jour_paye,
            ..
        } => {
            if debut.is_some_and(|d| *date_fin < d) {
                an.push(anomalie(
                    "FIN_AVANT_DEBUT",
                    Gravite::Bloquante,
                    "S21.G00.62.001",
                    "fin de contrat avant son début",
                ));
            }
            if dernier_jour_paye.is_some_and(|d| d > *date_fin) {
                an.push(anomalie(
                    "DERNIER_JOUR_PAYE",
                    Gravite::Bloquante,
                    "S21.G00.62.006",
                    "dernier jour payé après la fin du contrat",
                ));
            }
        }
    }
    if depot < s.connaissance {
        an.push(anomalie(
            "DEPOT_AVANT_CONNAISSANCE",
            Gravite::Bloquante,
            "-",
            "dépôt daté avant la connaissance de l'événement",
        ));
    }
    if depot > delai_signalement(s.connaissance) {
        an.push(anomalie(
            "SIGNALEMENT_EN_RETARD",
            Gravite::NonBloquante,
            "-",
            "délai de 5 jours ouvrés dépassé : déposer sans attendre et le motiver",
        ));
    }
    an.extend(controler_texte(&texte, cadre.norme));
    Fichier {
        empreinte: sha256_hex(&latin1(&texte)),
        nombre_rubriques: l.len(),
        texte,
        anomalies: an,
    }
}
