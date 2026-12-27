//! Libellés du journal des accès santé : affichage seulement.

use ent_web_api::AccesSante;

use crate::noyau::temps::date_heure_paris;

pub fn libelle_categorie(c: &str) -> &'static str {
    match c {
        "fiche" => "Fiche santé",
        "fiche_pdf" => "Fiche santé (PDF)",
        "pai" => "PAI",
        "pai_piece" => "Pièce d'un PAI",
        "pai_organisation" => "Organisation d'un PAI",
        "pai_a_reviser" => "PAI à réviser",
        "passages" => "Passages à l'infirmerie",
        "fiche_urgence" => "Fiche d'urgence minimale",
        "fiche_urgence_complete" => "Fiche d'urgence complète",
        "journal" => "Journal des accès",
        "configuration" => "Configuration",
        "dossier_dpo" => "Dossier d'avis du DPO",
        "registre" => "Registre de l'infirmerie",
        "registre_export" => "Export du registre",
        "mouvements" => "Présents à l'infirmerie",
        "consignes" => "Consignes de santé",
        "consignes_export" => "Export des consignes",
        "trousses" => "Trousses",
        "crise" => "Situation sanitaire",
        "evictions" => "Évictions",
        "crise_contacts" => "Contacts pour l'ARS",
        "vaccination" => "Statut vaccinal",
        _ => "Autre lecture",
    }
}

pub fn libelle_casquette(c: &str) -> &'static str {
    match c {
        "infirmerie" => "Infirmerie",
        "cpe" => "Vie scolaire",
        "direction" => "Direction",
        "admin" => "Administrateur",
        "prof" => "Professeur",
        "parent" => "Famille",
        "eleve" => "Élève",
        _ => "Personnel",
    }
}

/// Une phrase : quand, qui (profil et début de l'identifiant du compte), quoi.
pub fn resume(a: &AccesSante) -> String {
    let compte = a.lecteur_id.to_string();
    format!(
        "{} · {} (compte {}) · {}",
        date_heure_paris(a.le),
        libelle_casquette(&a.casquette),
        &compte[..8],
        libelle_categorie(&a.categorie),
    )
}

pub fn est_urgence(a: &AccesSante) -> bool {
    a.contexte == "urgence"
}

/// Une urgence dont le cercle n'a pas encore accusé réception.
pub fn a_accuser(a: &AccesSante) -> bool {
    est_urgence(a) && a.vu_le.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn acces(contexte: &str, vu: bool) -> AccesSante {
        let t = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        AccesSante {
            id: Uuid::nil(),
            lecteur_id: Uuid::nil(),
            casquette: "cpe".into(),
            categorie: "fiche_urgence".into(),
            eleve_id: None,
            contexte: contexte.into(),
            motif_urgence: None,
            seuil_depasse: false,
            vu_le: vu.then_some(t),
            le: t,
        }
    }

    #[test]
    fn seule_une_urgence_non_vue_s_accuse() {
        assert!(a_accuser(&acces("urgence", false)));
        assert!(!a_accuser(&acces("urgence", true)));
        assert!(!a_accuser(&acces("ecran", false)));
    }

    #[test]
    fn le_resume_dit_qui_et_quoi() {
        let r = resume(&acces("ecran", false));
        assert!(r.contains("Vie scolaire (compte 00000000)"));
        assert!(r.ends_with("Fiche d'urgence minimale"));
        assert_eq!(libelle_categorie("inconnue"), "Autre lecture");
    }
}
