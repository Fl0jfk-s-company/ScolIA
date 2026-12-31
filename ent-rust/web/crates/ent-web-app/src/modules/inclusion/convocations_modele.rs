//! Logique d'écran pure de « Mes convocations » (sans Leptos ni réseau) : libellés, ordre, langue demandée.
//! Le modèle traduit n'est affiché que s'il porte bien la langue demandée ; sinon l'écran reste en français.

use ent_types::inclusion::MaConvocationDto;

pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "equipe_educative" => "Équipe éducative",
        "ess" => "Équipe de suivi de la scolarisation (ESS)",
        "suivi" => "Réunion de suivi",
        "bilan" => "Bilan",
        _ => "Réunion",
    }
}

pub fn libelle_statut(code: &str) -> &'static str {
    match code {
        "planifiee" => "Prévue",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "Statut inconnu",
    }
}

pub fn libelle_qualite(code: &str) -> &'static str {
    match code {
        "famille" => "Famille",
        "eleve" => "Élève",
        "enseignant_referent" => "Enseignant référent",
        "professeur" => "Professeur",
        "aesh" => "AESH",
        "cpe" => "CPE",
        "infirmiere" => "Infirmière",
        "psychologue" => "Psychologue",
        "direction" => "Direction",
        "autre" => "Autre",
        _ => "Participant",
    }
}

pub fn libelle_decision(code: &str) -> &'static str {
    match code {
        "mesure_ajoutee" => "Mesure ajoutée",
        "mesure_retiree" => "Mesure retirée",
        "demande_mdph" => "Demande à la MDPH",
        "orientation" => "Orientation",
        "autre" => "Autre décision",
        _ => "Décision",
    }
}

/// Réunions à venir d'abord (de la plus proche à la plus lointaine), puis les passées de la plus récente à la plus
/// ancienne, à partir du jour donné.
pub fn ordonner(
    liste: &[MaConvocationDto],
    aujourdhui: chrono::NaiveDate,
) -> Vec<&MaConvocationDto> {
    let mut v: Vec<&MaConvocationDto> = liste.iter().collect();
    v.sort_by(|a, b| {
        let (pa, pb) = (a.jour < aujourdhui, b.jour < aujourdhui);
        pa.cmp(&pb).then_with(|| {
            if pa {
                b.jour.cmp(&a.jour)
            } else {
                a.jour.cmp(&b.jour)
            }
        })
    });
    v
}

/// Langue demandée, comme le serveur la lit : 2 ou 3 lettres ASCII minuscules, sans trim ni mise en minuscules.
/// Champ vide = pas de langue demandée.
pub fn langue_demandee(saisie: &str) -> Result<Option<String>, &'static str> {
    if saisie.is_empty() {
        return Ok(None);
    }
    if super::modeles_modele::langue_valide(saisie) {
        Ok(Some(saisie.to_string()))
    } else {
        Err("Code de 2 ou 3 lettres minuscules, sans espace (par exemple ar, uk, ro).")
    }
}

/// Le modèle traduit n'est montré que s'il porte la langue demandée (comme sur mobile).
pub fn modele_a_afficher<'a>(
    c: &'a MaConvocationDto,
    langue: Option<&str>,
) -> Option<&'a ent_types::inclusion::ModeleTraduitDto> {
    let l = langue?;
    c.modele_traduit.as_ref().filter(|m| m.langue == l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone, Utc};
    use ent_types::inclusion::ModeleTraduitDto;
    use uuid::Uuid;

    fn jour(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn conv(id: u128, d: NaiveDate) -> MaConvocationDto {
        MaConvocationDto {
            reunion_id: Uuid::from_u128(id),
            eleve_id: Uuid::nil(),
            nom: "N".into(),
            prenom: "P".into(),
            nature: "ess".into(),
            jour: d,
            heure: None,
            lieu: None,
            statut: "planifiee".into(),
            qualite: "famille".into(),
            releve: None,
            accuse_convocation: false,
            accuse_releve: false,
            modele_traduit: None,
        }
    }

    #[test]
    fn libelles_connus_et_replis() {
        assert_eq!(
            libelle_nature("ess"),
            "Équipe de suivi de la scolarisation (ESS)"
        );
        assert_eq!(libelle_nature("x"), "Réunion");
        assert_eq!(libelle_statut("annulee"), "Annulée");
        assert_eq!(libelle_statut("x"), "Statut inconnu");
        assert_eq!(libelle_qualite("aesh"), "AESH");
        assert_eq!(libelle_qualite("x"), "Participant");
        assert_eq!(libelle_decision("demande_mdph"), "Demande à la MDPH");
        assert_eq!(libelle_decision("x"), "Décision");
    }

    #[test]
    fn a_venir_d_abord_puis_passees_recentes_en_premier() {
        let aujourdhui = jour(12, 10);
        let l = vec![
            conv(1, jour(11, 1)),
            conv(2, jour(12, 20)),
            conv(3, jour(12, 12)),
            conv(4, jour(12, 1)),
            conv(5, jour(12, 10)),
        ];
        let ids: Vec<u128> = ordonner(&l, aujourdhui)
            .iter()
            .map(|c| c.reunion_id.as_u128())
            .collect();
        // Aujourd'hui compte comme à venir.
        assert_eq!(ids, vec![5, 3, 2, 4, 1]);
    }

    #[test]
    fn langue_comme_le_serveur() {
        assert_eq!(langue_demandee(""), Ok(None));
        assert_eq!(langue_demandee("ar"), Ok(Some("ar".to_string())));
        assert_eq!(langue_demandee("ron"), Ok(Some("ron".to_string())));
        for mauvaise in ["a", "FR", " fr", "fr ", "abcd", "f1", "é"] {
            assert!(langue_demandee(mauvaise).is_err(), "{mauvaise}");
        }
    }

    #[test]
    fn le_modele_n_est_montre_que_dans_la_langue_demandee() {
        let mut c = conv(1, jour(12, 12));
        assert!(modele_a_afficher(&c, Some("ar")).is_none());
        c.modele_traduit = Some(ModeleTraduitDto {
            id: Uuid::nil(),
            code: "convocation_reunion".into(),
            langue: "ar".into(),
            version: 2,
            texte: "t".into(),
            valide_le: Utc.with_ymd_and_hms(2026, 12, 1, 8, 0, 0).unwrap(),
        });
        assert!(modele_a_afficher(&c, Some("ar")).is_some());
        assert!(modele_a_afficher(&c, Some("uk")).is_none());
        assert!(modele_a_afficher(&c, None).is_none());
    }
}
