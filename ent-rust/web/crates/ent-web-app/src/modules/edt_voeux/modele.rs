//! Modèle d'écran de la campagne de vœux (pur, testé en natif). Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_types::edt_voeux::{
    CampagneVoeuxDto, DemandePlageDto, NouvelleCampagneVoeuxBody, VoeuEdtBody, VoeuEdtDto,
};
use uuid::Uuid;

use crate::modules::edt_atelier::modele::JOURS;

/// Toutes les natures acceptées par le serveur : (code, libellé).
pub const NATURES: [(&str, &str); 11] = [
    ("indisponibilite", "Indisponibilité"),
    ("demi_journee_libre", "Demi-journée libre"),
    ("pas_premiere_heure", "Pas de première heure"),
    ("pas_derniere_heure", "Pas de dernière heure"),
    (
        "regrouper_jours",
        "Regrouper les cours sur un nombre de jours",
    ),
    ("trous_max", "Limiter les trous"),
    ("pause", "Pause minimale"),
    ("salle_preferee", "Salle préférée"),
    ("rcd_disponibilite", "Disponible pour remplacer (RCD)"),
    ("aucun", "Rien à demander"),
    ("autre", "Autre souhait"),
];

pub const MOTIFS: [(&str, &str); 5] = [
    ("service_partage", "Service partagé entre établissements"),
    ("temps_partiel", "Temps partiel"),
    ("decharge", "Décharge"),
    ("formation", "Formation"),
    ("autre", "Autre (à arbitrer)"),
];

pub const DEMI_JOURNEES: [(&str, &str); 2] = [("matin", "Matin"), ("apres_midi", "Après-midi")];

pub const PRIORITES: [(&str, &str); 5] = [
    ("1", "1 (le plus important)"),
    ("2", "2"),
    ("3", "3"),
    ("4", "4"),
    ("5", "5 (le moins important)"),
];

fn libelle(table: &[(&'static str, &'static str)], code: &str) -> &'static str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("autre", |(_, l)| *l)
}

pub fn libelle_nature(code: &str) -> &'static str {
    libelle(&NATURES, code)
}

pub fn libelle_arbitrage(code: &str) -> &'static str {
    match code {
        "accepte_dur" => "accepté (impératif)",
        "souple" => "retenu comme souhait",
        "refuse" => "refusé",
        _ => "en attente",
    }
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "brouillon",
        "ouverte" => "ouverte",
        "close" => "close",
        _ => "inconnu",
    }
}

pub fn libelle_satisfaction(code: &str) -> String {
    match code {
        "satisfait" => "respecté".to_string(),
        "partiel" => "respecté en partie".to_string(),
        "non_satisfait" => "non respecté".to_string(),
        autre => autre.replace('_', " "),
    }
}

/// Champs utiles à une nature ; les autres ne sont ni affichés ni envoyés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Champs {
    pub jour: bool,
    pub demi: bool,
    pub creneaux: bool,
    pub valeur: bool,
    pub salle: bool,
    pub motif: bool,
    /// Priorité et commentaire (sans objet pour « rien à demander »).
    pub details: bool,
}

pub fn champs(nature: &str) -> Champs {
    let mut c = Champs {
        details: nature != "aucun",
        ..Champs::default()
    };
    match nature {
        "indisponibilite" => {
            (c.jour, c.demi, c.creneaux, c.motif) = (true, true, true, true);
        }
        "demi_journee_libre" => (c.jour, c.demi) = (true, true),
        "pas_premiere_heure" | "pas_derniere_heure" => c.jour = true,
        "regrouper_jours" | "trous_max" | "pause" => c.valeur = true,
        "salle_preferee" => c.salle = true,
        "rcd_disponibilite" => (c.jour, c.creneaux) = (true, true),
        "autre" => (c.jour, c.demi) = (true, true),
        _ => {}
    }
    c
}

/// Bornes et libellé du champ numérique d'une nature.
pub fn bornes_valeur(nature: &str) -> (i16, i16, &'static str) {
    match nature {
        "regrouper_jours" => (1, 7, "Nombre de jours de présence souhaité (1 à 7)"),
        "trous_max" => (0, 12, "Nombre de trous au plus par jour (0 à 12)"),
        _ => (1, 480, "Durée de la pause en minutes (1 à 480)"),
    }
}

/// Ne consomment pas le plafond : indisponibilité statutaire, RCD, « rien à demander ».
pub fn consomme_budget(nature: &str, motif: &str) -> bool {
    let statutaire = nature == "indisponibilite" && !motif.is_empty() && motif != "autre";
    !statutaire && nature != "rcd_disponibilite" && nature != "aucun"
}

pub fn budget_utilise(voeux: &[VoeuEdtDto], sauf: Option<Uuid>) -> usize {
    voeux
        .iter()
        .filter(|v| Some(v.id) != sauf)
        .filter(|v| !v.statutaire && v.nature != "rcd_disponibilite" && v.nature != "aucun")
        .count()
}

/// Saisie d'un vœu, telle que tapée.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saisie {
    pub nature: String,
    pub jour: String,
    pub demi: String,
    pub creneau: String,
    pub creneau_fin: String,
    pub valeur: String,
    pub salle: String,
    pub priorite: String,
    pub motif: String,
    pub commentaire: String,
}

impl Saisie {
    pub fn depuis(v: &VoeuEdtDto) -> Self {
        let texte = |o: &Option<String>| o.clone().unwrap_or_default();
        Saisie {
            nature: v.nature.clone(),
            jour: v.jour_semaine.map(|j| j.to_string()).unwrap_or_default(),
            demi: texte(&v.demi_journee),
            creneau: texte(&v.creneau_code),
            creneau_fin: texte(&v.creneau_fin_code),
            valeur: v.valeur.map(|x| x.to_string()).unwrap_or_default(),
            salle: v.salle_id.map(|x| x.to_string()).unwrap_or_default(),
            priorite: v.priorite.to_string(),
            motif: texte(&v.motif_code),
            commentaire: texte(&v.commentaire),
        }
    }
}

fn non_vide(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Corps envoyé, limité aux champs de la nature ; `Err` : ce qu'il reste à remplir.
pub fn corps(s: &Saisie) -> Result<VoeuEdtBody, String> {
    let n = s.nature.as_str();
    let c = champs(n);
    let mut b = VoeuEdtBody {
        nature: n.to_string(),
        ..VoeuEdtBody::default()
    };
    if c.jour {
        b.jour_semaine = s.jour.parse().ok();
    }
    if c.demi {
        b.demi_journee = non_vide(&s.demi);
    }
    if c.creneaux {
        b.creneau_code = non_vide(&s.creneau);
        b.creneau_fin_code = non_vide(&s.creneau_fin);
        if [&b.creneau_code, &b.creneau_fin_code]
            .into_iter()
            .flatten()
            .any(|x| x.chars().count() > 20)
        {
            return Err("Un créneau s'écrit en 20 caractères au plus.".into());
        }
    }
    if c.salle {
        b.salle_id = Uuid::parse_str(&s.salle).ok();
    }
    if c.motif {
        b.motif_code = non_vide(&s.motif);
    }
    if c.details {
        b.priorite = s.priorite.parse().ok();
        b.commentaire = non_vide(&s.commentaire);
        if b.commentaire
            .as_ref()
            .is_some_and(|t| t.chars().count() > 300)
        {
            return Err("Le commentaire est limité à 300 caractères.".into());
        }
    }
    if c.valeur {
        let (min, max, libelle) = bornes_valeur(n);
        b.valeur = s
            .valeur
            .trim()
            .parse()
            .ok()
            .filter(|v| (min..=max).contains(v));
        if b.valeur.is_none() {
            return Err(format!("Indiquez : {libelle}."));
        }
    }
    let manque = match n {
        "indisponibilite" if b.motif_code.is_none() => Some("le motif"),
        "indisponibilite" if b.jour_semaine.is_none() && b.demi_journee.is_none() => {
            Some("le jour ou la demi-journée")
        }
        "demi_journee_libre" if b.jour_semaine.is_none() || b.demi_journee.is_none() => {
            Some("le jour et la demi-journée")
        }
        "pas_premiere_heure" | "pas_derniere_heure" if b.jour_semaine.is_none() => Some("le jour"),
        "salle_preferee" if b.salle_id.is_none() => Some("la salle"),
        "rcd_disponibilite" if b.jour_semaine.is_none() || b.creneau_code.is_none() => {
            Some("le jour et le créneau")
        }
        "autre" if b.commentaire.is_none() => Some("votre souhait en commentaire"),
        _ => None,
    };
    match manque {
        Some(m) => Err(format!("Indiquez {m}.")),
        None => Ok(b),
    }
}

pub fn jour(j: i16) -> &'static str {
    usize::try_from(j - 1)
        .ok()
        .and_then(|i| JOURS.get(i))
        .copied()
        .unwrap_or("jour inconnu")
}

/// Une ligne lisible : nature puis précisions.
pub fn resume(v: &VoeuEdtDto, salles: &[(Uuid, String)]) -> String {
    let mut p = Vec::new();
    if let Some(j) = v.jour_semaine {
        p.push(jour(j).to_string());
    }
    if let Some(d) = v.demi_journee.as_deref() {
        p.push(libelle(&DEMI_JOURNEES, d).to_lowercase());
    }
    match (&v.creneau_code, &v.creneau_fin_code) {
        (Some(a), Some(b)) => p.push(format!("créneaux {a} à {b}")),
        (Some(a), None) => p.push(format!("créneau {a}")),
        _ => {}
    }
    if let Some(x) = v.valeur {
        p.push(match v.nature.as_str() {
            "regrouper_jours" => format!("{x} jour(s)"),
            "pause" => format!("{x} minutes"),
            _ => format!("{x} au plus"),
        });
    }
    if let Some(s) = v.salle_id {
        p.push(
            salles
                .iter()
                .find(|x| x.0 == s)
                .map_or_else(|| "salle inconnue".to_string(), |x| x.1.clone()),
        );
    }
    if let Some(m) = v.motif_code.as_deref() {
        p.push(libelle(&MOTIFS, m).to_lowercase());
    }
    let n = libelle_nature(&v.nature);
    if p.is_empty() {
        n.to_string()
    } else {
        format!("{n} : {}", p.join(", "))
    }
}

pub fn ligne_plage(p: &DemandePlageDto) -> String {
    let mut t = vec![p.jour_semaine.map_or("Tous les jours", jour).to_string()];
    if let Some(d) = p.demi_journee.as_deref() {
        t.push(libelle(&DEMI_JOURNEES, d).to_lowercase());
    }
    if let Some(c) = &p.creneau_code {
        t.push(format!("créneau {c}"));
    }
    format!(
        "{} ({}) : {} demande(s)",
        t.join(", "),
        libelle_nature(&p.nature).to_lowercase(),
        p.nb
    )
}

/// Campagne affichée d'abord : l'ouverte, sinon la plus récente (la liste l'est déjà).
pub fn campagne_par_defaut(l: &[CampagneVoeuxDto]) -> String {
    l.iter()
        .find(|c| c.etat == "ouverte")
        .or(l.first())
        .map(|c| c.id.to_string())
        .unwrap_or_default()
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Corps de création d'une campagne ; le plafond vide laisse le défaut du serveur (5).
pub fn corps_campagne(
    annee: &str,
    libelle: &str,
    consignes: &str,
    plafond: &str,
    limite: &str,
) -> Result<NouvelleCampagneVoeuxBody, String> {
    let annee_id = Uuid::parse_str(annee).map_err(|_| "Choisissez l'année.".to_string())?;
    let libelle = non_vide(libelle).ok_or("Donnez un intitulé à la campagne.")?;
    if libelle.chars().count() > 160 {
        return Err("L'intitulé est limité à 160 caractères.".into());
    }
    let consignes = non_vide(consignes);
    if consignes.as_ref().is_some_and(|t| t.chars().count() > 600) {
        return Err("Les consignes sont limitées à 600 caractères.".into());
    }
    let plafond = match non_vide(plafond) {
        None => None,
        Some(t) => Some(
            t.parse::<i16>()
                .ok()
                .filter(|p| (1..=20).contains(p))
                .ok_or("Le plafond va de 1 à 20.")?,
        ),
    };
    Ok(NouvelleCampagneVoeuxBody {
        annee_id,
        libelle,
        consignes,
        plafond,
        limite_le: NaiveDate::parse_from_str(limite, "%Y-%m-%d").ok(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie(nature: &str) -> Saisie {
        Saisie {
            nature: nature.into(),
            jour: "3".into(),
            demi: "matin".into(),
            creneau: "M2".into(),
            valeur: "4".into(),
            salle: Uuid::nil().to_string(),
            priorite: "2".into(),
            motif: "temps_partiel".into(),
            commentaire: "souhait".into(),
            ..Saisie::default()
        }
    }

    #[test]
    fn chaque_nature_n_envoie_que_ses_champs() {
        for (n, _) in NATURES {
            let b = corps(&saisie(n)).unwrap();
            let c = champs(n);
            assert_eq!(b.jour_semaine.is_some(), c.jour, "{n}");
            assert_eq!(b.valeur.is_some(), c.valeur, "{n}");
            assert_eq!(b.salle_id.is_some(), c.salle, "{n}");
            assert_eq!(b.motif_code.is_some(), c.motif, "{n}");
            assert_eq!(b.priorite.is_some(), c.details, "{n}");
        }
    }

    #[test]
    fn les_manques_sont_signales() {
        let mut s = saisie("indisponibilite");
        s.motif = String::new();
        assert!(corps(&s).is_err());
        let mut s = saisie("regrouper_jours");
        s.valeur = "9".into();
        assert!(corps(&s).is_err());
        let mut s = saisie("rcd_disponibilite");
        s.creneau = " ".into();
        assert!(corps(&s).is_err());
        let mut s = saisie("autre");
        s.commentaire = "a".repeat(301);
        assert!(corps(&s).is_err());
    }

    #[test]
    fn le_plafond_ignore_statutaire_rcd_et_aucun() {
        assert!(consomme_budget("indisponibilite", "autre"));
        assert!(!consomme_budget("indisponibilite", "decharge"));
        assert!(!consomme_budget("rcd_disponibilite", ""));
        assert!(!consomme_budget("aucun", ""));
        assert!(consomme_budget("pause", ""));
    }

    #[test]
    fn campagne_controlee() {
        let a = Uuid::nil().to_string();
        assert!(corps_campagne(&a, " ", "", "", "").is_err());
        assert!(corps_campagne(&a, "Rentrée", "", "30", "").is_err());
        let b = corps_campagne(&a, " Rentrée ", "", "", "2026-05-01").unwrap();
        assert_eq!(b.libelle, "Rentrée");
        assert_eq!(b.plafond, None);
        assert_eq!(b.limite_le.map(date_fr).as_deref(), Some("01/05/2026"));
    }
}
