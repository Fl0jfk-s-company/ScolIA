//! Socle 40 (restauration), lot R0 — règles pures des correctifs urgents.
//!
//! * R-RS4 : tout jour est un jour **Europe/Paris** (jamais UTC) ;
//! * R-RS8 : une famille ne pose ni n'annule de non-repas pour un jour passé, ni après
//!   l'heure limite du jour même ;
//! * R-RS9 : un passage a lieu **aujourd'hui** ; un oubli se saisit a posteriori, par le
//!   personnel, avec une cause codée et dans un délai court ;
//! * R-RS11 : corriger un passage est un fait motivé (cause codée), jamais une suppression ;
//! * RR-07 : le numéro de badge n'est jamais conservé ni diffusé, seulement son empreinte ;
//! * RR-09 : le motif d'une dispense est un **code** (jamais un texte libre, la santé peut s'y glisser).
//!
//! Aucune entrée-sortie : testé sans base.

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::horloge::{date_paris, decalage_paris_heures};
use crate::repas::DispenseSource;

/// Délai maximal (en jours) d'une saisie a posteriori d'un passage ou d'une dispense du personnel.
pub const DELAI_A_POSTERIORI_JOURS: i64 = 7;
/// Horizon maximal (en jours) d'une dispense posée à l'avance.
pub const HORIZON_DISPENSE_JOURS: i64 = 92;
/// Heure limite par défaut, le jour même (S-4003 : par défaut 9 h 30), heure de Paris.
pub const HEURE_LIMITE_DEFAUT: (u32, u32) = (9, 30);
/// Préfixe de version de l'empreinte de badge (permet de changer d'algorithme sans ambiguïté).
pub const PREFIXE_EMPREINTE_BADGE: &str = "h1:";

/// Instant exprimé en heure légale de Paris (sans fuseau).
pub fn heure_paris(t: DateTime<Utc>) -> NaiveDateTime {
    (t + Duration::hours(decalage_paris_heures(t))).naive_utc()
}

/// Heure limite par défaut du jour même.
pub fn heure_limite_defaut() -> NaiveTime {
    NaiveTime::from_hms_opt(HEURE_LIMITE_DEFAUT.0, HEURE_LIMITE_DEFAUT.1, 0).expect("heure valide")
}

/// Cause (codée) d'une dispense de repas. Jamais de texte libre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseDispense {
    AbsenceAnnoncee,
    SortieScolaire,
    Voyage,
    Stage,
    PanierFourni,
    RendezVous,
    Autre,
}

impl CauseDispense {
    pub const TOUTES: [CauseDispense; 7] = [
        Self::AbsenceAnnoncee,
        Self::SortieScolaire,
        Self::Voyage,
        Self::Stage,
        Self::PanierFourni,
        Self::RendezVous,
        Self::Autre,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AbsenceAnnoncee => "absence_annoncee",
            Self::SortieScolaire => "sortie_scolaire",
            Self::Voyage => "voyage",
            Self::Stage => "stage",
            Self::PanierFourni => "panier_fourni",
            Self::RendezVous => "rendez_vous",
            Self::Autre => "autre",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.as_str() == s.trim())
    }

    pub fn libelle(self) -> &'static str {
        match self {
            Self::AbsenceAnnoncee => "Absence annoncée",
            Self::SortieScolaire => "Sortie scolaire",
            Self::Voyage => "Voyage",
            Self::Stage => "Stage",
            Self::PanierFourni => "Repas fourni par la famille",
            Self::RendezVous => "Rendez-vous",
            Self::Autre => "Autre",
        }
    }
}

/// Cause (codée) d'une correction de passage ou d'une saisie a posteriori.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CausePassage {
    ErreurEleve,
    Doublon,
    OubliBadge,
    PanneLecteur,
    ErreurSaisie,
    Autre,
}

impl CausePassage {
    pub const TOUTES: [CausePassage; 6] = [
        Self::ErreurEleve,
        Self::Doublon,
        Self::OubliBadge,
        Self::PanneLecteur,
        Self::ErreurSaisie,
        Self::Autre,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ErreurEleve => "erreur_eleve",
            Self::Doublon => "doublon",
            Self::OubliBadge => "oubli_badge",
            Self::PanneLecteur => "panne_lecteur",
            Self::ErreurSaisie => "erreur_saisie",
            Self::Autre => "autre",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.as_str() == s.trim())
    }
}

/// Refus de règle du lot R0 : message affichable, nature (422 / 409 / 403) pour l'API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusRepas {
    DispenseJourPasse,
    DispenseHeureLimite,
    DispenseHorizon,
    AnnulationNonPermise,
    PassageJourFutur,
    PassageJourPasseSansCause,
    PassageDelaiDepasse,
    BadgeInconnu,
    BadgeConteste,
    EleveNonScolarise,
    PassageDejaAnnule,
    CauseInvalide,
}

/// Nature d'un refus, alignée sur `RefusMetier` de la couche base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatureRefus {
    Invalide,
    Conflit,
    Interdit,
}

impl RefusRepas {
    pub fn message(self) -> &'static str {
        match self {
            Self::DispenseJourPasse => "Un repas d'un jour passé ne peut plus être modifié.",
            Self::DispenseHeureLimite => "L'heure limite pour ce repas est dépassée.",
            Self::DispenseHorizon => "Ce jour est trop éloigné pour une dispense de repas.",
            Self::AnnulationNonPermise => {
                "Ce repas ne peut pas être annulé en ligne : adressez-vous à l'établissement."
            }
            Self::PassageJourFutur => {
                "Un passage ne peut pas être enregistré pour un jour à venir."
            }
            Self::PassageJourPasseSansCause => {
                "Un passage d'un jour passé se saisit a posteriori, avec une cause."
            }
            Self::PassageDelaiDepasse => "Le délai de saisie a posteriori est dépassé.",
            Self::BadgeInconnu => "Badge inconnu.",
            Self::BadgeConteste => "Badge contesté : le faire vérifier au secrétariat.",
            Self::EleveNonScolarise => "Cet élève n'est plus scolarisé dans l'établissement.",
            Self::PassageDejaAnnule => "Ce passage est déjà annulé.",
            Self::CauseInvalide => "Cause inconnue.",
        }
    }

    pub fn nature(self) -> NatureRefus {
        match self {
            Self::PassageDejaAnnule => NatureRefus::Conflit,
            Self::DispenseJourPasse
            | Self::DispenseHeureLimite
            | Self::AnnulationNonPermise
            | Self::PassageDelaiDepasse
            | Self::EleveNonScolarise
            | Self::BadgeConteste => NatureRefus::Interdit,
            _ => NatureRefus::Invalide,
        }
    }
}

/// R-RS8 : contrôle du jour d'une dispense (pose ou annulation).
///
/// * famille (`Parent`) : ni jour passé, ni jour même après `limite` ;
/// * personnel (`Staff`) : jusqu'à [`DELAI_A_POSTERIORI_JOURS`] jours en arrière ;
/// * dans tous les cas, au plus [`HORIZON_DISPENSE_JOURS`] jours en avant.
pub fn controle_jour_dispense(
    source: DispenseSource,
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
    limite: NaiveTime,
) -> Result<(), RefusRepas> {
    controle_jour_dispense_regle(source, jour, maintenant, limite, false)
}

/// Même contrôle avec la règle « la veille » de la formule du service.
pub fn controle_jour_dispense_regle(
    source: DispenseSource,
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
    limite: NaiveTime,
    veille: bool,
) -> Result<(), RefusRepas> {
    let aujourdhui = date_paris(maintenant);
    if jour > aujourdhui + Duration::days(HORIZON_DISPENSE_JOURS) {
        return Err(RefusRepas::DispenseHorizon);
    }
    match source {
        DispenseSource::Parent => {
            if jour < aujourdhui {
                return Err(RefusRepas::DispenseJourPasse);
            }
            // « La veille » : la limite tombe le jour précédant le repas.
            let dernier_jour = if veille {
                jour - Duration::days(1)
            } else {
                jour
            };
            if aujourdhui > dernier_jour
                || (aujourdhui == dernier_jour && heure_paris(maintenant).time() >= limite)
            {
                return Err(RefusRepas::DispenseHeureLimite);
            }
        }
        DispenseSource::Staff => {
            if jour < aujourdhui - Duration::days(DELAI_A_POSTERIORI_JOURS) {
                return Err(RefusRepas::DispenseJourPasse);
            }
        }
    }
    Ok(())
}

/// Saisie a posteriori d'un passage : cause codée et jour du passé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaisiePosteriori {
    pub cause: CausePassage,
}

/// R-RS9 : le jour d'un passage est aujourd'hui (Paris). Un jour passé exige une saisie
/// a posteriori (cause) dans le délai ; un jour à venir est toujours refusé.
pub fn controle_jour_passage(
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
    a_posteriori: Option<SaisiePosteriori>,
) -> Result<(), RefusRepas> {
    let aujourdhui = date_paris(maintenant);
    if jour > aujourdhui {
        return Err(RefusRepas::PassageJourFutur);
    }
    if jour == aujourdhui {
        return Ok(());
    }
    if a_posteriori.is_none() {
        return Err(RefusRepas::PassageJourPasseSansCause);
    }
    if jour < aujourdhui - Duration::days(DELAI_A_POSTERIORI_JOURS) {
        return Err(RefusRepas::PassageDelaiDepasse);
    }
    Ok(())
}

/// Empreinte d'un badge : SHA-256 de « établissement : badge en minuscules », préfixée.
/// Le numéro lui-même n'est jamais stocké ni journalisé (RR-07) ; l'empreinte est propre à
/// l'établissement (deux établissements ne partagent pas d'empreinte).
pub fn empreinte_badge(etablissement_id: Uuid, badge: &str) -> String {
    let mut h = Sha256::new();
    h.update(etablissement_id.to_string().as_bytes());
    h.update(b":");
    h.update(badge.trim().to_lowercase().as_bytes());
    let out = h.finalize();
    let mut s = String::with_capacity(PREFIXE_EMPREINTE_BADGE.len() + 64);
    s.push_str(PREFIXE_EMPREINTE_BADGE);
    for b in out {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s)
            .expect("rfc3339")
            .with_timezone(&Utc)
    }

    fn jour(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn famille_pas_de_jour_passe_ni_apres_heure_limite() {
        // Mercredi 2026-12-02, 10 h à Paris (9 h UTC) : après 9 h 30.
        let now = utc("2026-12-02T09:00:00Z");
        let l = heure_limite_defaut();
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2026, 12, 1), now, l),
            Err(RefusRepas::DispenseJourPasse)
        );
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2026, 12, 2), now, l),
            Err(RefusRepas::DispenseHeureLimite)
        );
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2026, 12, 3), now, l),
            Ok(())
        );
    }

    #[test]
    fn famille_avant_heure_limite_le_jour_meme() {
        // 9 h 00 à Paris (8 h UTC en hiver) : encore possible.
        let now = utc("2026-12-02T08:00:00Z");
        assert_eq!(
            controle_jour_dispense(
                DispenseSource::Parent,
                jour(2026, 12, 2),
                now,
                heure_limite_defaut()
            ),
            Ok(())
        );
        // 9 h 30 pile : refusé (la limite est exclusive).
        let now = utc("2026-12-02T08:30:00Z");
        assert_eq!(
            controle_jour_dispense(
                DispenseSource::Parent,
                jour(2026, 12, 2),
                now,
                heure_limite_defaut()
            ),
            Err(RefusRepas::DispenseHeureLimite)
        );
    }

    #[test]
    fn jour_metier_est_paris_pas_utc() {
        // 23 h 30 UTC le 1er = 0 h 30 le 2 à Paris : « hier » pour une famille est le 1er.
        let now = utc("2026-12-01T23:30:00Z");
        let l = heure_limite_defaut();
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2026, 12, 1), now, l),
            Err(RefusRepas::DispenseJourPasse)
        );
        assert_eq!(controle_jour_passage(jour(2026, 12, 2), now, None), Ok(()));
        assert_eq!(
            controle_jour_passage(jour(2026, 12, 1), now, None),
            Err(RefusRepas::PassageJourPasseSansCause)
        );
    }

    #[test]
    fn personnel_dispense_dans_le_delai_a_posteriori() {
        let now = utc("2026-12-10T10:00:00Z");
        let l = heure_limite_defaut();
        assert_eq!(
            controle_jour_dispense(DispenseSource::Staff, jour(2026, 12, 3), now, l),
            Ok(())
        );
        assert_eq!(
            controle_jour_dispense(DispenseSource::Staff, jour(2026, 12, 2), now, l),
            Err(RefusRepas::DispenseJourPasse)
        );
    }

    #[test]
    fn horizon_de_dispense() {
        let now = utc("2026-12-02T10:00:00Z");
        let l = heure_limite_defaut();
        assert_eq!(
            controle_jour_dispense(DispenseSource::Staff, jour(2027, 3, 4), now, l),
            Ok(())
        );
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2027, 3, 5), now, l),
            Err(RefusRepas::DispenseHorizon)
        );
    }

    #[test]
    fn passage_futur_refuse_passe_exige_cause_et_delai() {
        let now = utc("2026-12-10T10:00:00Z");
        let cause = Some(SaisiePosteriori {
            cause: CausePassage::OubliBadge,
        });
        assert_eq!(controle_jour_passage(jour(2026, 12, 10), now, None), Ok(()));
        assert_eq!(
            controle_jour_passage(jour(2026, 12, 11), now, cause),
            Err(RefusRepas::PassageJourFutur)
        );
        assert_eq!(
            controle_jour_passage(jour(2026, 12, 9), now, None),
            Err(RefusRepas::PassageJourPasseSansCause)
        );
        assert_eq!(controle_jour_passage(jour(2026, 12, 3), now, cause), Ok(()));
        assert_eq!(
            controle_jour_passage(jour(2026, 12, 2), now, cause),
            Err(RefusRepas::PassageDelaiDepasse)
        );
    }

    #[test]
    fn heure_d_ete_et_d_hiver() {
        // Été : 9 h 29 à Paris = 7 h 29 UTC ; 9 h 30 à Paris = 7 h 30 UTC.
        let l = heure_limite_defaut();
        let avant = Utc.with_ymd_and_hms(2026, 6, 10, 7, 29, 0).unwrap();
        let apres = Utc.with_ymd_and_hms(2026, 6, 10, 7, 30, 0).unwrap();
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2026, 6, 10), avant, l),
            Ok(())
        );
        assert_eq!(
            controle_jour_dispense(DispenseSource::Parent, jour(2026, 6, 10), apres, l),
            Err(RefusRepas::DispenseHeureLimite)
        );
    }

    #[test]
    fn empreinte_badge_stable_salee_et_sans_numero() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let e1 = empreinte_badge(a, "B-0042");
        assert_eq!(
            e1,
            empreinte_badge(a, "  b-0042 "),
            "casse et espaces ignorés"
        );
        assert_ne!(e1, empreinte_badge(b, "B-0042"), "propre à l'établissement");
        assert_ne!(e1, empreinte_badge(a, "B-0043"));
        assert!(e1.starts_with(PREFIXE_EMPREINTE_BADGE));
        assert_eq!(e1.len(), 3 + 64);
        assert!(!e1.to_lowercase().contains("0042"));
    }

    #[test]
    fn causes_codees_aller_retour() {
        for c in CauseDispense::TOUTES {
            assert_eq!(CauseDispense::parse(c.as_str()), Some(c));
        }
        for c in CausePassage::TOUTES {
            assert_eq!(CausePassage::parse(c.as_str()), Some(c));
        }
        assert_eq!(CauseDispense::parse("il a une allergie"), None);
        assert_eq!(CausePassage::parse(""), None);
    }

    #[test]
    fn refus_ont_un_message_et_une_nature() {
        assert_eq!(RefusRepas::PassageDejaAnnule.nature(), NatureRefus::Conflit);
        assert_eq!(
            RefusRepas::DispenseHeureLimite.nature(),
            NatureRefus::Interdit
        );
        assert_eq!(RefusRepas::CauseInvalide.nature(), NatureRefus::Invalide);
        assert!(!RefusRepas::BadgeConteste.message().is_empty());
    }

    #[test]
    fn annulation_la_veille() {
        let l = heure_limite_defaut();
        let j = |d| NaiveDate::from_ymd_opt(2026, 12, d).expect("date");
        let t = |s: &str| {
            DateTime::parse_from_rfc3339(s)
                .expect("instant")
                .with_timezone(&Utc)
        };
        let regle = |jour, instant: &str| {
            controle_jour_dispense_regle(DispenseSource::Parent, jour, t(instant), l, true)
        };
        // Le 2 à 8 h (Paris) : le repas du 3 s'annule encore, celui du 2 non.
        assert_eq!(regle(j(3), "2026-12-02T07:00:00Z"), Ok(()));
        assert_eq!(
            regle(j(2), "2026-12-02T07:00:00Z"),
            Err(RefusRepas::DispenseHeureLimite)
        );
        assert_eq!(
            regle(j(3), "2026-12-02T09:00:00Z"),
            Err(RefusRepas::DispenseHeureLimite)
        );
    }
}
