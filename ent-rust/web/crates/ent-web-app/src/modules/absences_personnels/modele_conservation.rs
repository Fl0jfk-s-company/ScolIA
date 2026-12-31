//! Conservation des absences (ABP-161 à 164) et export de ses propres absences (ABP-149) : parties pures, testées.

use ent_types::absences_personnels::{AbsenceDto, GelDto, PurgeAVenirDto};

use super::modele::{libelle_etat, libelle_periode, libelle_traitement};

/// Motifs codés d'une purge à la demande (mêmes codes que le serveur).
pub const MOTIFS_PURGE: &[(&str, &str)] = &[
    ("demande_agent", "Demande de la personne"),
    ("erreur_depot", "Dépôt par erreur"),
    ("contentieux_clos", "Contentieux clos"),
    ("autre", "Autre"),
];

pub fn libelle_gel(g: &GelDto) -> String {
    let fin = g.au.map_or_else(
        || "sans date de fin".to_string(),
        |d| format!("jusqu'au {}", d.format("%d/%m/%Y")),
    );
    let mut t = format!("Depuis le {}, {fin} : {}", g.du.format("%d/%m/%Y"), g.motif);
    if let Some(l) = g.leve_le {
        t.push_str(&format!(" (levé le {})", l.format("%d/%m/%Y")));
    }
    t
}

pub fn libelle_purge(p: &PurgeAVenirDto) -> String {
    let quand = p.purge_prevue_le.map_or_else(
        || "date non calculée".to_string(),
        |d| d.format("%d/%m/%Y").to_string(),
    );
    if p.gelee {
        format!(
            "{} : suspendue par un gel (prévue le {quand})",
            p.type_piece
        )
    } else {
        format!("{} : effacement prévu le {quand}", p.type_piece)
    }
}

/// Une cellule CSV : toujours entre guillemets ; un début de formule est neutralisé (le fichier s'ouvre dans un tableur).
fn cellule(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

/// Mes absences en CSV (séparateur point-virgule, avec marque UTF-8 pour le tableur).
pub fn csv_mes_absences(liste: &[AbsenceDto]) -> String {
    let mut t = String::from("\u{feff}Période;État;Nature;Traitement;Précision\r\n");
    for a in liste {
        let ligne = [
            libelle_periode(a.debut, a.fin),
            libelle_etat(&a.etat).to_string(),
            a.nature_libelle.clone().unwrap_or_default(),
            a.traitement
                .as_deref()
                .map(|x| libelle_traitement(x).to_string())
                .unwrap_or_default(),
            a.texte_libre.clone().unwrap_or_default(),
        ];
        t.push_str(
            &ligne
                .iter()
                .map(|c| cellule(c))
                .collect::<Vec<_>>()
                .join(";"),
        );
        t.push_str("\r\n");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_cellule_neutralise_les_formules_et_echappe_les_guillemets() {
        assert_eq!(cellule("=1+1"), "\"'=1+1\"");
        assert_eq!(cellule("dit \"oui\""), "\"dit \"\"oui\"\"\"");
        assert!(csv_mes_absences(&[]).contains("Période;État"));
    }
}
