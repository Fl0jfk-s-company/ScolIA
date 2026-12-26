//! Équipe d'une classe (socle 50, E50-5 et E50-8) : libellés, tri, choix du personnel et contrôle de la saisie,
//! purs et testés sans navigateur. Les règles (un seul titulaire à la fois, classe d'une école, droits) restent au serveur.

use chrono::NaiveDate;
use ent_types::personnels::AgentResumeDto;
use ent_web_api::{MembreEquipeClasseApi, MembreEquipeSaisiApi};
use uuid::Uuid;

/// Fonctions d'équipe, dans l'ordre d'affichage.
pub const FONCTIONS: [(&str, &str); 5] = [
    ("titulaire", "Enseignant titulaire"),
    ("remplacant", "Enseignant remplaçant"),
    ("decloisonne", "Enseignant en décloisonnement"),
    ("decharge", "Enseignant en décharge"),
    ("atsem", "ATSEM"),
];

pub fn libelle_fonction(code: &str) -> &'static str {
    FONCTIONS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Autre fonction")
}

fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « depuis le 01/09/2026 » ou « du 01/09/2026 au 30/06/2027 ».
pub fn libelle_periode(m: &MembreEquipeClasseApi) -> String {
    match m.au {
        None => format!("depuis le {}", date_fr(m.du)),
        Some(au) => format!("du {} au {}", date_fr(m.du), date_fr(au)),
    }
}

/// Le membre est en poste ce jour-là (début et fin compris).
pub fn en_poste(m: &MembreEquipeClasseApi, jour: NaiveDate) -> bool {
    m.du <= jour && m.au.is_none_or(|au| jour <= au)
}

/// Titulaire d'abord, puis remplaçant, décloisonnement, décharge, ATSEM ; à fonction égale, du plus ancien au plus récent.
pub fn trier(mut equipe: Vec<MembreEquipeClasseApi>) -> Vec<MembreEquipeClasseApi> {
    let rang = |f: &str| {
        FONCTIONS
            .iter()
            .position(|(c, _)| *c == f)
            .unwrap_or(FONCTIONS.len())
    };
    equipe.sort_by(|a, b| {
        rang(&a.fonction)
            .cmp(&rang(&b.fonction))
            .then(a.du.cmp(&b.du))
            .then(a.id.cmp(&b.id))
    });
    equipe
}

/// Personnel que l'on peut affecter : un compte de connexion, un agent ni parti ni à l'identité restreinte.
/// Options (identifiant du compte, « Nom — fonction »), par ordre alphabétique.
pub fn candidats(agents: &[AgentResumeDto]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = agents
        .iter()
        .filter(|a| a.user_id.is_some() && a.etat != "parti" && !a.identite_restreinte)
        .map(|a| {
            let libelle = match a
                .fonction_libelle
                .as_deref()
                .filter(|f| !f.trim().is_empty())
            {
                Some(f) => format!("{} — {}", a.nom_affiche, f),
                None => a.nom_affiche.clone(),
            };
            (
                a.user_id.map(|u| u.to_string()).unwrap_or_default(),
                libelle,
            )
        })
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    v
}

/// Nom d'un compte d'après l'annuaire ; « Personne hors annuaire » si l'annuaire ne la cite pas (droits, départ).
pub fn nom_membre(agents: &[AgentResumeDto], user_id: Uuid) -> String {
    agents
        .iter()
        .find(|a| a.user_id == Some(user_id) && !a.identite_restreinte)
        .map(|a| a.nom_affiche.clone())
        .unwrap_or_else(|| "Personne hors annuaire".to_string())
}

/// Compose le corps de l'affectation ; un message en français pour le premier champ à corriger.
pub fn composer(
    user_id: &str,
    fonction: &str,
    du: &str,
    au: &str,
) -> Result<MembreEquipeSaisiApi, String> {
    let user_id =
        Uuid::parse_str(user_id.trim()).map_err(|_| "Choisissez la personne.".to_string())?;
    if !FONCTIONS.iter().any(|(c, _)| *c == fonction) {
        return Err("Choisissez la fonction.".into());
    }
    let du = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de début.".to_string())?;
    let au = if au.trim().is_empty() {
        None
    } else {
        let a = NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d")
            .map_err(|_| "La date de fin n'est pas valide.".to_string())?;
        if a < du {
            return Err("La fin ne peut pas précéder le début.".into());
        }
        Some(a)
    };
    Ok(MembreEquipeSaisiApi {
        user_id,
        fonction: fonction.to_string(),
        du,
        au,
    })
}

/// Résumé affiché sous le titre : combien de personnes sont en poste ce jour-là.
pub fn resume(equipe: &[MembreEquipeClasseApi], jour: NaiveDate) -> String {
    let n = equipe.iter().filter(|m| en_poste(m, jour)).count();
    match n {
        0 => "Personne n'est en poste dans cette classe aujourd'hui.".to_string(),
        1 => "1 personne en poste aujourd'hui.".to_string(),
        n => format!("{n} personnes en poste aujourd'hui."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn membre(id: u128, fonction: &str, du: &str, au: Option<&str>) -> MembreEquipeClasseApi {
            nom: None,
        MembreEquipeClasseApi {
            id: Uuid::from_u128(id),
            user_id: Uuid::from_u128(100 + id),
            fonction: fonction.into(),
            du: jour(du),
            au: au.map(jour),
        }
    }

    fn agent(
        user: Option<u128>,
        nom: &str,
        fonction: Option<&str>,
        etat: &str,
        restreint: bool,
    ) -> AgentResumeDto {
        AgentResumeDto {
            agent_id: Uuid::from_u128(999),
            nom_affiche: nom.into(),
            fonction_code: None,
            fonction_libelle: fonction.map(String::from),
            famille: None,
            etat: etat.into(),
            email: None,
            user_id: user.map(Uuid::from_u128),
            identite_restreinte: restreint,
        }
    }

    #[test]
    fn libelles_et_periodes() {
        assert_eq!(libelle_fonction("atsem"), "ATSEM");
        assert_eq!(libelle_fonction("zzz"), "Autre fonction");
        let a = membre(1, "titulaire", "2026-09-01", None);
        let b = membre(2, "remplacant", "2026-12-14", Some("2026-12-18"));
        assert_eq!(libelle_periode(&a), "depuis le 01/09/2026");
        assert_eq!(libelle_periode(&b), "du 14/12/2026 au 18/12/2026");
    }

    #[test]
    fn en_poste_inclut_les_bornes() {
        let b = membre(2, "remplacant", "2026-12-14", Some("2026-12-18"));
        assert!(en_poste(&b, jour("2026-12-14")));
        assert!(en_poste(&b, jour("2026-12-18")));
        assert!(!en_poste(&b, jour("2026-12-13")));
        assert!(!en_poste(&b, jour("2026-12-19")));
        let a = membre(1, "titulaire", "2026-09-01", None);
        assert!(en_poste(&a, jour("2030-01-01")));
    }

    #[test]
    fn tri_par_fonction_puis_date() {
        let t = trier(vec![
            membre(1, "atsem", "2026-09-01", None),
            membre(2, "remplacant", "2026-12-14", Some("2026-12-18")),
            membre(3, "titulaire", "2026-09-01", None),
            membre(4, "remplacant", "2026-10-01", Some("2026-10-05")),
        ]);
        let ids: Vec<u128> = t.iter().map(|m| m.id.as_u128()).collect();
        assert_eq!(ids, vec![3, 4, 2, 1]);
    }

    #[test]
    fn candidats_filtres_et_tries() {
        let agents = vec![
            agent(
                Some(7),
                "Zélie Martin",
                Some("Professeure des écoles"),
                "actif",
                false,
            ),
            agent(Some(8), "Alice Durand", None, "prevu", false),
            agent(None, "Sans Compte", None, "actif", false),
            agent(Some(9), "Parti Loin", None, "parti", false),
            agent(Some(10), "Identité Cachée", None, "actif", true),
        ];
        let c = candidats(&agents);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].1, "Alice Durand");
        assert_eq!(c[1].1, "Zélie Martin — Professeure des écoles");
        assert_eq!(c[0].0, Uuid::from_u128(8).to_string());
    }

    #[test]
    fn nom_membre_se_lit_a_l_annuaire() {
        let agents = vec![
            agent(Some(7), "Zélie Martin", None, "actif", false),
            agent(Some(10), "Cachée", None, "actif", true),
        ];
        assert_eq!(nom_membre(&agents, Uuid::from_u128(7)), "Zélie Martin");
        assert_eq!(
            nom_membre(&agents, Uuid::from_u128(10)),
            "Personne hors annuaire"
        );
        assert_eq!(
            nom_membre(&agents, Uuid::from_u128(99)),
            "Personne hors annuaire"
        );
    }

    #[test]
    fn composer_controle_chaque_champ() {
        let u = Uuid::from_u128(5).to_string();
        assert_eq!(
            composer("", "titulaire", "2026-09-01", "").unwrap_err(),
            "Choisissez la personne."
        );
        assert_eq!(
            composer(&u, "directeur", "2026-09-01", "").unwrap_err(),
            "Choisissez la fonction."
        );
        assert_eq!(
            composer(&u, "atsem", "01/09/2026", "").unwrap_err(),
            "Indiquez la date de début."
        );
        assert_eq!(
            composer(&u, "atsem", "2026-09-01", "demain").unwrap_err(),
            "La date de fin n'est pas valide."
        );
        assert_eq!(
            composer(&u, "atsem", "2026-09-01", "2026-08-31").unwrap_err(),
            "La fin ne peut pas précéder le début."
        );
        let ok = composer(&u, "atsem", "2026-09-01", "").unwrap();
        assert_eq!((ok.fonction.as_str(), ok.au), ("atsem", None));
        let borne = composer(&u, "remplacant", "2026-12-14", "2026-12-14").unwrap();
        assert_eq!(borne.au, Some(jour("2026-12-14")));
    }

    #[test]
    fn resume_compte_les_personnes_en_poste() {
        let e = vec![
            membre(1, "titulaire", "2026-09-01", None),
            membre(2, "remplacant", "2026-12-14", Some("2026-12-18")),
        ];
        assert_eq!(
            resume(&e, jour("2026-12-15")),
            "2 personnes en poste aujourd'hui."
        );
        assert_eq!(
            resume(&e, jour("2026-12-19")),
            "1 personne en poste aujourd'hui."
        );
        assert_eq!(
            resume(&[], jour("2026-12-19")),
            "Personne n'est en poste dans cette classe aujourd'hui."
        );
    }
}
