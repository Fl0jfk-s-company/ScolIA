//! Retours de la DSN (RH18b, §34.6) : accusé de réception, bilan d'anomalies, CRM nominatif (taux de prélèvement à la source), CRM de
//! cotisations. Fonctions pures sur des retours **déjà lus** : la lecture des fichiers de retour attend leur format réel (RH18c, [NV]).
//! Chaque retour est rattaché à sa déclaration par l'empreinte du fichier déposé ; un retour d'une autre DSN est refusé.

use crate::date::Date;
use std::collections::HashMap;

/// Cycle de vie d'une déclaration (migration 2997, colonne `etat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatDsn {
    Generee,
    Controlee,
    Deposee,
    Acceptee,
    Rejetee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraviteRetour {
    Bloquante,
    NonBloquante,
    Information,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnomalieRetour {
    pub code: String,
    pub gravite: GraviteRetour,
    pub rubrique: String,
    /// Salarié concerné, par son identifiant interne (jamais le NIR).
    pub salarie: Option<String>,
}

/// Taux de prélèvement à la source d'un salarié (CRM nominatif). Taux en centièmes de pour cent : 1050 = 10,50 %.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TauxPas {
    pub salarie: String,
    pub taux_centiemes: i64,
    pub date_effet: Date,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CotisationRetour {
    pub organisme: String,
    pub code: String,
    pub montant_centimes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContenuRetour {
    Accuse {
        recu_le: Date,
        identifiant_depot: String,
    },
    Bilan {
        anomalies: Vec<AnomalieRetour>,
    },
    CrmNominatif {
        taux: Vec<TauxPas>,
    },
    CrmCotisations {
        cotisations: Vec<CotisationRetour>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retour {
    /// Empreinte (SHA-256) du fichier déposé auquel le retour répond.
    pub empreinte_declaration: String,
    pub recu_le: Date,
    pub contenu: ContenuRetour,
}

/// Tâche à créer pour la gestionnaire de paie. Aucune donnée personnelle dans `libelle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tache {
    pub libelle: String,
    pub echeance: Date,
    pub salarie: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurRetour {
    AutreDeclaration,
    EtatIncompatible { etat: EtatDsn },
    TauxHorsBornes,
    DateAvantDepot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    pub etat: EtatDsn,
    pub taches: Vec<Tache>,
    /// Taux PAS à enregistrer (source CRM) : déjà validés.
    pub taux_a_enregistrer: Vec<TauxPas>,
}

/// Dépôt manuel par la gestionnaire : `Controlee` → `Deposee`, refusé avec une anomalie bloquante (R-RH55, vérifié par l'appelant
/// via `Fichier::deposable`).
pub fn deposer(etat: EtatDsn) -> Result<EtatDsn, ErreurRetour> {
    match etat {
        EtatDsn::Controlee => Ok(EtatDsn::Deposee),
        e => Err(ErreurRetour::EtatIncompatible { etat: e }),
    }
}

/// Applique un retour à une déclaration dans l'état `etat`. `empreinte` est celle de la déclaration ; `depose_le`, la date du dépôt.
pub fn appliquer(
    etat: EtatDsn,
    empreinte: &str,
    depose_le: Date,
    r: &Retour,
) -> Result<Application, ErreurRetour> {
    if r.empreinte_declaration != empreinte {
        return Err(ErreurRetour::AutreDeclaration);
    }
    if r.recu_le < depose_le {
        return Err(ErreurRetour::DateAvantDepot);
    }
    let mut app = Application {
        etat,
        taches: Vec::new(),
        taux_a_enregistrer: Vec::new(),
    };
    match &r.contenu {
        ContenuRetour::Accuse { .. } => {
            if etat != EtatDsn::Deposee {
                return Err(ErreurRetour::EtatIncompatible { etat });
            }
        }
        ContenuRetour::Bilan { anomalies } => {
            if etat != EtatDsn::Deposee {
                return Err(ErreurRetour::EtatIncompatible { etat });
            }
            let bloque = anomalies
                .iter()
                .any(|a| a.gravite == GraviteRetour::Bloquante);
            app.etat = if bloque {
                EtatDsn::Rejetee
            } else {
                EtatDsn::Acceptee
            };
            for a in anomalies
                .iter()
                .filter(|a| a.gravite != GraviteRetour::Information)
            {
                let (jours, prefixe) = if a.gravite == GraviteRetour::Bloquante {
                    (2, "Corriger et redéposer")
                } else {
                    (10, "Traiter")
                };
                app.taches.push(Tache {
                    libelle: format!(
                        "{prefixe} : anomalie {} sur la rubrique {}",
                        a.code, a.rubrique
                    ),
                    echeance: r.recu_le.ajouter_jours(jours),
                    salarie: a.salarie.clone(),
                });
            }
        }
        ContenuRetour::CrmNominatif { taux } => {
            if !matches!(etat, EtatDsn::Deposee | EtatDsn::Acceptee) {
                return Err(ErreurRetour::EtatIncompatible { etat });
            }
            if taux
                .iter()
                .any(|t| !(0..=10_000).contains(&t.taux_centiemes))
            {
                return Err(ErreurRetour::TauxHorsBornes);
            }
            app.taux_a_enregistrer = taux.clone();
        }
        ContenuRetour::CrmCotisations { .. } => {
            if !matches!(etat, EtatDsn::Deposee | EtatDsn::Acceptee) {
                return Err(ErreurRetour::EtatIncompatible { etat });
            }
        }
    }
    Ok(app)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceTaux {
    Crm,
    /// Grille de taux neutre (CGI 204 H III) : aucun taux reçu à cette date.
    Neutre,
}

/// Taux à appliquer à un salarié à la date `au` : le plus récent des taux reçus dont l'effet est antérieur ou égal ; sinon neutre.
pub fn taux_applicable(salarie: &str, au: Date, recus: &[TauxPas]) -> (Option<i64>, SourceTaux) {
    recus
        .iter()
        .filter(|t| t.salarie == salarie && t.date_effet <= au)
        .max_by_key(|t| t.date_effet)
        .map_or((None, SourceTaux::Neutre), |t| {
            (Some(t.taux_centiemes), SourceTaux::Crm)
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcartCotisation {
    pub organisme: String,
    pub code: String,
    pub declare_centimes: i64,
    pub retenu_centimes: i64,
}

/// Compare les cotisations agrégées déclarées (organisme, code, montant) à celles retenues par les organismes (CRM de cotisations).
pub fn ecarts_cotisations(
    declarees: &[CotisationRetour],
    retenues: &[CotisationRetour],
) -> Vec<EcartCotisation> {
    let mut m: HashMap<(String, String), (i64, i64)> = HashMap::new();
    for c in declarees {
        m.entry((c.organisme.clone(), c.code.clone()))
            .or_default()
            .0 += c.montant_centimes;
    }
    for c in retenues {
        m.entry((c.organisme.clone(), c.code.clone()))
            .or_default()
            .1 += c.montant_centimes;
    }
    let mut v: Vec<EcartCotisation> = m
        .into_iter()
        .filter(|(_, (a, b))| a != b)
        .map(|((organisme, code), (a, b))| EcartCotisation {
            organisme,
            code,
            declare_centimes: a,
            retenu_centimes: b,
        })
        .collect();
    v.sort_by(|x, y| (&x.organisme, &x.code).cmp(&(&y.organisme, &y.code)));
    v
}
