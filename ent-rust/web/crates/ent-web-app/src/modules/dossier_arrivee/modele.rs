//! Logique d'écran pure du dossier d'arrivée (socle 6, lot P16) : libellés, corps des requêtes. Le serveur juge.

use chrono::NaiveDate;
use ent_types::personnels_installation::*;
use ent_web_ui::TonEtat;

pub const MOTIFS_REFUS: [(&str, &str); 6] = [
    ("illisible", "Illisible"),
    ("incomplet", "Incomplet"),
    ("perime", "Périmé"),
    (
        "ne_correspond_pas",
        "Ne correspond pas à ce qui est demandé",
    ),
    ("mauvais_document", "Ce n'est pas le bon document"),
    ("autre", "Autre (à préciser)"),
];

pub fn etat_piece(code: &str) -> (&'static str, TonEtat) {
    match code {
        "a_fournir" => ("À fournir", TonEtat::Avertissement),
        "en_analyse" => ("Analyse en cours", TonEtat::Neutre),
        "a_controler" => ("À vérifier par l'établissement", TonEtat::Info),
        "refusee" => ("À refaire", TonEtat::Mal),
        "perimee" => ("À renouveler", TonEtat::Avertissement),
        "acceptee" => ("Acceptée", TonEtat::Ok),
        _ => ("En attente", TonEtat::Neutre),
    }
}

pub fn statut_pv(code: &str) -> (&'static str, TonEtat) {
    match code {
        "a_signer" => ("À signer par l'agent", TonEtat::Avertissement),
        "a_contresigner" => ("À signer par la direction", TonEtat::Avertissement),
        "signe" => ("Signé", TonEtat::Ok),
        "refuse" => ("Refusé", TonEtat::Mal),
        _ => ("Remplacé ou annulé", TonEtat::Neutre),
    }
}

fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Ce qu'il faut savoir d'une pièce, en une phrase ; `None` si l'état suffit.
pub fn precision(p: &PieceArriveeDto) -> Option<String> {
    if let Some(m) = p.refus_motif.as_deref() {
        return Some(match m {
            "analyse" => "Le fichier n'a pas pu être accepté : déposez-en un autre.".to_string(),
            m => format!(
                "Motif : {}.",
                MOTIFS_REFUS
                    .iter()
                    .find(|x| x.0 == m)
                    .map_or("à voir avec l'établissement", |x| x.1)
                    .to_lowercase()
            ),
        });
    }
    match (p.etat.as_str(), p.valable_jusqu_au, p.echeance) {
        ("acceptee", Some(d), _) => Some(format!("Valable jusqu'au {}.", jour(d))),
        ("perimee", Some(d), _) => Some(format!("Périmée depuis le {}.", jour(d))),
        ("a_fournir" | "refusee", _, Some(d)) => Some(format!("À fournir avant le {}.", jour(d))),
        _ => None,
    }
}

/// L'agent peut (re)déposer : la pièce manque, ou celle déposée n'a pas convenu.
pub fn a_deposer(p: &PieceArriveeDto) -> bool {
    matches!(p.etat.as_str(), "a_fournir" | "refusee")
}

/// Types qu'on peut encore demander : pas ceux déjà demandés ou acceptés.
pub fn types_restants(d: &DossierArriveeDto) -> Vec<TypePieceArriveeDto> {
    d.types
        .iter()
        .filter(|t| {
            !d.pieces
                .iter()
                .any(|p| p.type_code == t.code && p.etat != "perimee")
        })
        .cloned()
        .collect()
}

/// Ce qui manque encore, en clair.
pub fn reste(d: &DossierArriveeDto) -> Vec<String> {
    let mut v = Vec::new();
    if !d.a_une_adresse {
        v.push("Une adresse e-mail".to_string());
    }
    if !d.a_un_contact_urgence {
        v.push("Un contact d'urgence".to_string());
    }
    let n = d
        .pieces
        .iter()
        .filter(|p| p.obligatoire && p.etat != "acceptee")
        .count();
    match n {
        0 => {}
        1 => v.push("Une pièce".to_string()),
        n => v.push(format!("{n} pièces")),
    }
    v
}

pub fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn piece(code: &str, etat: &str) -> PieceArriveeDto {
        PieceArriveeDto {
            demande_id: Uuid::from_u128(1),
            type_code: code.into(),
            libelle: "Diplôme".into(),
            conseil: String::new(),
            obligatoire: true,
            echeance: NaiveDate::from_ymd_opt(2027, 1, 15),
            etat: etat.into(),
            piece_id: None,
            refus_motif: None,
            valable_jusqu_au: None,
        }
    }

    fn dossier(pieces: Vec<PieceArriveeDto>) -> DossierArriveeDto {
        DossierArriveeDto {
            agent_id: Uuid::from_u128(2),
            agent: "Severus Rogue".into(),
            engagement_id: None,
            nature: None,
            du: None,
            installe_le: None,
            proces_verbal: None,
            a_une_adresse: true,
            a_un_contact_urgence: false,
            pieces,
            types: vec![
                TypePieceArriveeDto {
                    code: "agent_diplome".into(),
                    libelle: "Diplôme".into(),
                    conseillee: true,
                },
                TypePieceArriveeDto {
                    code: "agent_identite".into(),
                    libelle: "Pièce d'identité".into(),
                    conseillee: true,
                },
            ],
            complet: false,
        }
    }

    #[test]
    fn precisions_en_clair() {
        let mut p = piece("agent_diplome", "a_fournir");
        assert_eq!(
            precision(&p).as_deref(),
            Some("À fournir avant le 15/01/2027.")
        );
        p.etat = "refusee".into();
        p.refus_motif = Some("illisible".into());
        assert_eq!(precision(&p).as_deref(), Some("Motif : illisible."));
        assert!(a_deposer(&p));
        assert_eq!(precision(&piece("agent_diplome", "a_controler")), None);
    }

    #[test]
    fn on_ne_redemande_pas_et_on_dit_ce_qui_manque() {
        let d = dossier(vec![piece("agent_diplome", "a_controler")]);
        assert_eq!(
            types_restants(&d)
                .iter()
                .map(|t| t.code.as_str())
                .collect::<Vec<_>>(),
            ["agent_identite"]
        );
        assert_eq!(reste(&d), ["Un contact d'urgence", "Une pièce"]);
        let d = dossier(vec![piece("agent_diplome", "perimee")]);
        assert_eq!(types_restants(&d).len(), 2, "périmée : à redemander");
    }
}
