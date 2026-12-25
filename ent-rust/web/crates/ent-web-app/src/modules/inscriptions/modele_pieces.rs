//! Logique pure du contrôle des pièces et des accords des responsables (socle 3, lots I3 et I4) : libellés, tons et
//! construction des corps. Le serveur reste l'autorité ; aucun réseau, aucun Leptos.

use chrono::NaiveDate;
use ent_web_api::types_inscriptions_pieces::{
    AccordDto, AccordPapierBody, AccordsDossierDto, ControlePieceBody, DesaccordBody,
    DispenseAccordBody, LeverDesaccordBody, PieceAttendueDto,
};
use ent_web_ui::TonEtat;

pub const MOTIF_MIN: usize = 3;

/// Motifs de refus d'une pièce : liste fermée du serveur (`ent-db/src/inscriptions_pieces.rs`, `MOTIFS_REFUS`).
pub const MOTIFS_REFUS: [(&str, &str); 6] = [
    ("illisible", "Illisible"),
    ("incomplet", "Incomplet"),
    ("perime", "Périmé"),
    ("ne_correspond_pas", "Ne correspond pas à la pièce demandée"),
    ("mauvais_document", "Ce n'est pas le bon document"),
    ("autre", "Autre motif (à expliquer)"),
];

pub fn libelle_piece(statut: &str) -> &'static str {
    match statut {
        "attendue" => "Attendue",
        "deposee" => "Déposée, à contrôler",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "dispensee" => "Dispensée",
        "reprise" => "Reprise d'un autre dossier",
        _ => "État inconnu",
    }
}

pub fn ton_piece(statut: &str) -> TonEtat {
    match statut {
        "acceptee" | "dispensee" => TonEtat::Ok,
        "deposee" | "reprise" => TonEtat::Info,
        "refusee" => TonEtat::Mal,
        "attendue" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Une pièce se contrôle quand un fichier est arrivé (déposée ou reprise) ; une pièce attendue peut seulement être dispensée.
pub fn controlable(p: &PieceAttendueDto) -> bool {
    matches!(p.statut.as_str(), "deposee" | "reprise")
}

pub fn dispensable(p: &PieceAttendueDto) -> bool {
    matches!(
        p.statut.as_str(),
        "attendue" | "refusee" | "deposee" | "reprise"
    )
}

/// Pièces bloquantes encore à traiter : ce qui retient le dossier.
pub fn bloquantes_restantes(pieces: &[PieceAttendueDto]) -> usize {
    pieces
        .iter()
        .filter(|p| p.bloquante && !matches!(p.statut.as_str(), "acceptee" | "dispensee"))
        .count()
}

pub fn phrase_pieces(pieces: &[PieceAttendueDto]) -> String {
    if pieces.is_empty() {
        return "Aucune pièce n'est attendue pour ce dossier.".to_string();
    }
    match bloquantes_restantes(pieces) {
        0 => "Toutes les pièces bloquantes sont réglées.".to_string(),
        1 => "Une pièce bloquante reste à régler.".to_string(),
        n => format!("{n} pièces bloquantes restent à régler."),
    }
}

fn motif(s: &str) -> Result<String, String> {
    let t = s.trim();
    if t.chars().count() < MOTIF_MIN {
        Err(format!(
            "Indiquez un motif ({MOTIF_MIN} caractères au moins) : il est conservé."
        ))
    } else {
        Ok(t.to_string())
    }
}

/// Corps d'un contrôle. `decision` : `accepter`, `refuser` ou `dispenser`. Un refus porte un code de
/// [`MOTIFS_REFUS`] (« autre » s'explique en commentaire) ; une dispense porte un motif libre.
pub fn corps_controle(
    decision: &str,
    motif_saisi: &str,
    commentaire: &str,
    valable_jusqu_au: &str,
) -> Result<ControlePieceBody, String> {
    if !matches!(decision, "accepter" | "refuser" | "dispenser") {
        return Err("Choisissez accepter, refuser ou dispenser.".into());
    }
    let motif = match decision {
        "accepter" => None,
        "refuser" => {
            let code = motif_saisi.trim();
            if !MOTIFS_REFUS.iter().any(|(c, _)| *c == code) {
                return Err("Choisissez le motif du refus.".into());
            }
            if code == "autre" && commentaire.trim().is_empty() {
                return Err("Un refus « autre motif » s'explique en commentaire.".into());
            }
            Some(code.to_string())
        }
        _ => Some(motif(motif_saisi)?),
    };
    let validite = if decision == "accepter" && !valable_jusqu_au.trim().is_empty() {
        Some(
            NaiveDate::parse_from_str(valable_jusqu_au.trim(), "%Y-%m-%d")
                .map_err(|_| "La date de fin de validité n'est pas lisible.".to_string())?,
        )
    } else {
        None
    };
    let commentaire = commentaire.trim();
    Ok(ControlePieceBody {
        decision: decision.into(),
        motif,
        commentaire: (!commentaire.is_empty()).then(|| commentaire.to_string()),
        valable_jusqu_au: validite,
    })
}

pub fn libelle_reponse_accord(reponse: &str) -> &'static str {
    match reponse {
        "donne" => "Accord donné",
        "refuse" => "Désaccord",
        "dispense" => "Dispensé",
        "attente" | "en_attente" | "" => "En attente",
        _ => "En attente",
    }
}

pub fn ton_accord(reponse: &str) -> TonEtat {
    match reponse {
        "donne" | "dispense" => TonEtat::Ok,
        "refuse" => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    }
}

pub fn libelle_moyen(moyen: Option<&str>) -> &'static str {
    match moyen {
        Some("papier") => "sur papier",
        Some("depot_conjoint") => "par dépôt conjoint",
        Some("decision_direction") => "par décision de la direction",
        Some("lien") | Some("code") => "par le lien reçu",
        Some("compte") => "depuis son compte",
        _ => "",
    }
}

/// Phrase d'état de l'ensemble des accords.
pub fn phrase_accords(a: &AccordsDossierDto) -> String {
    if a.bloque_desaccord {
        "Un désaccord bloque le dossier : levez-le avec un accord écrit ou une décision de justice."
            .to_string()
    } else if a.complet {
        "Tous les accords requis sont réunis.".to_string()
    } else if a.accords.iter().any(a_confirmer) {
        "Des accords manquent encore. Un parent est déclaré sans autorité parentale par la personne qui a déposé le dossier : \
         confirmez-le avec une pièce, ou recueillez son accord écrit."
            .to_string()
    } else {
        "Des accords manquent encore.".to_string()
    }
}

/// Parent déclaré sans autorité parentale dont la situation n'est pas encore confirmée.
pub fn a_confirmer(a: &AccordDto) -> bool {
    a.sans_autorite && !matches!(a.reponse.as_str(), "donne" | "dispense")
}

/// Pièces qui peuvent appuyer un geste : les deux habituelles, puis celles du dossier déjà acceptées.
pub fn pieces_justificatives(pieces: &[PieceAttendueDto]) -> Vec<(String, String)> {
    let mut l = vec![
        (String::new(), "Aucune".to_string()),
        (
            "accord_responsable".to_string(),
            "Accord d'un responsable (scanné)".to_string(),
        ),
        (
            "decision_justice".to_string(),
            "Décision de justice".to_string(),
        ),
    ];
    for p in pieces.iter().filter(|p| p.statut == "acceptee") {
        if !l.iter().any(|(c, _)| *c == p.code) {
            l.push((p.code.clone(), p.libelle.clone()));
        }
    }
    l
}

/// Le responsable peut être relancé tant qu'il n'a pas répondu et qu'aucune demande n'est déjà en cours.
pub fn relancable(a: &AccordDto) -> bool {
    !matches!(a.reponse.as_str(), "donne" | "dispense" | "refuse") && !a.demande_en_cours
}

pub fn corps_papier(
    rang: i16,
    reponse: &str,
    piece_code: &str,
) -> Result<AccordPapierBody, String> {
    if !matches!(reponse, "donne" | "refuse") {
        return Err("Choisissez accord ou refus.".into());
    }
    let piece = piece_code.trim();
    if reponse == "donne" && piece.is_empty() {
        return Err("Un accord papier s'appuie sur la pièce scannée : indiquez laquelle.".into());
    }
    Ok(AccordPapierBody {
        rang,
        reponse: reponse.into(),
        piece_code: (!piece.is_empty()).then(|| piece.to_string()),
    })
}

pub fn corps_desaccord(rang: i16, motif_saisi: &str) -> Result<DesaccordBody, String> {
    Ok(DesaccordBody {
        rang,
        motif: motif(motif_saisi)?,
    })
}

pub fn corps_dispense(
    rang: i16,
    motif_saisi: &str,
    piece_code: &str,
) -> Result<DispenseAccordBody, String> {
    let piece = piece_code.trim();
    Ok(DispenseAccordBody {
        rang,
        motif: motif(motif_saisi)?,
        piece_code: (!piece.is_empty()).then(|| piece.to_string()),
    })
}

pub fn corps_levee(
    rang: i16,
    issue: &str,
    piece_code: &str,
    motif_saisi: &str,
) -> Result<LeverDesaccordBody, String> {
    if !matches!(issue, "accord_ecrit" | "decision_justice") {
        return Err("Choisissez l'issue : accord écrit ou décision de justice.".into());
    }
    let piece = piece_code.trim();
    if piece.is_empty() {
        return Err("La levée s'appuie sur une pièce : indiquez laquelle.".into());
    }
    Ok(LeverDesaccordBody {
        rang,
        issue: issue.into(),
        piece_code: piece.to_string(),
        motif: motif(motif_saisi)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(statut: &str, bloquante: bool) -> PieceAttendueDto {
        PieceAttendueDto {
            code: "livret".into(),
            libelle: "Livret de famille".into(),
            consigne: None,
            moment: "depot".into(),
            bloquante,
            portee: "dossier".into(),
            statut: statut.into(),
            fichier_etat: None,
            nb_pages: None,
            motif_refus: None,
            proposition_dossier_id: None,
            dispense_motif: None,
            conseil: String::new(),
        }
    }

    #[test]
    fn refuser_et_dispenser_exigent_un_motif() {
        assert!(corps_controle("refuser", " ", "", "").is_err());
        assert!(corps_controle("dispenser", "ok", "", "").is_err());
        assert_eq!(
            corps_controle("refuser", "illisible", "", "")
                .unwrap()
                .motif
                .as_deref(),
            Some("illisible")
        );
        assert_eq!(
            corps_controle("accepter", "ignoré", "", "").unwrap().motif,
            None
        );
        assert!(corps_controle("effacer", "motif", "", "").is_err());
    }

    #[test]
    fn le_refus_envoie_un_code_du_serveur() {
        assert!(corps_controle("refuser", "Flou", "", "").is_err());
        assert!(corps_controle("refuser", "autre", " ", "").is_err());
        let c = corps_controle("refuser", "autre", "Page manquante", "").unwrap();
        assert_eq!(c.motif.as_deref(), Some("autre"));
        assert_eq!(c.commentaire.as_deref(), Some("Page manquante"));
        assert!(corps_controle("dispenser", "Déjà au dossier", "", "").is_ok());
    }

    #[test]
    fn la_validite_se_lit_seulement_a_l_acceptation() {
        let c = corps_controle("accepter", "", "Complet", "2027-06-30").unwrap();
        assert_eq!(c.valable_jusqu_au, NaiveDate::from_ymd_opt(2027, 6, 30));
        assert_eq!(c.commentaire.as_deref(), Some("Complet"));
        assert!(corps_controle("accepter", "", "", "30/06/2027").is_err());
        assert_eq!(
            corps_controle("refuser", "illisible", "", "2027-06-30")
                .unwrap()
                .valable_jusqu_au,
            None
        );
    }

    #[test]
    fn pieces_bloquantes_et_phrases() {
        let l = vec![
            piece("acceptee", true),
            piece("attendue", true),
            piece("attendue", false),
        ];
        assert_eq!(bloquantes_restantes(&l), 1);
        assert_eq!(phrase_pieces(&l), "Une pièce bloquante reste à régler.");
        assert_eq!(
            phrase_pieces(&[piece("dispensee", true)]),
            "Toutes les pièces bloquantes sont réglées."
        );
        assert!(controlable(&piece("deposee", true)));
        assert!(!controlable(&piece("attendue", true)));
        assert!(dispensable(&piece("attendue", true)));
        assert!(!dispensable(&piece("acceptee", true)));
    }

    #[test]
    fn un_parent_declare_sans_autorite_est_signale_jusqu_a_confirmation() {
        let mut x = AccordDto {
            id: uuid::Uuid::nil(),
            declaration_id: uuid::Uuid::nil(),
            rang: 2,
            nom: "Paul".into(),
            objet: "admission".into(),
            reponse: "attendu".into(),
            moyen: None,
            repondu_le: None,
            demande_en_cours: false,
            a_piece: false,
            sans_autorite: true,
        };
        assert!(a_confirmer(&x));
        x.reponse = "dispense".into();
        assert!(!a_confirmer(&x));
    }

    #[test]
    fn les_pieces_acceptees_du_dossier_peuvent_appuyer_un_geste() {
        let l = pieces_justificatives(&[piece("acceptee", true), piece("attendue", true)]);
        assert_eq!(l.len(), 4);
        assert_eq!(l[3].0, piece("acceptee", true).code);
    }

    #[test]
    fn accord_papier_levee_et_dispense() {
        assert!(corps_papier(2, "donne", "").is_err());
        assert!(corps_papier(2, "refuse", "").is_ok());
        assert!(corps_papier(2, "peut-etre", "x").is_err());
        assert!(corps_desaccord(1, "x").is_err());
        assert!(corps_dispense(1, "Parent déchu de l'autorité", "decision_justice").is_ok());
        assert!(corps_levee(1, "accord_ecrit", "", "Accord signé").is_err());
        assert!(corps_levee(1, "autre", "p", "Accord signé").is_err());
        assert_eq!(
            corps_levee(1, "decision_justice", "decision", "Jugement du 3/12")
                .unwrap()
                .issue,
            "decision_justice"
        );
    }
}
