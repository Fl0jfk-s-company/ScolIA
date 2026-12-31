//! Socle 8, lot N6 (première partie, composition pure) — e-mail accessible et désabonnement en un clic
//! (`08_NOTIFICATIONS.md` §9.7, §5.3, R-N59).
//!
//! Sans base ni fournisseur : [`composer`] transforme un [`Rendu`](super::gabarits::Rendu) en message prêt à
//! remettre à l'adaptateur (`ent-mail`) : texte brut, HTML **sémantique** (aucune image porteuse d'information,
//! aucun style en ligne qui conditionne la lecture), langue et sens d'écriture déclarés, en-têtes de
//! désabonnement `List-Unsubscribe` + `List-Unsubscribe-Post` (RFC 8058) pour les natures désactivables.
//! **Aucune pièce jointe** : le type ne la porte pas (un avis C2 et plus n'en a jamais). Le choix du fournisseur
//! (Q-N3), les rebonds et les réessais relèvent de la suite du lot.

use super::gabarits::Rendu;

/// Message prêt à remettre : l'adaptateur d'envoi ajoute l'expéditeur, le destinataire et la date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourrielPrepare {
    pub sujet: String,
    pub texte: String,
    pub html: String,
    /// En-têtes ajoutés (nom, valeur) : désabonnement et langue du contenu.
    pub entetes: Vec<(String, String)>,
}

/// Échappe les cinq caractères sensibles du HTML.
pub fn echapper_html(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// Un en-tête ne contient jamais de retour à la ligne (injection d'en-tête) : valeur refusée sinon.
fn valeur_entete_sure(v: &str) -> bool {
    !v.is_empty() && !v.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
}

/// Lien de désabonnement : `https` seulement, sans espace ni chevron, avec le jeton déjà dans le chemin.
fn lien_sur(url: &str) -> bool {
    url.starts_with("https://") && !url.chars().any(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\r' | '\n'))
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurCourriel {
    #[error("sujet vide ou contenant un saut de ligne")]
    Sujet,
    #[error("lien de désabonnement refusé (https seulement, sans espace)")]
    LienDesabonnement,
}

/// Compose le courriel d'un avis. `desabonnement` : lien nominatif en un clic, **obligatoire** pour une nature
/// désactivable, absent pour les avis qu'on ne peut pas refuser (sécurité du compte, U3).
pub fn composer(rendu: &Rendu, desabonnement: Option<&str>) -> Result<CourrielPrepare, ErreurCourriel> {
    if !valeur_entete_sure(&rendu.titre) {
        return Err(ErreurCourriel::Sujet);
    }
    if desabonnement.is_some_and(|u| !lien_sur(u)) {
        return Err(ErreurCourriel::LienDesabonnement);
    }
    let sens = if rendu.langue.droite_a_gauche() { "rtl" } else { "ltr" };
    let paragraphes: Vec<&str> = rendu.corps.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut texte = String::new();
    texte.push_str(&rendu.titre);
    texte.push_str("\n\n");
    for p in &paragraphes {
        texte.push_str(p);
        texte.push_str("\n\n");
    }
    let mut html = format!(
        "<!DOCTYPE html>\n<html lang=\"{l}\" dir=\"{s}\">\n<head><meta charset=\"utf-8\"><title>{t}</title></head>\n<body>\n<main>\n<h1>{t}</h1>\n",
        l = rendu.langue.code(),
        s = sens,
        t = echapper_html(&rendu.titre),
    );
    for p in &paragraphes {
        html.push_str(&format!("<p>{}</p>\n", echapper_html(p).replace('\n', "<br>\n")));
    }
    html.push_str("</main>\n");
    let mut entetes = vec![("Content-Language".to_string(), rendu.langue.code().to_string())];
    if let Some(u) = desabonnement {
        texte.push_str(&format!("Ne plus recevoir ce type d'avis : {u}\n"));
        html.push_str(&format!("<footer><p><a href=\"{}\">Ne plus recevoir ce type d'avis</a></p></footer>\n", echapper_html(u)));
        entetes.push(("List-Unsubscribe".to_string(), format!("<{u}>")));
        entetes.push(("List-Unsubscribe-Post".to_string(), "List-Unsubscribe=One-Click".to_string()));
    }
    html.push_str("</body>\n</html>\n");
    Ok(CourrielPrepare { sujet: rendu.titre.clone(), texte, html, entetes })
}

/// Message d'un envoi ordinaire, déjà rédigé : le texte brut, sa version HTML sémantique, et les en-têtes de
/// désabonnement quand un lien est donné. La direction d'écriture est laissée au lecteur (`dir="auto"`).
pub fn composer_simple(titre: &str, corps: &str, desabonnement: Option<&str>) -> (String, String, Vec<(String, String)>) {
    let mut texte = corps.to_string();
    let mut html = format!(
        "<!DOCTYPE html>\n<html dir=\"auto\">\n<head><meta charset=\"utf-8\"><title>{t}</title></head>\n<body>\n<main>\n<h1>{t}</h1>\n",
        t = echapper_html(titre),
    );
    for p in corps.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        html.push_str(&format!("<p>{}</p>\n", echapper_html(p).replace('\n', "<br>\n")));
    }
    html.push_str("</main>\n");
    let mut entetes = Vec::new();
    if let Some(u) = desabonnement {
        texte.push_str(&format!("\n\nNe plus recevoir ce type d'avis par e-mail : {u}\n"));
        html.push_str(&format!(
            "<footer><p><a href=\"{}\">Ne plus recevoir ce type d'avis</a></p></footer>\n",
            echapper_html(u)
        ));
        entetes.push(("List-Unsubscribe".to_string(), format!("<{u}>")));
        entetes.push(("List-Unsubscribe-Post".to_string(), "List-Unsubscribe=One-Click".to_string()));
    }
    html.push_str("</body>\n</html>\n");
    (texte, html, entetes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn envoi_simple_echappe_et_porte_le_desabonnement() {
        let (texte, html, entetes) = composer_simple("Titre <b>", "Un\n\nDeux", Some("https://x.fr/d/1"));
        assert!(html.contains("Titre &lt;b&gt;") && html.contains("<p>Un</p>") && texte.contains("https://x.fr/d/1"));
        assert_eq!(entetes.len(), 2);
        assert!(composer_simple("T", "C", None).2.is_empty());
    }

    use super::*;
    use crate::ntf::catalogue::ABSENCE_CONSTATEE;
    use crate::ntf::gabarits::{rendre, Choix, Langue, Valeurs};
    use chrono::NaiveDate;

    fn rendu(l: Langue, prenom: &str) -> Rendu {
        let v = Valeurs { prenom: Some(prenom.into()), jour: NaiveDate::from_ymd_opt(2026, 12, 10), ..Default::default() };
        rendre(&ABSENCE_CONSTATEE, Choix { langue: l, falc: false }, &v).unwrap()
    }

    #[test]
    fn html_semantique_langue_et_sens() {
        let c = composer(&rendu(Langue::Fr, "Léa"), None).unwrap();
        assert!(c.html.contains("<html lang=\"fr\" dir=\"ltr\">") && c.html.contains("<main>") && c.html.contains("<h1>Absence de Léa</h1>"));
        assert!(!c.html.contains("<img") && !c.html.contains("style="), "aucune image ni style porteur de sens");
        assert!(c.texte.starts_with("Absence de Léa\n\n"));
        let ar = composer(&rendu(Langue::Ar, "Léa"), None).unwrap();
        assert!(ar.html.contains("lang=\"ar\" dir=\"rtl\""));
        assert!(ar.entetes.contains(&("Content-Language".into(), "ar".into())));
    }

    #[test]
    fn un_prenom_n_injecte_ni_html_ni_en_tete() {
        let c = composer(&rendu(Langue::Fr, "<script>alert(1)</script>"), None).unwrap();
        assert!(!c.html.contains("<script>") && c.html.contains("&lt;script&gt;"));
        let mauvais = rendu(Langue::Fr, "Léa\r\nBcc: x@y.z");
        assert_eq!(composer(&mauvais, None).unwrap_err(), ErreurCourriel::Sujet);
    }

    #[test]
    fn desabonnement_en_un_clic_rfc_8058() {
        let u = "https://ecole.scolia.fr/notifications/desabonnement/abc123";
        let c = composer(&rendu(Langue::Fr, "Léa"), Some(u)).unwrap();
        assert!(c.entetes.contains(&("List-Unsubscribe".into(), format!("<{u}>"))));
        assert!(c.entetes.contains(&("List-Unsubscribe-Post".into(), "List-Unsubscribe=One-Click".into())));
        assert!(c.html.contains(&format!("href=\"{u}\"")) && c.texte.contains(u));
        // Sans lien : aucun en-tête de désabonnement (avis non désactivable).
        let s = composer(&rendu(Langue::Fr, "Léa"), None).unwrap();
        assert!(!s.entetes.iter().any(|(n, _)| n.starts_with("List-")));
        for mauvais in ["http://x.fr/d/1", "https://x.fr/d 1", "https://x.fr/<d>", "javascript:alert(1)", "https://x.fr/d\r\nBcc: a@b.c"] {
            assert_eq!(composer(&rendu(Langue::Fr, "Léa"), Some(mauvais)).unwrap_err(), ErreurCourriel::LienDesabonnement, "{mauvais}");
        }
    }
}
