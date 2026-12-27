//! Mise en place d'une école : préremplissage et contrôles purs, testés sans navigateur.

use chrono::NaiveTime;
use ent_types::referentiel_admin::NiveauDto;
use ent_web_api::{EcoleProfilApi, EcoleProfilSaisiApi, JoursEcoleApi};
use uuid::Uuid;

/// Champs du formulaire ; `jours` va du lundi au dimanche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FicheProfil {
    pub type_ecole: String,
    pub uai: String,
    pub directeur: String,
    pub seuil: String,
    pub mois: String,
    /// « HH:MM » : au-delà, l'appel non clôturé est signalé en retard.
    pub limite_matin: String,
    pub limite_apres_midi: String,
    pub alerte: bool,
    pub jours: [bool; 7],
}

impl FicheProfil {
    /// Profil existant du site, sinon valeurs par défaut (lundi, mardi, jeudi, vendredi ; seuil 4).
    pub fn de(p: Option<&EcoleProfilApi>) -> Self {
        match p {
            Some(e) => {
                let j = &e.jours;
                Self {
                    type_ecole: e.type_ecole.clone(),
                    uai: e.uai_ecole.clone().unwrap_or_default(),
                    directeur: e
                        .directeur_user_id
                        .map(|u| u.to_string())
                        .unwrap_or_default(),
                    seuil: e.seuil_signalement.to_string(),
                    mois: e.mois_signalement.clone(),
                    limite_matin: heure_texte(e.heure_limite_matin, "09:30"),
                    limite_apres_midi: heure_texte(e.heure_limite_apres_midi, "14:30"),
                    alerte: e.alerte_appel_retard.unwrap_or(true),
                    jours: [j.lun, j.mar, j.mer, j.jeu, j.ven, j.sam, j.dim],
                }
            }
            None => Self {
                type_ecole: "elementaire".to_string(),
                uai: String::new(),
                directeur: String::new(),
                seuil: "4".to_string(),
                mois: "civil".to_string(),
                limite_matin: "09:30".to_string(),
                limite_apres_midi: "14:30".to_string(),
                alerte: true,
                jours: [true, true, false, true, true, false, false],
            },
        }
    }
}

fn heure_texte(h: Option<NaiveTime>, defaut: &str) -> String {
    h.map_or_else(|| defaut.to_string(), |h| h.format("%H:%M").to_string())
}

fn heure_saisie(t: &str) -> Result<NaiveTime, String> {
    NaiveTime::parse_from_str(t.trim(), "%H:%M")
        .map_err(|_| "Heure limite de l'appel : au format 09:30.".to_string())
}

/// Saisie prête à envoyer, ou le message à afficher.
pub fn composer_profil(site: &str, f: &FicheProfil) -> Result<EcoleProfilSaisiApi, String> {
    let site_id = Uuid::parse_str(site).map_err(|_| "Choisissez le site.".to_string())?;
    let seuil: i16 = f
        .seuil
        .trim()
        .parse()
        .ok()
        .filter(|s| (1..=31).contains(s))
        .ok_or_else(|| "Seuil de signalement : un nombre de 1 à 31.".to_string())?;
    let [lun, mar, mer, jeu, ven, sam, dim] = f.jours;
    if !f.jours.contains(&true) {
        return Err("Cochez au moins un jour de classe.".to_string());
    }
    let uai = f.uai.trim().to_uppercase();
    Ok(EcoleProfilSaisiApi {
        site_id,
        type_ecole: f.type_ecole.clone(),
        uai_ecole: (!uai.is_empty()).then_some(uai),
        directeur_user_id: Uuid::parse_str(&f.directeur).ok(),
        jours: JoursEcoleApi {
            lun,
            mar,
            mer,
            jeu,
            ven,
            sam,
            dim,
        },
        seuil_signalement: Some(seuil),
        mois_signalement: Some(f.mois.clone()),
        heure_limite_matin: Some(heure_saisie(&f.limite_matin)?),
        heure_limite_apres_midi: Some(heure_saisie(&f.limite_apres_midi)?),
        alerte_appel_retard: Some(f.alerte),
    })
}

/// Niveaux actifs du premier degré, dans l'ordre du référentiel.
pub fn niveaux_ecole(niveaux: &[NiveauDto]) -> Vec<NiveauDto> {
    let mut v: Vec<NiveauDto> = niveaux
        .iter()
        .filter(|n| {
            let code: String = n
                .code
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_uppercase();
            n.actif
                && ["TPS", "PS", "MS", "GS", "CP", "CE1", "CE2", "CM1", "CM2"]
                    .contains(&code.as_str())
        })
        .cloned()
        .collect();
    v.sort_by_key(|n| n.ordre);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profil_par_defaut_puis_refus_de_saisie() {
        let site = Uuid::from_u128(1).to_string();
        let mut f = FicheProfil::de(None);
        let s = composer_profil(&site, &f).unwrap();
        assert!(s.jours.lun && !s.jours.mer && s.directeur_user_id.is_none());
        assert_eq!(s.seuil_signalement, Some(4));
        assert!(composer_profil("", &f).is_err());
        f.seuil = "40".into();
        assert!(composer_profil(&site, &f).is_err());
        f.seuil = "4".into();
        f.jours = [false; 7];
        assert!(composer_profil(&site, &f).is_err());
    }

    #[test]
    fn profil_existant_conserve() {
        let e = EcoleProfilApi {
            id: Uuid::nil(),
            site_id: Uuid::from_u128(1),
            type_ecole: "primaire".into(),
            uai_ecole: Some("0761234A".into()),
            directeur_user_id: Some(Uuid::from_u128(2)),
            jours: JoursEcoleApi {
                lun: true,
                mar: true,
                mer: true,
                jeu: true,
                ven: true,
                sam: false,
                dim: false,
            },
            seuil_signalement: 6,
            mois_signalement: "glissant".into(),
            heure_limite_matin: NaiveTime::from_hms_opt(10, 0, 0),
            heure_limite_apres_midi: None,
            alerte_appel_retard: Some(false),
        };
        let s = composer_profil(&e.site_id.to_string(), &FicheProfil::de(Some(&e))).unwrap();
        assert_eq!(s.directeur_user_id, e.directeur_user_id);
        assert_eq!(s.uai_ecole, e.uai_ecole);
        assert_eq!(s.jours, e.jours);
        assert_eq!(s.seuil_signalement, Some(6));
        assert_eq!(s.heure_limite_matin, e.heure_limite_matin);
        assert_eq!(
            s.heure_limite_apres_midi,
            NaiveTime::from_hms_opt(14, 30, 0)
        );
    }

    #[test]
    fn seuls_les_niveaux_d_ecole() {
        let n = |code: &str, ordre: i16, actif: bool| NiveauDto {
            id: Uuid::from_u128(ordre as u128),
            code: code.into(),
            libelle: code.into(),
            libelle_court: None,
            ordre,
            cycle: None,
            source: "socle".into(),
            actif,
        };
        let l = niveaux_ecole(&[
            n("6EME", 9, true),
            n("CP", 4, true),
            n("GS", 3, true),
            n("CE1", 5, false),
        ]);
        let codes: Vec<&str> = l.iter().map(|n| n.code.as_str()).collect();
        assert_eq!(codes, ["GS", "CP"]);
    }
}
