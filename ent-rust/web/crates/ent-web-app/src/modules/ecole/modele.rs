//! Écoles (socle 50) : présentation pure des profils d'école, testée sans navigateur.

use ent_web_api::{EcoleProfilApi, JoursEcoleApi};

pub fn libelle_type(t: &str) -> &'static str {
    match t {
        "maternelle" => "Maternelle",
        "elementaire" => "Élémentaire",
        "primaire" => "Primaire",
        _ => "École",
    }
}

/// « lun, mar, jeu, ven » : les jours de classe, dans l'ordre de la semaine.
pub fn libelle_jours(j: &JoursEcoleApi) -> String {
    let jours = [
        (j.lun, "lun"),
        (j.mar, "mar"),
        (j.mer, "mer"),
        (j.jeu, "jeu"),
        (j.ven, "ven"),
        (j.sam, "sam"),
        (j.dim, "dim"),
    ];
    let v: Vec<&str> = jours.iter().filter(|(a, _)| *a).map(|(_, n)| *n).collect();
    if v.is_empty() {
        "—".to_string()
    } else {
        v.join(", ")
    }
}

pub fn libelle_seuil(e: &EcoleProfilApi) -> String {
    let mois = if e.mois_signalement == "glissant" {
        "sur 30 jours glissants"
    } else {
        "par mois civil"
    };
    let n = e.seuil_signalement;
    format!("{n} demi-journée{} {mois}", if n > 1 { "s" } else { "" })
}

pub fn libelle_uai(e: &EcoleProfilApi) -> String {
    e.uai_ecole.clone().unwrap_or_else(|| "—".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn ecole(seuil: i16, mois: &str, uai: Option<&str>) -> EcoleProfilApi {
        EcoleProfilApi {
            id: Uuid::nil(),
            site_id: Uuid::nil(),
            type_ecole: "elementaire".into(),
            uai_ecole: uai.map(str::to_string),
            directeur_user_id: None,
            jours: JoursEcoleApi {
                lun: true,
                mar: true,
                mer: false,
                jeu: true,
                ven: true,
                sam: false,
                dim: false,
            },
            seuil_signalement: seuil,
            mois_signalement: mois.into(),
            heure_limite_matin: None,
            heure_limite_apres_midi: None,
            alerte_appel_retard: None,
        }
    }

    #[test]
    fn presentation() {
        let e = ecole(4, "civil", Some("0761234A"));
        assert_eq!(libelle_jours(&e.jours), "lun, mar, jeu, ven");
        assert_eq!(libelle_seuil(&e), "4 demi-journées par mois civil");
        assert_eq!(
            libelle_seuil(&ecole(1, "glissant", None)),
            "1 demi-journée sur 30 jours glissants"
        );
        assert_eq!(libelle_uai(&ecole(4, "civil", None)), "—");
        assert_eq!(libelle_type("maternelle"), "Maternelle");
        assert_eq!(libelle_type("?"), "École");
    }
}
