//! Logique d'écran de l'hébergement et des réglages de l'internat (socle 41, lot I1) :
//! composition d'une zone, d'une chambre, d'une neutralisation de lit et des réglages. Pure : ni
//! Leptos ni réseau. Les règles (public de la chambre, relogement, droits) restent côté serveur.

use chrono::{NaiveDate, NaiveTime};
use ent_types::internat::{
    ChambreEtendueDto, ChambreSaisieDto, NeutraliserLitDto, ParametresInternatDto,
    ParametresInternatModifDto, ZoneDto, ZoneModifDto, ZoneSaisieDto,
};
use uuid::Uuid;

use super::modele_commun::ErreurChamp;

pub const PUBLICS_CHAMBRE: [(&str, &str); 2] = [("filles", "Filles"), ("garcons", "Garçons")];
pub const PUBLICS_ZONE: [(&str, &str); 3] = [
    ("filles", "Filles"),
    ("garcons", "Garçons"),
    ("commun", "Parties communes"),
];
pub const MOTIFS_LIT: [(&str, &str); 4] = [
    ("casse", "Lit cassé"),
    ("accueil_urgence", "Accueil d'urgence"),
    ("travaux", "Travaux"),
    ("autre", "Autre"),
];
pub const MAJEUR_INFO: [(&str, &str); 3] = [
    ("toujours", "Toujours"),
    (
        "si_a_charge",
        "Si les parents l'ont à charge (pas encore distingué : aucun envoi)",
    ),
    ("jamais", "Jamais"),
];

fn err<T>(champ: &str, m: &str) -> Result<T, Vec<ErreurChamp>> {
    Err(vec![(champ.to_string(), m.to_string())])
}

pub fn libelle_etat_chambre(code: &str) -> &'static str {
    match code {
        "active" => "Active",
        "fermee" => "Fermée",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn libelle_motif_lit(code: &str) -> String {
    MOTIFS_LIT
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

/// Une zone est fermée tant qu'une fermeture couvre le jour (sans fin = jusqu'à nouvel ordre).
pub fn zone_fermee(z: &ZoneDto, jour: NaiveDate) -> bool {
    match (z.ferme_du, z.ferme_au) {
        (Some(d), Some(a)) => d <= jour && jour <= a,
        (Some(d), None) => d <= jour,
        _ => false,
    }
}

pub fn texte_zone_fermee(z: &ZoneDto) -> Option<String> {
    let d = z.ferme_du?;
    Some(match z.ferme_au {
        Some(a) => format!(
            "Fermée du {} au {}",
            d.format("%d/%m/%Y"),
            a.format("%d/%m/%Y")
        ),
        None => format!(
            "Fermée depuis le {} jusqu'à nouvel ordre",
            d.format("%d/%m/%Y")
        ),
    })
}

pub fn composer_zone(
    batiment: &str,
    code: &str,
    libelle: &str,
    public: &str,
) -> Result<ZoneSaisieDto, Vec<ErreurChamp>> {
    let Ok(batiment_id) = batiment.trim().parse::<Uuid>() else {
        return err("zon-batiment", "Indiquez l'identifiant du bâtiment.");
    };
    let (code, libelle) = (code.trim(), libelle.trim());
    if code.is_empty() || code.chars().count() > 20 {
        return err("zon-code", "Un code de 1 à 20 caractères est requis.");
    }
    if libelle.is_empty() || libelle.chars().count() > 80 {
        return err("zon-libelle", "Un libellé de 1 à 80 caractères est requis.");
    }
    if !PUBLICS_ZONE.iter().any(|(c, _)| *c == public) {
        return err("zon-public", "Choisissez le public de la zone.");
    }
    Ok(ZoneSaisieDto {
        batiment_id,
        code: code.to_string(),
        libelle: libelle.to_string(),
        public: public.to_string(),
        ordre: None,
    })
}

/// Fermeture (travaux) : début obligatoire, fin facultative (jusqu'à nouvel ordre).
pub fn composer_fermeture_zone(du: &str, au: &str) -> Result<ZoneModifDto, Vec<ErreurChamp>> {
    let Ok(du) = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d") else {
        return err("zon-du", "Indiquez le premier jour de fermeture.");
    };
    let au = match au.trim() {
        "" => None,
        t => match NaiveDate::parse_from_str(t, "%Y-%m-%d") {
            Ok(a) if a >= du => Some(a),
            Ok(_) => return err("zon-au", "La réouverture doit suivre la fermeture."),
            Err(_) => return err("zon-au", "Date de réouverture invalide."),
        },
    };
    Ok(ZoneModifDto {
        ferme_du: Some(du),
        ferme_au: au,
        ..ZoneModifDto::default()
    })
}

pub fn composer_reouverture_zone() -> ZoneModifDto {
    ZoneModifDto {
        rouvrir: true,
        ..ZoneModifDto::default()
    }
}

#[derive(Clone, Debug, Default)]
pub struct SaisieChambre {
    pub batiment: String,
    pub etage: String,
    pub code: String,
    pub capacite: String,
    pub public: String,
    pub zone: String,
    pub pmr: bool,
    pub douche: bool,
    pub lavabo: bool,
    pub bureau: bool,
    pub notes: String,
}

pub fn composer_chambre(s: &SaisieChambre) -> Result<ChambreSaisieDto, Vec<ErreurChamp>> {
    let (batiment, code) = (s.batiment.trim(), s.code.trim());
    if batiment.is_empty() || batiment.chars().count() > 40 {
        return err(
            "cha-batiment",
            "Un nom de bâtiment de 1 à 40 caractères est requis.",
        );
    }
    if code.is_empty() || code.chars().count() > 20 {
        return err("cha-code", "Un code de 1 à 20 caractères est requis.");
    }
    let etage = match s.etage.trim() {
        "" => 0,
        t => match t.parse::<i16>() {
            Ok(e) if (-3..=30).contains(&e) => e,
            _ => return err("cha-etage", "Étage de -3 à 30."),
        },
    };
    let capacite = match s.capacite.trim().parse::<i16>() {
        Ok(c) if (1..=8).contains(&c) => c,
        _ => return err("cha-capacite", "Une chambre compte de 1 à 8 lits."),
    };
    if !PUBLICS_CHAMBRE.iter().any(|(c, _)| *c == s.public) {
        return err(
            "cha-public",
            "Une chambre est pour les filles ou pour les garçons (jamais mixte).",
        );
    }
    let notes = s.notes.trim();
    if notes.chars().count() > 500 {
        return err("cha-notes", "Notes trop longues (500 caractères au plus).");
    }
    Ok(ChambreSaisieDto {
        zone_id: s.zone.parse::<Uuid>().ok(),
        batiment: batiment.to_string(),
        etage,
        code: code.to_string(),
        capacite,
        public: s.public.clone(),
        accessible_pmr: s.pmr,
        douche: s.douche,
        lavabo: s.lavabo,
        bureau: s.bureau,
        notes_entretien: (!notes.is_empty()).then(|| notes.to_string()),
    })
}

pub fn composer_neutralisation(
    du: &str,
    au: &str,
    motif: &str,
) -> Result<NeutraliserLitDto, Vec<ErreurChamp>> {
    let Ok(du) = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d") else {
        return err("lit-du", "Indiquez le premier jour.");
    };
    let au = match au.trim() {
        "" => None,
        t => match NaiveDate::parse_from_str(t, "%Y-%m-%d") {
            Ok(a) if a >= du => Some(a),
            _ => return err("lit-au", "La fin doit suivre le début."),
        },
    };
    if !MOTIFS_LIT.iter().any(|(c, _)| *c == motif) {
        return err("lit-motif", "Choisissez le motif.");
    }
    Ok(NeutraliserLitDto {
        du,
        au,
        motif_code: motif.to_string(),
    })
}

/// Les chambres d'une zone, ou sans zone quand `zone` est `None`.
pub fn chambres_de(chambres: &[ChambreEtendueDto], zone: Option<Uuid>) -> Vec<ChambreEtendueDto> {
    let mut v: Vec<ChambreEtendueDto> = chambres
        .iter()
        .filter(|c| c.zone_id == zone && c.actif)
        .cloned()
        .collect();
    v.sort_by(|a, b| (&a.batiment, a.etage, &a.code).cmp(&(&b.batiment, b.etage, &b.code)));
    v
}

#[derive(Clone, Debug)]
pub struct SaisieReglages {
    pub annonce: String,
    pub appel: String,
    pub retard: String,
    pub vendredi: String,
    pub jour_bilan: String,
    pub voisins: bool,
    pub telephones: bool,
    pub honorabilite: bool,
    pub impression: bool,
    pub majeur: String,
    pub familles_absence: bool,
    pub recap_hebdo: bool,
}

impl SaisieReglages {
    pub fn depuis(p: &ParametresInternatDto) -> Self {
        let h = |t: NaiveTime| t.format("%H:%M").to_string();
        Self {
            annonce: h(p.heure_limite_annonce),
            appel: h(p.heure_limite_appel),
            retard: p.seuil_retard_minutes.to_string(),
            vendredi: h(p.heure_recuperation_vendredi),
            jour_bilan: p.jour_bilan.to_string(),
            voisins: p.voisins_visibles_familles,
            telephones: p.depot_telephones,
            honorabilite: p.garde_honorabilite,
            impression: p.impression_presents,
            majeur: p.majeur_info_parents.clone(),
            familles_absence: p.informer_familles_absence_nuit,
            recap_hebdo: p.recap_hebdo_familles,
        }
    }
}

pub fn composer_reglages(
    s: &SaisieReglages,
) -> Result<ParametresInternatModifDto, Vec<ErreurChamp>> {
    let heure = |t: &str, champ: &str, m: &str| {
        NaiveTime::parse_from_str(t.trim(), "%H:%M")
            .or_else(|_| NaiveTime::parse_from_str(t.trim(), "%H:%M:%S"))
            .map_err(|_| vec![(champ.to_string(), m.to_string())])
    };
    let annonce = heure(
        &s.annonce,
        "par-annonce",
        "Heure limite d'annonce invalide.",
    )?;
    let appel = heure(&s.appel, "par-appel", "Heure limite d'appel invalide.")?;
    let vendredi = heure(
        &s.vendredi,
        "par-vendredi",
        "Heure de récupération invalide.",
    )?;
    let retard = match s.retard.trim().parse::<i16>() {
        Ok(r) if (0..=240).contains(&r) => r,
        _ => return err("par-retard", "Seuil de retard de 0 à 240 minutes."),
    };
    let jour = match s.jour_bilan.trim().parse::<i16>() {
        Ok(j) if (1..=7).contains(&j) => j,
        _ => return err("par-bilan", "Jour du bilan de 1 (lundi) à 7 (dimanche)."),
    };
    if !MAJEUR_INFO.iter().any(|(c, _)| *c == s.majeur) {
        return err(
            "par-majeur",
            "Choisissez la règle d'information des parents d'un majeur.",
        );
    }
    Ok(ParametresInternatModifDto {
        heure_limite_annonce: Some(annonce),
        heure_limite_appel: Some(appel),
        seuil_retard_minutes: Some(retard),
        heure_recuperation_vendredi: Some(vendredi),
        jour_bilan: Some(jour),
        voisins_visibles_familles: Some(s.voisins),
        depot_telephones: Some(s.telephones),
        garde_honorabilite: Some(s.honorabilite),
        impression_presents: Some(s.impression),
        majeur_info_parents: Some(s.majeur.clone()),
        informer_familles_absence_nuit: Some(s.familles_absence),
        recap_hebdo_familles: Some(s.recap_hebdo),
        rythme_defaut: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::internat::JoursRythmeDto;

    fn d(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, j).unwrap()
    }

    fn zone(du: Option<NaiveDate>, au: Option<NaiveDate>) -> ZoneDto {
        ZoneDto {
            id: Uuid::from_u128(1),
            batiment_id: Uuid::from_u128(2),
            code: "A".into(),
            libelle: "Aile A".into(),
            public: "filles".into(),
            ordre: 1,
            ferme_du: du,
            ferme_au: au,
        }
    }

    fn saisie_chambre() -> SaisieChambre {
        SaisieChambre {
            batiment: "Nord".into(),
            etage: "1".into(),
            code: "12".into(),
            capacite: "4".into(),
            public: "filles".into(),
            ..SaisieChambre::default()
        }
    }

    fn parametres() -> ParametresInternatDto {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        ParametresInternatDto {
            heure_limite_annonce: t(17, 0),
            heure_limite_appel: t(21, 30),
            seuil_retard_minutes: 15,
            heure_recuperation_vendredi: t(16, 30),
            jour_bilan: 1,
            voisins_visibles_familles: false,
            depot_telephones: true,
            garde_honorabilite: true,
            impression_presents: true,
            majeur_info_parents: "si_a_charge".into(),
            informer_familles_absence_nuit: true,
            recap_hebdo_familles: true,
            rythme_defaut: JoursRythmeDto {
                dimanche: true,
                lundi: true,
                mardi: true,
                mercredi: true,
                jeudi: true,
                vendredi: false,
                samedi: false,
            },
        }
    }

    #[test]
    fn fermeture_d_une_zone() {
        assert!(zone_fermee(&zone(Some(d(5)), None), d(9)));
        assert!(!zone_fermee(&zone(Some(d(5)), Some(d(7))), d(9)));
        assert!(!zone_fermee(&zone(None, None), d(9)));
        assert!(texte_zone_fermee(&zone(Some(d(5)), None))
            .unwrap()
            .contains("nouvel ordre"));
        assert!(texte_zone_fermee(&zone(None, None)).is_none());
    }

    #[test]
    fn creation_de_zone() {
        let b = Uuid::from_u128(9).to_string();
        assert!(composer_zone("x", "A", "Aile", "filles").is_err());
        assert!(composer_zone(&b, "", "Aile", "filles").is_err());
        assert!(composer_zone(&b, "A", " ", "filles").is_err());
        assert!(composer_zone(&b, "A", "Aile", "mixte").is_err());
        assert_eq!(
            composer_zone(&b, "A", "Aile A", "commun").unwrap().public,
            "commun"
        );
    }

    #[test]
    fn fermeture_et_reouverture() {
        assert!(composer_fermeture_zone("", "").is_err());
        assert!(composer_fermeture_zone("2026-12-05", "2026-12-01").is_err());
        let f = composer_fermeture_zone("2026-12-05", "").unwrap();
        assert!(f.ferme_au.is_none() && !f.rouvrir);
        assert!(composer_reouverture_zone().rouvrir);
    }

    #[test]
    fn chambre_jamais_mixte_et_bornee() {
        assert!(composer_chambre(&saisie_chambre()).is_ok());
        for (champ, s) in [
            (
                "cha-batiment",
                SaisieChambre {
                    batiment: "".into(),
                    ..saisie_chambre()
                },
            ),
            (
                "cha-code",
                SaisieChambre {
                    code: "".into(),
                    ..saisie_chambre()
                },
            ),
            (
                "cha-etage",
                SaisieChambre {
                    etage: "99".into(),
                    ..saisie_chambre()
                },
            ),
            (
                "cha-capacite",
                SaisieChambre {
                    capacite: "9".into(),
                    ..saisie_chambre()
                },
            ),
            (
                "cha-capacite",
                SaisieChambre {
                    capacite: "0".into(),
                    ..saisie_chambre()
                },
            ),
            (
                "cha-public",
                SaisieChambre {
                    public: "mixte".into(),
                    ..saisie_chambre()
                },
            ),
            (
                "cha-notes",
                SaisieChambre {
                    notes: "x".repeat(501),
                    ..saisie_chambre()
                },
            ),
        ] {
            assert_eq!(composer_chambre(&s).unwrap_err()[0].0, champ);
        }
        let c = composer_chambre(&SaisieChambre {
            zone: Uuid::from_u128(3).to_string(),
            pmr: true,
            ..saisie_chambre()
        })
        .unwrap();
        assert!(c.accessible_pmr && c.zone_id.is_some());
    }

    #[test]
    fn neutralisation_d_un_lit() {
        assert!(composer_neutralisation("", "", "casse").is_err());
        assert!(composer_neutralisation("2026-12-05", "2026-12-01", "casse").is_err());
        assert!(composer_neutralisation("2026-12-05", "", "fete").is_err());
        let n = composer_neutralisation("2026-12-05", "", "travaux").unwrap();
        assert!(n.au.is_none() && n.motif_code == "travaux");
        assert_eq!(libelle_motif_lit("accueil_urgence"), "Accueil d'urgence");
    }

    #[test]
    fn reglages_aller_retour() {
        let s = SaisieReglages::depuis(&parametres());
        assert_eq!(s.annonce, "17:00");
        let m = composer_reglages(&s).unwrap();
        assert_eq!(m.seuil_retard_minutes, Some(15));
        assert_eq!(m.majeur_info_parents.as_deref(), Some("si_a_charge"));
        assert!(m.rythme_defaut.is_none());
    }

    #[test]
    fn reglages_refuses_si_incoherents() {
        let base = SaisieReglages::depuis(&parametres());
        for (champ, s) in [
            (
                "par-annonce",
                SaisieReglages {
                    annonce: "tard".into(),
                    ..base.clone()
                },
            ),
            (
                "par-retard",
                SaisieReglages {
                    retard: "500".into(),
                    ..base.clone()
                },
            ),
            (
                "par-bilan",
                SaisieReglages {
                    jour_bilan: "8".into(),
                    ..base.clone()
                },
            ),
            (
                "par-majeur",
                SaisieReglages {
                    majeur: "peut-etre".into(),
                    ..base.clone()
                },
            ),
        ] {
            assert_eq!(composer_reglages(&s).unwrap_err()[0].0, champ);
        }
    }

    #[test]
    fn chambres_par_zone() {
        let c = |code: &str, zone: Option<u128>, actif: bool| ChambreEtendueDto {
            id: Uuid::from_u128(1),
            batiment: "N".into(),
            etage: 1,
            code: code.into(),
            capacite: 2,
            public: Some("filles".into()),
            zone_id: zone.map(Uuid::from_u128),
            accessible_pmr: false,
            douche: false,
            lavabo: false,
            bureau: false,
            etat: "active".into(),
            ferme_du: None,
            ferme_au: None,
            notes_entretien: None,
            actif,
        };
        let l = vec![
            c("B", Some(1), true),
            c("A", Some(1), true),
            c("C", None, true),
            c("D", Some(1), false),
        ];
        assert_eq!(
            chambres_de(&l, Some(Uuid::from_u128(1)))
                .iter()
                .map(|c| c.code.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert_eq!(chambres_de(&l, None).len(), 1);
        assert_eq!(libelle_etat_chambre("fermee"), "Fermée");
    }
}
