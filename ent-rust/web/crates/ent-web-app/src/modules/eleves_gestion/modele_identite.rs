//! Logique d'écran pure du changement d'état civil, du nom d'usage et des identifiants (socle 2,
//! lots E2 et E3). Aucune règle métier : le serveur juge droits, dates, transitions et pièces.

use chrono::NaiveDate;
use ent_types::identite::{ChangerEtatCivilBody, DefinirUsageBody};
use ent_web_api::PieceEleve;
use uuid::Uuid;

use super::modele::{champs_identite, date, SaisieIdentite};

/// Motifs d'un changement réel d'état civil (liste fermée du serveur).
pub const MOTIFS_CHANGEMENT: [(&str, &str); 7] = [
    ("decision_etat_civil", "Décision d'état civil"),
    ("adoption", "Adoption"),
    ("changement_prenom", "Changement de prénom"),
    (
        "changement_mention_sexe",
        "Changement de la mention de sexe",
    ),
    ("reconnaissance", "Reconnaissance"),
    ("protection", "Protection de l'élève"),
    ("autre", "Autre (à préciser)"),
];

/// Motifs d'un nom ou prénom d'usage (facultatifs).
pub const MOTIFS_USAGE: [(&str, &str); 3] = [
    ("demande_famille", "Demande de la famille"),
    ("demande_eleve", "Demande de l'élève"),
    ("autre", "Autre (à préciser)"),
];

/// Motifs qui rendent la version sensible : la pièce déposée est alors restreinte.
pub fn motif_sensible(code: &str) -> bool {
    matches!(
        code,
        "adoption" | "changement_prenom" | "changement_mention_sexe" | "protection"
    )
}

fn non_vide(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Pièces utilisables comme justificatif : dossier administratif ou familial, hors santé.
pub fn pieces_admissibles(pieces: &[PieceEleve]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "Aucune pièce choisie".to_string())];
    o.extend(
        pieces
            .iter()
            .filter(|p| {
                matches!(p.tiroir.as_str(), "administratif" | "famille")
                    && p.confidentialite != "sante"
            })
            .map(|p| (p.id.to_string(), p.titre.clone())),
    );
    o
}

/// Pièces du dossier à lister, avec l'adresse à demander pour les seules pièces ouvrables par ce lecteur.
pub fn pieces_du_dossier(pieces: &[PieceEleve]) -> Vec<(uuid::Uuid, String, bool)> {
    pieces
        .iter()
        .map(|p| (p.id, p.titre.clone(), p.accessible))
        .collect()
}

/// Saisies d'un changement d'état civil (hors pièce, fournie ensuite).
#[derive(Clone, Debug, Default)]
pub struct SaisieChangement {
    pub identite: SaisieIdentite,
    pub effet_du: String,
    pub motif_code: String,
    pub motif: String,
}

/// Contrôles de saisie puis corps de la demande ; la pièce est ajoutée par [`avec_piece`].
pub fn preparer_changement(s: &SaisieChangement) -> Result<ChangerEtatCivilBody, String> {
    let champs = champs_identite(&s.identite).map_err(|m| m.replace("à corriger", "qui change"))?;
    if s.motif_code.is_empty() {
        return Err("Choisissez le motif du changement.".into());
    }
    let motif = non_vide(&s.motif);
    if s.motif_code == "autre" && motif.is_none() {
        return Err("Précisez le motif.".into());
    }
    let effet_du = date(&s.effet_du, "la date d'effet du changement")?;
    Ok(ChangerEtatCivilBody {
        champs,
        effet_du,
        motif_code: s.motif_code.clone(),
        motif,
        piece_document_id: Uuid::nil(),
        source: None,
    })
}

pub fn avec_piece(mut b: ChangerEtatCivilBody, piece: Uuid) -> ChangerEtatCivilBody {
    b.piece_document_id = piece;
    b
}

/// Saisies du nom et du prénom d'usage.
#[derive(Clone, Debug, Default)]
pub struct SaisieUsage {
    pub nom: String,
    pub retirer_nom: bool,
    pub prenom: String,
    pub retirer_prenom: bool,
    pub effet_du: String,
    pub motif_code: String,
    pub motif: String,
}

/// Champ vide = inchangé ; case « retirer » = `null`.
pub fn preparer_usage(s: &SaisieUsage) -> Result<DefinirUsageBody, String> {
    let champ = |saisie: &str, retirer: bool| {
        if retirer {
            Some(None)
        } else {
            non_vide(saisie).map(Some)
        }
    };
    let nom_usage = champ(&s.nom, s.retirer_nom);
    let prenom_usage = champ(&s.prenom, s.retirer_prenom);
    if nom_usage.is_none() && prenom_usage.is_none() {
        return Err("Saisissez un nom ou un prénom d'usage, ou demandez son retrait.".into());
    }
    let motif = non_vide(&s.motif);
    if s.motif_code == "autre" && motif.is_none() {
        return Err("Précisez le motif.".into());
    }
    let effet_du: Option<NaiveDate> = match non_vide(&s.effet_du) {
        Some(d) => Some(date(&d, "une date d'effet valide")?),
        None => None,
    };
    Ok(DefinirUsageBody {
        nom_usage,
        prenom_usage,
        effet_du,
        motif_code: non_vide(&s.motif_code),
        motif,
        piece_document_id: None,
        source: None,
    })
}

// ───────────────────────────── Identifiants ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geste {
    Confirmer,
    Contester,
    Revoquer,
}

impl Geste {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Confirmer => "Confirmer",
            Self::Contester => "Contester",
            Self::Revoquer => "Révoquer",
        }
    }

    pub fn motif_requis(self) -> bool {
        !matches!(self, Self::Confirmer)
    }

    /// Ce que le geste change, dit avant de le faire.
    pub fn explication(self) -> &'static str {
        match self {
            Self::Confirmer => "L'identifiant sera marqué comme vérifié : il pourra servir aux exports nationaux.",
            Self::Contester => "L'identifiant sera marqué comme contesté : il ne servira plus aux exports tant qu'il n'est pas confirmé.",
            Self::Revoquer => "La révocation est définitive : cet identifiant ne servira plus (un badge est refusé au portail et à la cantine). La ligne reste dans l'historique ; il faudra en enregistrer un nouveau.",
        }
    }
}

/// Gestes permis par le statut (le serveur reste juge de la transition).
pub fn gestes_possibles(statut: &str) -> Vec<Geste> {
    let mut g = Vec::new();
    if matches!(statut, "declare" | "a_verifier" | "conteste") {
        g.push(Geste::Confirmer);
    }
    if matches!(statut, "declare" | "a_verifier" | "confirme") {
        g.push(Geste::Contester);
    }
    if statut != "revoque" {
        g.push(Geste::Revoquer);
    }
    g
}

/// Le droit d'identifiants couvre tout ; le droit de badge ne couvre que les badges.
pub fn peut_ecrire(systeme: &str, identifiants: bool, badge: bool) -> bool {
    identifiants || (badge && systeme == "BADGE")
}

pub fn motif_identifiant(geste: Geste, texte: &str) -> Result<String, String> {
    let t = texte.trim();
    if geste.motif_requis() && t.is_empty() {
        return Err("Indiquez le motif.".into());
    }
    Ok(t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changement() -> SaisieChangement {
        SaisieChangement {
            identite: SaisieIdentite {
                nom_naissance: "Durand".into(),
                ..Default::default()
            },
            effet_du: "2026-09-01".into(),
            motif_code: "adoption".into(),
            motif: String::new(),
        }
    }

    #[test]
    fn un_changement_exige_champ_motif_et_date() {
        assert!(preparer_changement(&changement()).is_ok());
        let mut s = changement();
        s.identite = SaisieIdentite::default();
        assert!(preparer_changement(&s).is_err());
        let mut s = changement();
        s.effet_du.clear();
        assert!(preparer_changement(&s).is_err());
        let mut s = changement();
        s.motif_code = "autre".into();
        assert!(preparer_changement(&s).is_err());
    }

    #[test]
    fn l_usage_distingue_inchange_et_retrait() {
        let b = preparer_usage(&SaisieUsage {
            retirer_nom: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(b.nom_usage, Some(None));
        assert_eq!(b.prenom_usage, None);
        assert!(preparer_usage(&SaisieUsage::default()).is_err());
    }

    #[test]
    fn les_gestes_suivent_le_statut() {
        assert_eq!(gestes_possibles("revoque"), Vec::<Geste>::new());
        assert_eq!(
            gestes_possibles("confirme"),
            vec![Geste::Contester, Geste::Revoquer]
        );
        assert_eq!(
            gestes_possibles("conteste"),
            vec![Geste::Confirmer, Geste::Revoquer]
        );
        assert!(peut_ecrire("BADGE", false, true));
        assert!(!peut_ecrire("INE", false, true));
        assert!(motif_identifiant(Geste::Revoquer, " ").is_err());
        assert!(motif_identifiant(Geste::Confirmer, "").is_ok());
    }

    #[test]
    fn seules_les_pieces_administratives_ou_familiales_hors_sante() {
        let p = |tiroir: &str, conf: &str| PieceEleve {
            id: Uuid::nil(),
            titre: tiroir.into(),
            tiroir: tiroir.into(),
            confidentialite: conf.into(),
            accessible: true,
        };
        let o = pieces_admissibles(&[
            p("administratif", "standard"),
            p("sante", "sante"),
            p("famille", "sante"),
            p("scolaire", "standard"),
        ]);
        assert_eq!(o.len(), 2);
    }

    #[test]
    fn une_piece_du_dossier_se_rouvre_sauf_si_le_serveur_la_ferme() {
        let lue: Vec<PieceEleve> = serde_json::from_value(serde_json::json!([
            {"id": uuid::Uuid::nil(), "titre": "Acte", "tiroir": "administratif",
             "confidentialite": "standard", "accessible": true},
            {"id": uuid::Uuid::nil(), "titre": "Jugement", "tiroir": "administratif",
             "confidentialite": "restreint", "accessible": false}
        ]))
        .unwrap();
        let l = pieces_du_dossier(&lue);
        assert_eq!((l[0].1.as_str(), l[0].2), ("Acte", true));
        assert_eq!((l[1].1.as_str(), l[1].2), ("Jugement", false));
    }
}
