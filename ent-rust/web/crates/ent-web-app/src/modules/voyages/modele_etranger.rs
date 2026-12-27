//! Sorties à l'étranger : opposition ou interdiction de sortie du territoire (direction seule), pièces d'identité « vues »,
//! AST préparée, dossier préfecture. **Aucune règle métier** : blocage, validité, pays tiers, droits : serveur. Les libellés
//! d'opposition ne donnent aucun détail judiciaire (le serveur n'en conserve pas : type, date de réception, fin éventuelle).

use chrono::NaiveDate;
use ent_web_api::{DossierPrefectureDto, OppositionDto, PieceVueDto, PiecesVuesDto};
use uuid::Uuid;

use super::modele_premier_degre::date_fr;

pub const TYPES_OPPOSITION: [(&str, &str); 2] = [
    ("OST", "Opposition à la sortie du territoire (OST)"),
    ("IST", "Interdiction de sortie du territoire (IST)"),
];

pub const TYPES_PIECE: [(&str, &str); 5] = [
    ("cni", "Carte nationale d'identité"),
    ("passeport", "Passeport"),
    ("titre_sejour", "Titre de séjour"),
    ("ast", "Autorisation de sortie du territoire"),
    ("piece_signataire", "Pièce d'identité du signataire"),
];

/// Natures de titre acceptées par le serveur pour la liste préfecture ; vide = pas de titre à indiquer.
pub const NATURES_TITRE: [(&str, &str); 5] = [
    ("", "Aucun titre à indiquer"),
    ("titre_sejour", "Titre de séjour"),
    ("visa", "Visa"),
    ("recepisse", "Récépissé de demande"),
    ("autre", "Autre document"),
];

pub fn libelle_piece(code: &str) -> &'static str {
    TYPES_PIECE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Pièce", |(_, l)| *l)
}

pub fn libelle_opposition_type(code: &str) -> &'static str {
    TYPES_OPPOSITION
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Opposition", |(_, l)| *l)
}

pub fn est_levee(o: &OppositionDto) -> bool {
    o.levee_le.is_some()
}

/// Seuls type, date de réception de la décision, fin éventuelle et levée sont dits.
pub fn phrase_opposition(o: &OppositionDto) -> String {
    let mut s = format!(
        "{}, décision reçue le {}",
        libelle_opposition_type(&o.type_op),
        date_fr(o.decision_le)
    );
    if let Some(f) = o.fin_le {
        s.push_str(&format!(", jusqu'au {}", date_fr(f)));
    }
    match o.levee_le {
        Some(l) => s.push_str(&format!(", levée le {}", date_fr(l))),
        None => s.push_str(", en vigueur"),
    }
    s
}

pub fn composer_opposition(
    type_op: &str,
    decision: &str,
    fin: &str,
) -> Result<(String, NaiveDate, Option<NaiveDate>), String> {
    if !TYPES_OPPOSITION.iter().any(|(c, _)| *c == type_op) {
        return Err("Choisissez le type de décision.".to_string());
    }
    let decision = lire_date_facultative(decision)?
        .ok_or_else(|| "Indiquez la date de réception de la décision.".to_string())?;
    Ok((type_op.to_string(), decision, lire_date_facultative(fin)?))
}

/// Date vide = absente ; sinon `AAAA-MM-JJ`.
pub fn lire_date_facultative(t: &str) -> Result<Option<NaiveDate>, String> {
    let t = t.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Indiquez une date valide.".to_string())
}

pub fn composer_piece(
    type_piece: &str,
    vue_le: &str,
    valable: &str,
) -> Result<(String, Option<NaiveDate>, Option<NaiveDate>), String> {
    if !TYPES_PIECE.iter().any(|(c, _)| *c == type_piece) {
        return Err("Choisissez la pièce vue.".to_string());
    }
    Ok((
        type_piece.to_string(),
        lire_date_facultative(vue_le)?,
        lire_date_facultative(valable)?,
    ))
}

pub fn pieces_du_participant(e: &PiecesVuesDto, participant: Uuid) -> Vec<&PieceVueDto> {
    e.pieces
        .iter()
        .filter(|p| p.participant_id == participant)
        .collect()
}

/// Types de pièces dont une copie est conservée pour ce participant, chacun une fois (un bouton de relecture par type).
pub fn types_copies(e: &PiecesVuesDto, participant: Uuid) -> Vec<String> {
    let mut types: Vec<String> = Vec::new();
    for p in pieces_du_participant(e, participant) {
        if p.copie_conservee && !types.contains(&p.type_piece) {
            types.push(p.type_piece.clone());
        }
    }
    types
}

pub fn phrase_piece(p: &PieceVueDto) -> String {
    let mut s = format!(
        "{}, vue le {}",
        libelle_piece(&p.type_piece),
        date_fr(p.vue_le)
    );
    if let Some(v) = p.valable_jusqu_au {
        s.push_str(&format!(", valable jusqu'au {}", date_fr(v)));
    }
    if p.copie_conservee {
        s.push_str(", copie conservée");
    }
    s
}

pub fn consigne_copie(copie_autorisee: bool) -> &'static str {
    if copie_autorisee {
        "L'établissement conserve des copies de pièces d'identité (détruites 31 jours après la fin de la sortie). Cet écran enregistre seulement que la pièce a été vue."
    } else {
        "Aucune copie de pièce d'identité n'est conservée : seule la mention « vue le … » est enregistrée."
    }
}

pub fn ligne_prefecture(l: &ent_web_api::LignePrefectureDto) -> String {
    let mut s = format!("{} {} : {}", l.prenom, l.nom, l.nationalite);
    if let Some(n) = &l.titre_nature {
        let libelle = NATURES_TITRE
            .iter()
            .find(|(c, _)| c == n)
            .map_or(n.as_str(), |(_, l)| *l);
        s.push_str(&format!(", {}", libelle.to_lowercase()));
    }
    s
}

pub fn phrase_dossier(d: &DossierPrefectureDto) -> String {
    let mut s = format!(
        "{} élève(s) dans la liste ; départ dans {} jour(s).",
        d.lignes.len(),
        d.jours_avant
    );
    if d.nationalites_a_renseigner > 0 {
        s.push_str(&format!(
            " {} nationalité(s) restent à renseigner : ces élèves ne figurent pas encore dans la liste.",
            d.nationalites_a_renseigner
        ));
    }
    if d.a_preparer && d.transmission.is_none() {
        s.push_str(" Le dossier est à préparer.");
    }
    s
}

pub fn phrase_transmission(d: &DossierPrefectureDto) -> Option<String> {
    d.transmission.as_ref().map(|t| {
        format!(
            "Liste transmise à la préfecture le {} ({} élève(s)).",
            date_fr(t.transmis_le),
            t.nb_eleves
        )
    })
}

pub fn composer_nationalite(
    nationalite: &str,
    nature: &str,
    numero: &str,
) -> Result<(String, Option<String>, Option<String>), String> {
    let nat = nationalite.trim();
    if nat.is_empty() {
        return Err("Indiquez la nationalité.".to_string());
    }
    if nature.trim().is_empty() != numero.trim().is_empty() {
        return Err(
            "Indiquez à la fois la nature et le numéro du titre, ou aucun des deux.".to_string(),
        );
    }
    let facultatif = |t: &str| {
        let t = t.trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    Ok((nat.to_string(), facultatif(nature), facultatif(numero)))
}

/// Nom et type d'un fichier de copie relu, d'après son contenu (le serveur ne renvoie que des PDF, JPEG ou PNG) : sans extension,
/// le fichier téléchargé ne s'ouvre pas au double-clic.
pub fn nom_et_mime_copie(piece: &str, octets: &[u8]) -> (String, &'static str) {
    let (ext, mime) = if octets.starts_with(b"%PDF") {
        ("pdf", "application/pdf")
    } else if octets.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("jpg", "image/jpeg")
    } else if octets.starts_with(&[0x89, b'P', b'N', b'G']) {
        ("png", "image/png")
    } else {
        ("bin", "application/octet-stream")
    };
    let sur: String = piece
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let sur = sur.trim_matches('-');
    let base = if sur.is_empty() {
        "piece-identite"
    } else {
        sur
    };
    (format!("copie-{base}.{ext}"), mime)
}

pub fn nom_fichier_ast(nom: &str) -> String {
    let sur: String = nom
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("ast-preparee-{}.pdf", sur.trim_matches('-'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_copie_relue_a_une_extension_d_apres_son_contenu() {
        assert_eq!(
            super::nom_et_mime_copie("cni", b"%PDF-1.7 ..."),
            ("copie-cni.pdf".to_string(), "application/pdf")
        );
        assert_eq!(
            super::nom_et_mime_copie("cni", &[0xFF, 0xD8, 0xFF, 0xE0]).0,
            "copie-cni.jpg"
        );
        assert_eq!(
            super::nom_et_mime_copie("passeport", &[0x89, b'P', b'N', b'G', 1]).0,
            "copie-passeport.png"
        );
        assert_eq!(
            super::nom_et_mime_copie("", b"x").0,
            "copie-piece-identite.bin"
        );
    }

    use super::*;
    use chrono::Utc;
    use ent_web_api::{LignePrefectureDto, TransmissionPrefectureDto};

    fn opp(levee: Option<NaiveDate>) -> OppositionDto {
        OppositionDto {
            id: Uuid::nil(),
            type_op: "OST".into(),
            decision_le: NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(),
            fin_le: NaiveDate::from_ymd_opt(2027, 1, 5),
            levee_le: levee,
            cree_le: Utc::now(),
        }
    }

    #[test]
    fn opposition_sans_detail_judiciaire() {
        let p = phrase_opposition(&opp(None));
        assert_eq!(
            p,
            "Opposition à la sortie du territoire (OST), décision reçue le 05/01/2026, jusqu'au 05/01/2027, en vigueur"
        );
        assert!(!est_levee(&opp(None)));
        let l = opp(NaiveDate::from_ymd_opt(2026, 2, 1));
        assert!(est_levee(&l) && phrase_opposition(&l).ends_with("levée le 01/02/2026"));
    }

    #[test]
    fn saisie_opposition() {
        assert!(composer_opposition("X", "2026-01-05", "").is_err());
        assert!(composer_opposition("IST", "", "").is_err());
        assert!(composer_opposition("IST", "5 janvier", "").is_err());
        let (t, d, f) = composer_opposition("IST", "2026-01-05", "").unwrap();
        assert_eq!((t.as_str(), f), ("IST", None));
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
    }

    #[test]
    fn saisie_piece() {
        assert!(composer_piece("permis", "", "").is_err());
        let (t, vue, val) = composer_piece("passeport", "", "2030-06-01").unwrap();
        assert_eq!(t, "passeport");
        assert!(vue.is_none() && val.is_some());
        assert!(composer_piece("cni", "demain", "").is_err());
    }

    #[test]
    fn pieces_par_participant() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let mk = |p: Uuid, copie: bool| PieceVueDto {
            id: Uuid::nil(),
            participant_id: p,
            type_piece: "cni".into(),
            vue_le: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            valable_jusqu_au: NaiveDate::from_ymd_opt(2031, 2, 1),
            copie_conservee: copie,
            cree_le: Utc::now(),
        };
        let e = PiecesVuesDto {
            copie_autorisee: false,
            pieces: vec![mk(a, false), mk(b, true)],
        };
        assert!(types_copies(&e, a).is_empty());
        let mut deux = e.clone();
        deux.pieces.push(mk(b, true));
        deux.pieces.push(PieceVueDto {
            type_piece: "ast".into(),
            ..mk(b, true)
        });
        assert_eq!(types_copies(&deux, b), ["cni", "ast"]);
        assert_eq!(pieces_du_participant(&e, a).len(), 1);
        let p = phrase_piece(pieces_du_participant(&e, b)[0]);
        assert!(p.contains("valable jusqu'au 01/02/2031") && p.ends_with("copie conservée"));
        assert!(consigne_copie(false).contains("Aucune copie"));
        assert!(consigne_copie(true).contains("31 jours"));
    }

    #[test]
    fn dossier_prefecture() {
        let mut d = DossierPrefectureDto {
            pays: Some("Royaume-Uni".into()),
            debut: Utc::now(),
            fin: Utc::now(),
            jours_avant: 30,
            a_preparer: true,
            lignes: vec![LignePrefectureDto {
                participant_id: Uuid::nil(),
                nom: "Diallo".into(),
                prenom: "Awa".into(),
                date_naissance: None,
                nationalite: "sénégalaise".into(),
                titre_nature: Some("titre_sejour".into()),
                titre_numero: Some("123".into()),
            }],
            nationalites_a_renseigner: 2,
            transmission: None,
        };
        let s = phrase_dossier(&d);
        assert!(
            s.contains("1 élève(s)") && s.contains("2 nationalité(s)") && s.contains("à préparer")
        );
        // Le numéro du titre n'est jamais repris dans la ligne affichée.
        assert_eq!(
            ligne_prefecture(&d.lignes[0]),
            "Awa Diallo : sénégalaise, titre de séjour"
        );
        assert!(phrase_transmission(&d).is_none());
        d.transmission = Some(TransmissionPrefectureDto {
            transmis_le: NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            nb_eleves: 1,
            cree_le: Utc::now(),
        });
        assert!(phrase_transmission(&d).unwrap().contains("01/03/2026"));
        assert!(!phrase_dossier(&d).contains("à préparer"));
    }

    #[test]
    fn nationalite_et_fichier() {
        assert!(composer_nationalite("  ", "", "").is_err());
        assert!(composer_nationalite("malienne", "", " 77 ").is_err());
        assert!(composer_nationalite("malienne", "visa", "").is_err());
        let (n, nat, num) = composer_nationalite(" malienne ", "visa", " 77 ").unwrap();
        assert_eq!(
            (n.as_str(), nat.as_deref(), num.as_deref()),
            ("malienne", Some("visa"), Some("77"))
        );
        assert_eq!(nom_fichier_ast("Léa Martin"), "ast-preparee-L-a-Martin.pdf");
    }
}
