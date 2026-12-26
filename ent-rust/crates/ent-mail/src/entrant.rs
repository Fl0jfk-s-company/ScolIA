//! Lecture d'un message reçu (RFC 5322 / MIME) : expéditeur, objet, texte, pièces jointes,
//! identifiant. **Aucun protocole de relevé ici** (le service d'e-mail entrant n'est pas choisi) : la
//! même lecture servira au dépôt d'un fichier `.eml` et à un futur relevé automatique.
//!
//! Rien n'est exécuté ni suivi : les liens restent du texte, le HTML est ramené à du texte, les pièces
//! sont rendues telles quelles à la politique de dépôt, qui juge sur les octets.

use mail_parser::{Message, MessageParser, MimeHeaders};

/// Taille maximale d'un message brut.
pub const MESSAGE_OCTETS_MAX: usize = 15 * 1024 * 1024;
/// Pièces rendues au plus (les suivantes sont comptées dans [`MessageRecu::pieces_omises`]).
pub const PIECES_LUES_MAX: usize = 20;
const TEXTE_CARACTERES_MAX: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceRecue {
    pub nom: String,
    pub mime: Option<String>,
    pub contenu: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRecu {
    /// En-tête `Message-ID`, sans chevrons.
    pub message_id: Option<String>,
    /// En-tête `Date`, en secondes depuis 1970 (UTC).
    pub date: Option<i64>,
    pub expediteur: String,
    pub objet: String,
    pub texte: String,
    /// Les PDF d'abord, puis le reste, dans l'ordre du message.
    pub pieces: Vec<PieceRecue>,
    pub pieces_omises: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LectureErreur {
    #[error("message trop volumineux (15 Mo au plus)")]
    TropGros,
    #[error("ce fichier n'est pas un message e-mail (.eml) : expéditeur introuvable")]
    Illisible,
}

pub fn lire_message(octets: &[u8]) -> Result<MessageRecu, LectureErreur> {
    if octets.len() > MESSAGE_OCTETS_MAX {
        return Err(LectureErreur::TropGros);
    }
    let m = MessageParser::default()
        .parse(octets)
        .ok_or(LectureErreur::Illisible)?;
    let expediteur = m
        .from()
        .and_then(|a| a.first())
        .and_then(|a| a.address())
        .filter(|a| a.contains('@'))
        .ok_or(LectureErreur::Illisible)?
        .to_string();
    let mut pieces = Vec::new();
    collecter(&m, 0, &mut pieces);
    pieces.sort_by_key(|p| !p.contenu.starts_with(b"%PDF-"));
    let pieces_omises = pieces.len().saturating_sub(PIECES_LUES_MAX);
    pieces.truncate(PIECES_LUES_MAX);
    Ok(MessageRecu {
        message_id: m
            .message_id()
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(String::from),
        date: m.date().map(|d| d.to_timestamp()),
        expediteur,
        objet: m.subject().unwrap_or("").to_string(),
        texte: m
            .body_text(0)
            .map(|t| t.chars().take(TEXTE_CARACTERES_MAX).collect())
            .unwrap_or_default(),
        pieces,
        pieces_omises,
    })
}

/// Les pièces d'un message et, un niveau plus bas, celles d'un message transféré en pièce jointe.
fn collecter(m: &Message<'_>, niveau: u8, sortie: &mut Vec<PieceRecue>) {
    for p in m.attachments() {
        if let Some(interne) = p.message() {
            if niveau == 0 {
                collecter(interne, niveau + 1, sortie);
            }
            continue;
        }
        let mime = p.content_type().map(|c| match c.subtype() {
            Some(s) => format!("{}/{s}", c.ctype()).to_ascii_lowercase(),
            None => c.ctype().to_ascii_lowercase(),
        });
        let nom = p
            .attachment_name()
            .map(String::from)
            .unwrap_or_else(|| format!("piece-{}", sortie.len() + 1));
        sortie.push(PieceRecue {
            nom,
            mime,
            contenu: p.contents().to_vec(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXEMPLE: &str = "From: =?utf-8?Q?Cars_Dupont?= <Devis@Cars-Dupont.fr>\r\n\
To: sorties@lycee.fr\r\n\
Subject: =?utf-8?Q?Devis_r=C3=A9f._SOR-1?=\r\n\
Message-ID: <abc-123@cars-dupont.fr>\r\n\
Date: Tue, 4 May 2027 09:30:00 +0200\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
--b\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n\
Total TTC : 1 500 =80 pour l'=E9t=E9\r\n\
--b\r\nContent-Type: image/png\r\nContent-Disposition: attachment; filename=\"logo.png\"\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n\
--b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"devis.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQK\r\n\
--b--\r\n";

    #[test]
    fn expediteur_objet_texte_pieces_et_identifiant() {
        let m = lire_message(EXEMPLE.as_bytes()).unwrap();
        assert_eq!(m.expediteur, "Devis@Cars-Dupont.fr");
        assert_eq!(m.objet, "Devis réf. SOR-1");
        assert!(
            m.texte.contains("Total TTC : 1 500") && m.texte.contains("été"),
            "{}",
            m.texte
        );
        assert_eq!(m.message_id.as_deref(), Some("abc-123@cars-dupont.fr"));
        assert_eq!(m.date, Some(1_809_415_800));
        let noms: Vec<_> = m.pieces.iter().map(|p| p.nom.as_str()).collect();
        assert_eq!(noms, ["devis.pdf", "logo.png"], "PDF d'abord");
        assert_eq!(m.pieces[0].contenu, b"%PDF-1.4\n");
        assert_eq!(m.pieces[0].mime.as_deref(), Some("application/pdf"));
    }

    #[test]
    fn html_seul_ramene_a_du_texte() {
        let m = lire_message(b"From: a@b.fr\r\nContent-Type: text/html\r\n\r\n<p>Bonjour <b>vous</b></p><script>x()</script>").unwrap();
        assert!(
            m.texte.contains("Bonjour vous") && !m.texte.contains('<'),
            "{}",
            m.texte
        );
        assert!(m.message_id.is_none() && m.pieces.is_empty());
    }

    #[test]
    fn refus() {
        assert_eq!(
            lire_message(b"%PDF-1.4 pas un courrier"),
            Err(LectureErreur::Illisible)
        );
        assert_eq!(lire_message(b""), Err(LectureErreur::Illisible));
        assert_eq!(
            lire_message(&vec![b'a'; MESSAGE_OCTETS_MAX + 1]),
            Err(LectureErreur::TropGros)
        );
    }
}
