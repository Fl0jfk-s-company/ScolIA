//! Pièces du bilan pédagogique : libellés et contrôle de saisie avant dépôt. **Aucune règle métier** : droit à l'image, plafonds,
//! type réel du fichier (lu sur les octets), état de la sortie : serveur. Le contrôle local évite seulement un envoi
//! manifestement refusé (déclaration manquante, fichier trop gros).

use ent_web_api::BilanPieceDto;
use uuid::Uuid;

/// Plafond annoncé par le serveur (8 Mio) : sert seulement à éviter d'envoyer un fichier qui sera refusé.
pub const TAILLE_MAX_OCTETS: usize = 8 * 1024 * 1024;

pub fn est_image(mime: &str) -> bool {
    mime.starts_with("image/")
}

/// Type indiqué par l'extension du fichier choisi (le serveur lit le vrai type sur les octets).
pub fn mime_depuis_nom(nom: &str) -> &'static str {
    let bas = nom.to_lowercase();
    match bas.rsplit('.').next() {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
}

/// Type statique pour le téléchargement d'une pièce déjà déposée.
pub fn mime_statique(mime: &str) -> &'static str {
    match mime {
        "application/pdf" => "application/pdf",
        "image/png" => "image/png",
        "image/jpeg" => "image/jpeg",
        "image/webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

pub fn libelle_taille(octets: i32) -> String {
    let o = f64::from(octets.max(0));
    if o >= 1_048_576.0 {
        format!("{:.1} Mo", o / 1_048_576.0)
    } else {
        format!("{} Ko", (o / 1024.0).ceil() as i64)
    }
}

pub fn phrase_piece(p: &BilanPieceDto) -> String {
    let mut s = format!("{} ({})", p.nom, libelle_taille(p.taille));
    if !p.montrable {
        s.push_str(
            " : masquée, le droit à l'image d'un élève marqué n'est plus valable ; la pièce n'est pas servie",
        );
    }
    s
}

/// Contrôle de la déclaration avant dépôt : renvoie les élèves marqués à envoyer.
pub fn composer_depot(
    nom: &str,
    taille: usize,
    marques: &[Uuid],
    aucun_eleve: bool,
) -> Result<Vec<Uuid>, String> {
    if nom.trim().is_empty() {
        return Err("Choisissez d'abord un fichier.".to_string());
    }
    if taille == 0 {
        return Err("Le fichier est vide.".to_string());
    }
    if taille > TAILLE_MAX_OCTETS {
        return Err("Le fichier dépasse 8 Mo.".to_string());
    }
    let image = est_image(mime_depuis_nom(nom));
    match (aucun_eleve, marques.is_empty(), image) {
        (true, false, _) => {
            Err("« Aucun élève identifiable » exclut le marquage d'élèves : choisissez l'un ou l'autre.".to_string())
        }
        (true, true, _) => Ok(Vec::new()),
        (false, false, true) => Ok(marques.to_vec()),
        (false, false, false) => Err(
            "Un PDF ne peut pas être associé à des élèves : déclarez qu'il ne contient aucune donnée d'élève."
                .to_string(),
        ),
        (false, true, true) => Err(
            "Marquez les élèves visibles sur l'image, ou déclarez qu'aucun élève n'est identifiable.".to_string(),
        ),
        (false, true, false) => {
            Err("Déclarez que le PDF ne contient aucune donnée d'élève.".to_string())
        }
    }
}

pub fn nom_telechargement(nom: &str) -> String {
    nom.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '"') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

pub fn phrase_nombre(n: usize) -> String {
    match n {
        0 => "Aucune pièce jointe pour le moment.".to_string(),
        1 => "1 pièce jointe.".to_string(),
        n => format!("{n} pièces jointes."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn piece(montrable: bool) -> BilanPieceDto {
        BilanPieceDto {
            id: Uuid::nil(),
            nom: "photo.jpg".into(),
            mime: "image/jpeg".into(),
            taille: 2_621_440,
            depose_le: Utc::now(),
            montrable,
        }
    }

    #[test]
    fn types_et_tailles() {
        assert_eq!(mime_depuis_nom("Bilan.PDF"), "application/pdf");
        assert_eq!(mime_depuis_nom("a.jpeg"), "image/jpeg");
        assert_eq!(
            mime_depuis_nom("sans-extension"),
            "application/octet-stream"
        );
        assert_eq!(mime_statique("image/webp"), "image/webp");
        assert_eq!(mime_statique("text/html"), "application/octet-stream");
        assert_eq!(libelle_taille(2_621_440), "2.5 Mo");
        assert_eq!(libelle_taille(1500), "2 Ko");
    }

    #[test]
    fn piece_masquee_est_dite() {
        assert!(!phrase_piece(&piece(true)).contains("masquée"));
        assert!(phrase_piece(&piece(false)).contains("masquée"));
    }

    #[test]
    fn declaration_obligatoire() {
        let e = Uuid::from_u128(7);
        // PDF : déclaration obligatoire, jamais de marquage.
        assert!(composer_depot("bilan.pdf", 10, &[], false).is_err());
        assert!(composer_depot("bilan.pdf", 10, &[e], false).is_err());
        assert_eq!(composer_depot("bilan.pdf", 10, &[], true), Ok(vec![]));
        // Image : marquage ou déclaration, exclusifs.
        assert!(composer_depot("p.png", 10, &[], false).is_err());
        assert_eq!(composer_depot("p.png", 10, &[e], false), Ok(vec![e]));
        assert!(composer_depot("p.png", 10, &[e], true).is_err());
        assert_eq!(composer_depot("p.png", 10, &[], true), Ok(vec![]));
    }

    #[test]
    fn fichier_vide_ou_trop_gros() {
        assert!(composer_depot("", 10, &[], true).is_err());
        assert!(composer_depot("a.pdf", 0, &[], true).is_err());
        assert!(composer_depot("a.pdf", TAILLE_MAX_OCTETS + 1, &[], true).is_err());
        assert!(composer_depot("a.pdf", TAILLE_MAX_OCTETS, &[], true).is_ok());
    }

    #[test]
    fn nom_sur() {
        assert_eq!(nom_telechargement("a/b:c.pdf"), "a_b_c.pdf");
        assert_eq!(phrase_nombre(0), "Aucune pièce jointe pour le moment.");
        assert_eq!(phrase_nombre(3), "3 pièces jointes.");
    }
}
