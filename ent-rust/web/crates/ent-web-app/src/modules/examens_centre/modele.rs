//! Logique pure des écrans « centre d'examen » et « tableau de bord des examens » (socle 38, EX16) : libellés, contrôles de
//! saisie avant envoi. Sans Leptos ni réseau ; le serveur reste l'autorité (droits, ordre des étapes, purge après la session).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use ent_web_api::{
    ChaineEpreuveDto, LigneTableauBordDto, OuvertureEnveloppesDto, ReceptionSujetsDto,
    RemiseCopiesDto, ReussiteExamenDto, SessionExamenDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

/// Étape de la chaîne des sujets nationaux, telle que le serveur la calcule.
pub fn libelle_etape(etape: &str) -> &'static str {
    match etape {
        "a_recevoir" => "Sujets à réceptionner",
        "a_ouvrir" => "Enveloppes à ouvrir",
        "a_remettre" => "Copies à remettre",
        "terminee" => "Terminée",
        _ => "Inconnue",
    }
}

pub fn ton_etape(etape: &str) -> TonEtat {
    match etape {
        "terminee" => TonEtat::Ok,
        "a_recevoir" => TonEtat::Neutre,
        _ => TonEtat::Avertissement,
    }
}

/// Un problème du tableau de bord, en clair.
pub fn libelle_probleme(code: &str) -> &'static str {
    match code {
        "sans_epreuve" => "Aucune épreuve prévue",
        "epreuve_sans_salle" => "Une épreuve n'a pas de salle",
        "salle_sans_responsable" => "Une salle n'a pas de responsable",
        "incident_ouvert" => "Un incident est encore ouvert",
        _ => "Problème inconnu",
    }
}

/// Seules les sessions de centre se suivent ici ; les plus récentes d'abord.
pub fn sessions_centre(l: &[SessionExamenDto]) -> Vec<SessionExamenDto> {
    let mut v: Vec<SessionExamenDto> = l
        .iter()
        .filter(|s| s.nature == "centre_national" && s.etat != "annulee")
        .cloned()
        .collect();
    v.sort_by(|a, b| b.du.cmp(&a.du).then(a.titre.cmp(&b.titre)));
    v
}

/// Les sessions à problème d'abord, puis les prêtes.
pub fn ligne_reussite(r: &ReussiteExamenDto) -> String {
    let titre = format!("{} {}", libelle_examen(&r.examen_code), r.session_libelle);
    match (r.presents, r.admis, r.taux_pct) {
        (Some(p), Some(a), Some(t)) => {
            format!("{titre} : {t} % de réussite ({a} admis sur {p} présents)")
        }
        _ => format!("{titre} : moins de 5 présents, taux non montré"),
    }
}

fn libelle_examen(code: &str) -> &str {
    match code {
        "brevet" | "dnb" => "Brevet",
        "bac" => "Baccalauréat",
        "bac_general" => "Baccalauréat général",
        "bac_technologique" => "Baccalauréat technologique",
        "bac_professionnel" => "Baccalauréat professionnel",
        autre => autre,
    }
}

pub fn trier_tableau(l: &[LigneTableauBordDto]) -> Vec<LigneTableauBordDto> {
    let mut v = l.to_vec();
    v.sort_by(|a, b| {
        a.prete
            .cmp(&b.prete)
            .then(a.du.cmp(&b.du))
            .then(a.titre.cmp(&b.titre))
    });
    v
}

/// Étape suivante d'une épreuve : `None` quand la chaîne est finie.
pub fn prochaine_action(e: &ChaineEpreuveDto) -> Option<&'static str> {
    match e.etape.as_str() {
        "a_recevoir" => Some("reception"),
        "a_ouvrir" => Some("ouverture"),
        "a_remettre" => Some("bordereau"),
        _ => None,
    }
}

fn instant(jour: &str, heure: &str) -> Result<chrono::DateTime<chrono::Utc>, String> {
    let j = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Saisissez le jour.".to_string())?;
    let h = NaiveTime::parse_from_str(heure.trim(), "%H:%M")
        .map_err(|_| "Saisissez l'heure.".to_string())?;
    Ok(paris_vers_utc(NaiveDateTime::new(j, h)))
}

fn temoins(a: Option<Uuid>, b: Option<Uuid>) -> Result<(Uuid, Uuid), String> {
    match (a, b) {
        (Some(x), Some(y)) if x == y => Err("Deux témoins distincts sont exigés.".into()),
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err("Choisissez deux témoins.".into()),
    }
}

pub fn valider_reception(
    jour: &str,
    heure: &str,
    coffre: &str,
    t1: Option<Uuid>,
    t2: Option<Uuid>,
) -> Result<ReceptionSujetsDto, String> {
    let coffre = coffre.trim();
    if coffre.is_empty() || coffre.chars().count() > 80 {
        return Err("Indiquez le coffre (80 caractères au plus).".into());
    }
    let (temoin_1, temoin_2) = temoins(t1, t2)?;
    Ok(ReceptionSujetsDto {
        recu_le: instant(jour, heure)?,
        coffre: coffre.to_string(),
        temoin_1,
        temoin_2,
    })
}

pub fn valider_ouverture(
    jour: &str,
    heure: &str,
    scelles_intacts: bool,
    observation: &str,
    t1: Option<Uuid>,
    t2: Option<Uuid>,
) -> Result<OuvertureEnveloppesDto, String> {
    let obs = observation.trim();
    if obs.chars().count() > 300 {
        return Err("L'observation est trop longue (300 caractères au plus).".into());
    }
    if !scelles_intacts && obs.is_empty() {
        return Err("Expliquez l'état des scellés.".into());
    }
    let (temoin_1, temoin_2) = temoins(t1, t2)?;
    Ok(OuvertureEnveloppesDto {
        ouverte_le: instant(jour, heure)?,
        temoin_1,
        temoin_2,
        scelles_intacts,
        observation: if obs.is_empty() {
            None
        } else {
            Some(obs.to_string())
        },
    })
}

pub fn valider_bordereau(
    jour: &str,
    heure: &str,
    nombre: &str,
    remis_a: &str,
) -> Result<RemiseCopiesDto, String> {
    let n: i32 = nombre
        .trim()
        .parse()
        .map_err(|_| "Saisissez le nombre de copies.".to_string())?;
    if !(0..=5000).contains(&n) {
        return Err("Le nombre de copies doit être compris entre 0 et 5 000.".into());
    }
    let r = remis_a.trim();
    if r.is_empty() || r.chars().count() > 120 {
        return Err("Indiquez à qui les copies sont remises.".into());
    }
    Ok(RemiseCopiesDto {
        remis_le: instant(jour, heure)?,
        nombre_copies: n,
        remis_a: r.to_string(),
    })
}

/// Une personne par ligne, champs séparés par un point-virgule (copie d'un tableur). Les lignes vides sont ignorées.
/// Rend les `champs` colonnes de chaque ligne, ou le numéro de la première ligne fausse.
pub fn lire_liste(texte: &str, champs: usize) -> Result<Vec<Vec<String>>, String> {
    let mut v = Vec::new();
    for (n, ligne) in texte.lines().enumerate() {
        if ligne.trim().is_empty() {
            continue;
        }
        let c: Vec<String> = ligne
            .split([';', '\t'])
            .map(|x| x.trim().to_string())
            .collect();
        if c.len() != champs || c.iter().any(String::is_empty) {
            return Err(format!(
                "Ligne {} : {champs} colonnes attendues, séparées par un point-virgule.",
                n + 1
            ));
        }
        v.push(c);
    }
    if v.is_empty() || v.len() > 500 {
        return Err("Collez entre 1 et 500 lignes.".to_string());
    }
    Ok(v)
}

#[cfg(test)]
mod tests_liste {
    use super::*;

    #[test]
    fn une_ligne_incomplete_est_nommee() {
        assert_eq!(
            lire_liste("1;Weasley;Ron\n\n2\tPotter\tHarry", 3)
                .unwrap()
                .len(),
            2
        );
        assert!(lire_liste("1;Weasley;Ron\n2;Potter", 3)
            .unwrap_err()
            .starts_with("Ligne 2"));
        assert!(lire_liste("", 2).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(nature: &str, etat: &str, titre: &str, jour: u32) -> SessionExamenDto {
        SessionExamenDto {
            id: Uuid::from_u128(1),
            nature: nature.into(),
            titre: titre.into(),
            du: NaiveDate::from_ymd_opt(2027, 6, jour).unwrap(),
            au: NaiveDate::from_ymd_opt(2027, 6, jour).unwrap(),
            etat: etat.into(),
        }
    }

    #[test]
    fn seules_les_sessions_de_centre_non_annulees_se_suivent() {
        let l = vec![
            session("interne", "planifiee", "Blanc", 1),
            session("centre_national", "annulee", "Annulé", 2),
            session("centre_national", "planifiee", "DNB", 3),
            session("centre_national", "planifiee", "Bac", 10),
        ];
        let v = sessions_centre(&l);
        assert_eq!(
            v.iter().map(|s| s.titre.as_str()).collect::<Vec<_>>(),
            ["Bac", "DNB"]
        );
    }

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_etape("a_ouvrir"), "Enveloppes à ouvrir");
        assert_eq!(
            libelle_probleme("epreuve_sans_salle"),
            "Une épreuve n'a pas de salle"
        );
        assert_eq!(libelle_probleme("x"), "Problème inconnu");
        assert_eq!(ton_etape("terminee"), TonEtat::Ok);
    }

    #[test]
    fn reception_exige_coffre_et_deux_temoins_distincts() {
        let (a, b) = (Uuid::from_u128(2), Uuid::from_u128(3));
        assert!(valider_reception("2027-06-01", "07:30", "Coffre 2", Some(a), Some(b)).is_ok());
        assert_eq!(
            valider_reception("2027-06-01", "07:30", " ", Some(a), Some(b)).unwrap_err(),
            "Indiquez le coffre (80 caractères au plus)."
        );
        assert_eq!(
            valider_reception("2027-06-01", "07:30", "C", Some(a), Some(a)).unwrap_err(),
            "Deux témoins distincts sont exigés."
        );
        assert_eq!(
            valider_reception("2027-06-01", "07:30", "C", Some(a), None).unwrap_err(),
            "Choisissez deux témoins."
        );
        assert_eq!(
            valider_reception("", "07:30", "C", Some(a), Some(b)).unwrap_err(),
            "Saisissez le jour."
        );
    }

    #[test]
    fn scelles_abimes_exigent_une_observation() {
        let (a, b) = (Uuid::from_u128(4), Uuid::from_u128(5));
        assert_eq!(
            valider_ouverture("2027-06-01", "08:00", false, " ", Some(a), Some(b)).unwrap_err(),
            "Expliquez l'état des scellés."
        );
        let o = valider_ouverture(
            "2027-06-01",
            "08:00",
            false,
            "Un scellé déchiré",
            Some(a),
            Some(b),
        )
        .unwrap();
        assert_eq!(o.observation.as_deref(), Some("Un scellé déchiré"));
        let ok = valider_ouverture("2027-06-01", "08:00", true, "", Some(a), Some(b)).unwrap();
        assert!(ok.observation.is_none());
    }

    #[test]
    fn bordereau_controle_le_nombre_et_le_destinataire() {
        assert!(valider_bordereau("2027-06-01", "12:00", "24", "Centre de correction").is_ok());
        assert!(valider_bordereau("2027-06-01", "12:00", "5001", "X").is_err());
        assert!(valider_bordereau("2027-06-01", "12:00", "abc", "X").is_err());
        assert!(valider_bordereau("2027-06-01", "12:00", "3", " ").is_err());
    }

    #[test]
    fn tableau_met_les_sessions_a_probleme_devant() {
        let ligne = |prete: bool, titre: &str| LigneTableauBordDto {
            session_id: Uuid::from_u128(6),
            titre: titre.into(),
            nature: "interne".into(),
            etat: "planifiee".into(),
            du: NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            au: NaiveDate::from_ymd_opt(2027, 6, 2).unwrap(),
            epreuves: 1,
            epreuves_sans_salle: 0,
            salles_sans_responsable: 0,
            incidents_ouverts: 0,
            candidats: 10,
            candidats_avec_mesure: 1,
            prete,
            problemes: vec![],
        };
        let v = trier_tableau(&[ligne(true, "A"), ligne(false, "B")]);
        assert_eq!(v[0].titre, "B");
    }

    #[test]
    fn prochaine_action_suit_l_etape() {
        let e = |etape: &str| ChaineEpreuveDto {
            epreuve_id: Uuid::from_u128(7),
            libelle: "F".into(),
            debut: chrono::Utc::now(),
            recu_le: None,
            coffre: None,
            ouverte_le: None,
            scelles_intacts: None,
            observation: None,
            remis_le: None,
            nombre_copies: None,
            etape: etape.into(),
        };
        assert_eq!(prochaine_action(&e("a_recevoir")), Some("reception"));
        assert_eq!(prochaine_action(&e("a_ouvrir")), Some("ouverture"));
        assert_eq!(prochaine_action(&e("a_remettre")), Some("bordereau"));
        assert_eq!(prochaine_action(&e("terminee")), None);
    }
}
