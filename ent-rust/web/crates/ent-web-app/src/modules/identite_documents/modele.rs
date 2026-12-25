//! Logique d'écran de « Style des documents » (sans Leptos ni réseau).

/// Les trois styles proposés : code, nom, description courte.
pub const STYLES: [(&str, &str, &str); 3] = [
    (
        "contemporaine",
        "Contemporain",
        "Bandeau de couleur et blocs d'information. Le choix de départ.",
    ),
    (
        "classique",
        "Classique",
        "Centré, filets fins, titres à empattement, comme un courrier administratif.",
    ),
    (
        "epuree",
        "Épuré",
        "Noir et blanc, peu d'encre, pour les gros volumes d'impression.",
    ),
];

/// Couleurs proposées, toutes lisibles sur blanc.
pub const COULEURS: [(&str, &str); 6] = [
    ("#1F3A93", "Bleu"),
    ("#0F5E4A", "Vert"),
    ("#8B1E3F", "Bordeaux"),
    ("#5B2A86", "Violet"),
    ("#9A4A00", "Ocre"),
    ("#37474F", "Ardoise"),
];

/// Taille maximale du logo, contrôlée avant l'envoi (le serveur la relit).
pub const LOGO_OCTETS_MAX: usize = 1_000_000;

pub fn valider_logo(nom: &str, taille: usize) -> Result<(), String> {
    let nom = nom.to_lowercase();
    if ![".png", ".jpg", ".jpeg"].iter().any(|e| nom.ends_with(e)) {
        return Err("Choisissez une image PNG ou JPEG.".into());
    }
    if taille == 0 || taille > LOGO_OCTETS_MAX {
        return Err("Le logo doit peser au plus 1 Mo.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_controle_avant_envoi() {
        assert!(valider_logo("Logo.PNG", 10).is_ok());
        assert!(valider_logo("logo.gif", 10).is_err());
        assert!(valider_logo("logo.jpg", 0).is_err());
        assert!(valider_logo("logo.jpg", LOGO_OCTETS_MAX + 1).is_err());
    }
}
