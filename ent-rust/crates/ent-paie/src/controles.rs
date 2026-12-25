//! Contrôles automatiques avant validation de la paie (RHP-286, §34.3). Un contrôle **bloquant** empêche la validation du bulletin ;
//! un **avertissement** demande à la gestionnaire de lever ou de motiver l'anomalie (RHP-287).

use crate::calcul::calculer;
use crate::catalogue as rub;
use crate::montant::{rapport, UN};
use crate::referentiel::Referentiel;
use crate::types::*;

/// Ce que le moteur ne sait pas seul : le bulletin précédent, la situation du salarié, l'état de la paie du mois.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContexteControle {
    pub net_precedent_centimes: Option<i64>,
    /// Seuil de variation du net (S-4930) en millionièmes ; 0 : pas de contrôle de variation.
    pub seuil_variation_pm: i64,
    pub variation_expliquee: bool,
    /// Mois consécutifs sans taux de prélèvement à la source reçu.
    pub mois_sans_taux_pas: u32,
    pub sorti_avant_periode: bool,
    pub deja_calcule: bool,
    /// Relecture d'un bulletin conservé : le référentiel ne contient que les valeurs lues par le calcul, pas celles que
    /// seuls les contrôles lisent (minimum conventionnel). Ne pas signaler leur absence : ce ne serait pas une anomalie du bulletin.
    pub rejeu: bool,
}

/// Valeurs du référentiel qui manqueraient à ce calcul (RHP-286 : « rubrique sans paramètre valide à la date »), toutes recensées.
pub fn parametres_manquants(e: &Entrees, r: &Referentiel) -> Vec<(String, String)> {
    match calculer(e, r, &Cumuls::vides(e.periode.annee)) {
        Err(ErreurCalcul::ParametresAbsents(v)) => v,
        _ => Vec::new(),
    }
}

pub fn controler(
    e: &Entrees,
    b: &Bulletin,
    r: &Referentiel,
    ctx: &ContexteControle,
) -> Vec<Anomalie> {
    let mut a = Vec::new();
    let mut ajouter = |code: &'static str, gravite: Gravite, message: String| {
        a.push(Anomalie {
            code,
            gravite,
            message,
        })
    };
    let salarie_ordinaire = matches!(e.population, Population::NonCadre | Population::Cadre);

    if b.net_a_payer_centimes < 0 {
        ajouter(
            "net_negatif",
            Gravite::Bloquante,
            "net à payer négatif".to_string(),
        );
    }
    if let Some(smic) = r.get("smic_horaire", "") {
        if salarie_ordinaire
            && e.salaire_base_centimes > 0
            && rapport(e.salaire_base_centimes, 100, e.contrat_heures_centiemes) < smic.valeur
        {
            ajouter(
                "sous_smic",
                Gravite::Bloquante,
                "salaire horaire de base inférieur au SMIC".to_string(),
            );
        }
    }
    if salarie_ordinaire {
        if let Some(cl) = &e.classification {
            match (
                r.get("ccn_minimum_hierarchique", cl),
                r.get("heures_temps_plein_mensuelles", ""),
            ) {
                (Some(min), Some(tp)) => {
                    let equivalent = rapport(
                        e.salaire_base_centimes,
                        tp.valeur,
                        e.contrat_heures_centiemes,
                    );
                    if equivalent < min.valeur {
                        ajouter(
                            "sous_minimum_conventionnel",
                            Gravite::Bloquante,
                            format!(
                                "salaire de base inférieur au minimum de la classification {cl}"
                            ),
                        );
                    }
                }
                _ if ctx.rejeu => {}
                _ => ajouter(
                    "minimum_conventionnel_absent",
                    Gravite::Avertissement,
                    format!("minimum de la classification {cl} absent du référentiel"),
                ),
            }
        }
    }
    if let Some(c) = r.get("contingent_heures_sup", "") {
        if b.cumuls.get("heures_sup") > c.valeur {
            ajouter(
                "contingent_heures_sup",
                Gravite::Avertissement,
                "heures supplémentaires cumulées au-delà du contingent".to_string(),
            );
        }
    }
    if let Some(p) = ctx.net_precedent_centimes {
        if ctx.seuil_variation_pm > 0 && p > 0 && !ctx.variation_expliquee {
            let ecart = (b.net_a_payer_centimes - p).abs();
            if rapport(ecart, UN, p) > ctx.seuil_variation_pm {
                ajouter(
                    "variation_du_net",
                    Gravite::Avertissement,
                    "variation du net au-delà du seuil sans variable explicative".to_string(),
                );
            }
        }
    }
    let a_ligne = |code: &str| b.lignes.iter().any(|l| l.rubrique == code);
    if e.couvert_prevoyance
        && e.population != Population::StagiaireGratifie
        && !a_ligne(rub::PREVOYANCE)
    {
        ajouter(
            "prevoyance_absente",
            Gravite::Bloquante,
            "salarié couvert sans cotisation de prévoyance".to_string(),
        );
    }
    if e.couvert_mutuelle
        && e.population != Population::StagiaireGratifie
        && !a_ligne(rub::MUTUELLE)
    {
        ajouter(
            "mutuelle_absente",
            Gravite::Bloquante,
            "salarié couvert sans cotisation de complémentaire santé".to_string(),
        );
    }
    if e.taux_pas_pm.is_none() && ctx.mois_sans_taux_pas > 2 {
        ajouter(
            "taux_pas_absent",
            Gravite::Avertissement,
            "aucun taux de prélèvement à la source reçu depuis plus de 2 mois (grille neutre appliquée)"
                .to_string(),
        );
    }
    if b.cumuls.get("brut") < b.brut_centimes {
        ajouter(
            "cumul_incoherent",
            Gravite::Bloquante,
            "cumul annuel du brut inférieur au brut du mois".to_string(),
        );
    }
    if ctx.sorti_avant_periode {
        ajouter(
            "salarie_sorti_paye",
            Gravite::Bloquante,
            "salarié sorti avant la période payé".to_string(),
        );
    }
    if ctx.deja_calcule {
        ajouter(
            "double_paie",
            Gravite::Bloquante,
            "un bulletin existe déjà pour ce salarié et ce mois".to_string(),
        );
    }
    a.sort();
    a
}

/// Vrai si au moins une anomalie est bloquante : le bulletin ne peut pas être validé.
pub fn bloque(anomalies: &[Anomalie]) -> bool {
    anomalies.iter().any(|x| x.gravite == Gravite::Bloquante)
}
