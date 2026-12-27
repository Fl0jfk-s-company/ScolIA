//! Logique pure de l'espace Documents : tailles, rôles, contrôle d'un fichier avant envoi.

/// Taille maximale d'un fichier (le serveur la réimpose).
pub const FICHIER_MAX: usize = 64 * 1024 * 1024;
/// Anciens formats bureautiques refusés par le serveur : on le dit avant d'envoyer.
const REFUSES: [&str; 3] = ["doc", "xls", "ppt"];

pub fn controler_fichier(nom: &str, taille: usize) -> Result<(), String> {
    let ext = nom.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    if let Some(e) = ext.filter(|e| REFUSES.contains(&e.as_str())) {
        return Err(format!("« {nom} » : l'ancien format .{e} n'est pas accepté. Enregistrez-le au format récent (.{e}x) puis recommencez."));
    }
    if taille == 0 {
        return Err(format!("« {nom} » est vide."));
    }
    if taille > FICHIER_MAX {
        return Err(format!("« {nom} » dépasse 64 Mo."));
    }
    Ok(())
}

pub fn taille_lisible(octets: i64) -> String {
    let o = octets.max(0) as f64;
    let (v, u) = if o >= 1e9 {
        (o / 1e9, "Go")
    } else if o >= 1e6 {
        (o / 1e6, "Mo")
    } else if o >= 1e3 {
        (o / 1e3, "Ko")
    } else {
        (o, "octets")
    };
    if u == "octets" || v >= 10.0 {
        format!("{v:.0} {u}")
    } else {
        format!("{v:.1} {u}").replace('.', ",")
    }
}

pub fn libelle_role(code: &str) -> &'static str {
    match code {
        "animateur" => "Animateur",
        "contributeur" => "Contributeur",
        _ => "Lecteur",
    }
}

/// Motifs d'un retrait : codes courts attendus par le serveur.
pub fn motif_libelles() -> Vec<(String, String)> {
    [
        ("ne_participe_plus", "Ne participe plus"),
        ("erreur_ajout", "Ajouté par erreur"),
        ("demande_personne", "À sa demande"),
        ("comportement", "Comportement"),
    ]
    .into_iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect()
}

pub fn roles_options() -> Vec<(String, String)> {
    ["lecteur", "contributeur", "animateur"]
        .into_iter()
        .map(|c| (c.to_string(), libelle_role(c).to_string()))
        .collect()
}

/// Fichiers bureautiques qu'un moteur de conversion saura prévisualiser (le serveur tranche).
pub fn convertible(nom: &str) -> bool {
    nom.rsplit_once('.').is_some_and(|(_, e)| {
        [
            "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "doc", "xls",
        ]
        .contains(&e.to_ascii_lowercase().as_str())
    })
}

pub fn libelle_droit(code: &str) -> &'static str {
    if code == "ecriture" {
        "Lecture et modification"
    } else {
        "Lecture seule"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anciens_formats_fichiers_vides_et_trop_gros_sont_refuses_avant_l_envoi() {
        assert!(controler_fichier("note.DOC", 10).is_err());
        assert!(controler_fichier("vide.pdf", 0).is_err());
        assert!(controler_fichier("film.mp4", FICHIER_MAX + 1).is_err());
        assert!(controler_fichier("note.docx", 10).is_ok());
        assert!(controler_fichier("sans_extension", 10).is_ok());
    }

    #[test]
    fn les_tailles_sont_lisibles() {
        assert_eq!(taille_lisible(512), "512 octets");
        assert_eq!(taille_lisible(1_500), "1,5 Ko");
        assert_eq!(taille_lisible(25_000_000), "25 Mo");
        assert_eq!(taille_lisible(5_000_000_000), "5,0 Go");
    }
}
