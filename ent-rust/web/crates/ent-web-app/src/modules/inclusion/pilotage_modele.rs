//! Logique pure des écrans d'examens, de liaisons et de pilotage : libellés.

pub fn options_examens() -> Vec<(String, String)> {
    [
        ("dnb", "Brevet"),
        ("bac", "Baccalauréat"),
        ("cap", "CAP"),
        ("bts", "BTS"),
        ("autre", "Autre"),
    ]
    .iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect()
}

pub fn libelle_statut_demande(s: &str) -> &'static str {
    match s {
        "preparee" => "À signer par la famille",
        "signee" => "Signée, à déposer",
        "deposee" => "Déposée",
        "decidee" => "Décidée",
        _ => "—",
    }
}

pub fn libelle_sens(s: &str) -> &'static str {
    match s {
        "arrivee" => "venant de",
        _ => "vers",
    }
}

pub fn libelle_statut_liaison(s: &str) -> &'static str {
    match s {
        "proposee" => "Accord attendu",
        "accordee" => "Accord donné",
        "opposee" => "Opposition",
        "transmise" => "Transmise",
        "recue" => "Reçue, à relire",
        "relue" => "Relue",
        "abandonnee" => "Abandonnée",
        _ => "—",
    }
}

pub fn libelle_piste_courte(p: &str) -> &'static str {
    match p {
        "ppre" => "PPRE",
        "pap" => "PAP",
        "mdph" => "PPS",
        _ => "Dossier",
    }
}

pub fn libelle_rubrique(r: &str) -> String {
    libelle_cle(r)
}

/// Les clés techniques du serveur, lisibles (« en_vigueur » : « En vigueur »).
pub fn libelle_cle(c: &str) -> String {
    let s = c.replace('_', " ");
    let mut lettres = s.chars();
    match lettres.next() {
        Some(premiere) => premiere.to_uppercase().chain(lettres).collect(),
        None => s,
    }
}

pub fn nombre_masque(n: Option<i64>) -> String {
    n.map_or_else(|| "moins de 5".to_string(), |n| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_petits_effectifs_restent_masques() {
        assert_eq!(nombre_masque(None), "moins de 5");
        assert_eq!(nombre_masque(Some(12)), "12");
        assert_eq!(libelle_cle("en_vigueur"), "En vigueur");
    }
}
