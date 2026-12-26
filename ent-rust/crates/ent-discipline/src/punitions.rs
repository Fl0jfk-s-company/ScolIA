//! Règles pures du lot D2 « punitions et retenues » (`13_DISCIPLINE.md` §8.3 à §8.5, §19.3, R-DS1, R-DS2, R-DS15,
//! R-DS19, RG-34) : catalogue sans interdit, cycle de vie d'une punition, effet de l'appel de retenue, préavis donné
//! aux familles, annulation par le donneur. Aucune base : testées sans PostgreSQL.

use crate::contenu::normaliser;
use crate::regles::{texte, Refus};
use crate::vocab::{EtatPunition, NaturePunition, PresenceRetenue};
use chrono::{DateTime, Duration, NaiveDate, Utc};

/// Bornes des textes et des saisies du lot, reprises à l'identique par les `CHECK` de la migration 2264.
pub mod bornes {
    pub const LIBELLE_TYPE: usize = 80;
    /// Motif rédigé pour la famille : l'information écrite due (RG-34).
    pub const MOTIF_FAMILLE: usize = 500;
    pub const MOTIF_INTERNE: usize = 1000;
    pub const TRAVAIL: usize = 1000;
    pub const MOTIF_ETAT: usize = 500;
    pub const RAPPORT_EXCLUSION: usize = 4000;
    pub const CONTESTATION: usize = 2000;
    pub const DESCRIPTION_OBJET: usize = 200;
    pub const LIEU_TEXTE: usize = 120;
    pub const MOTIF_SEANCE: usize = 300;
    /// Élèves au plus dans une saisie « même punition pour plusieurs » (une punition par élève, DIS-141).
    pub const ELEVES_PAR_SAISIE: usize = 40;
    pub const CAPACITE_MAX: i16 = 200;
    /// Durée d'une retenue (minutes).
    pub const DUREE_MIN: i16 = 15;
    pub const DUREE_MAX: i16 = 480;
    /// Une séance de retenue se crée au plus tant de jours à l'avance.
    pub const HORIZON_SEANCE_JOURS: i64 = 200;
}

/// Préavis minimal d'une retenue aux familles, en jours ouvrés (S-1305, défaut 2 [H]).
pub const PREAVIS_JOURS_OUVRES: u32 = 2;
/// Le donneur annule sa propre punition pendant 24 h (DIS-147) ; ensuite, la vie scolaire.
pub const ANNULATION_DONNEUR_HEURES: i64 = 24;
/// Délai de réponse motivée de la direction à une contestation (DIS-292), en jours calendaires [H].
pub const REPONSE_CONTESTATION_JOURS: i64 = 15;
/// Une contestation est recevable pendant ce nombre de jours après la punition [H].
pub const CONTESTATION_RECEVABLE_JOURS: i64 = 30;

/// Mots interdits dans le libellé d'un type de punition (R-DS2, circulaire 2014-059 [V-ext]) : le « zéro »
/// disciplinaire, les lignes, la punition collective, toute pénalité financière. Comparaison sans accents ni casse.
const INTERDITS: [&str; 6] = ["zero", "ligne", "collecti", "amende", "penalite", "payer"];

/// Libellé d'un type du catalogue : borné et sans interdit (R-DS2). Le même contrôle est en base (2264).
pub fn libelle_type(libelle: &str) -> Result<String, Refus> {
    let l = texte(libelle, bornes::LIBELLE_TYPE)?;
    let n = normaliser(&l);
    if INTERDITS.iter().any(|i| n.contains(i)) {
        return Err(Refus::PunitionInterdite);
    }
    Ok(l)
}

/// Durée d'une retenue, en minutes : seulement pour la nature `retenue` (DV-19).
pub fn duree(nature: NaturePunition, minutes: Option<i16>) -> Result<Option<i16>, Refus> {
    match minutes {
        None => Ok(None),
        Some(_) if nature != NaturePunition::Retenue => Err(Refus::DureeHorsBornes),
        Some(m) if !(bornes::DUREE_MIN..=bornes::DUREE_MAX).contains(&m) => {
            Err(Refus::DureeHorsBornes)
        }
        Some(m) => Ok(Some(m)),
    }
}

/// Saisie d'une punition (DIS-140) : la nature `exclusion_cours` ne se donne que depuis l'appel (DIS-148) ; « autre »
/// exige la description du travail demandé ; une exclusion de cours exige un travail (RG-34 : « avec un travail
/// demandé »).
pub fn saisie(
    nature: NaturePunition,
    depuis_appel: bool,
    travail: Option<&str>,
) -> Result<(), Refus> {
    if !nature.se_donne_hors_appel() && !depuis_appel {
        return Err(Refus::ExclusionHorsAppel);
    }
    // Le travail à faire est la punition elle-même pour un devoir ou un travail d'intérêt scolaire ; il est exigé
    // pendant une exclusion de cours (RG-34) et pour une punition « autre » (dire ce qui est demandé).
    if matches!(
        nature,
        NaturePunition::Autre
            | NaturePunition::ExclusionCours
            | NaturePunition::DevoirSupplementaire
            | NaturePunition::TravailReparation
    ) && travail.is_none_or(|t| t.trim().is_empty())
    {
        return Err(Refus::TravailObligatoire);
    }
    Ok(())
}

/// Geste qui fait changer une punition d'état.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestePunition {
    /// Affectée à une séance de retenue.
    Planifier,
    /// Séance annulée, élève excusé : la retenue redevient à planifier.
    Deplanifier,
    /// Faite (devoir rendu, excuse présentée, retenue effectuée).
    Effectuer,
    /// Non faite (retenue manquée) : la suite est **proposée** à la vie scolaire, jamais automatique (R-DS15).
    Manquer,
    Annuler,
    Lever,
}

/// Cycle de vie d'une punition (§25). Effectuée, annulée et levée sont terminales ; une punition non faite peut être
/// replanifiée, faite plus tard, levée ou annulée.
pub fn transition(etat: EtatPunition, geste: GestePunition) -> Result<EtatPunition, Refus> {
    use EtatPunition as E;
    use GestePunition as G;
    let apres = match (etat, geste) {
        (e, _) if e.terminal() => return Err(Refus::PunitionTerminee),
        (E::Donnee | E::NonEffectuee, G::Planifier) => E::Planifiee,
        (E::Planifiee, G::Deplanifier) => E::Donnee,
        (E::Donnee | E::Planifiee | E::NonEffectuee, G::Effectuer) => E::Effectuee,
        (E::Donnee | E::Planifiee, G::Manquer) => E::NonEffectuee,
        (_, G::Annuler) => E::Annulee,
        (_, G::Lever) => E::Levee,
        _ => return Err(Refus::TransitionInterdite),
    };
    Ok(apres)
}

/// Effet de l'appel de retenue sur la punition (DIS-144) : présent ou en retard, faite ; absent, non faite (suite
/// proposée) ; excusé, à replanifier.
pub fn effet_presence(p: PresenceRetenue) -> GestePunition {
    match p {
        PresenceRetenue::Present | PresenceRetenue::Retard => GestePunition::Effectuer,
        PresenceRetenue::Absent => GestePunition::Manquer,
        PresenceRetenue::Excuse => GestePunition::Deplanifier,
    }
}

/// Nombre de jours ouvrés de `apres` (exclu) à `jusqua` (inclus), selon le calendrier `ouvre` de l'établissement.
pub fn jours_ouvres_entre(
    apres: NaiveDate,
    jusqua: NaiveDate,
    ouvre: impl Fn(NaiveDate) -> bool,
) -> u32 {
    let mut n = 0;
    let mut d = apres;
    while d < jusqua {
        d += Duration::days(1);
        if ouvre(d) {
            n += 1;
        }
    }
    n
}

/// Préavis donné à la famille (S-1305) : au moins [`PREAVIS_JOURS_OUVRES`] jours ouvrés entre aujourd'hui (exclu)
/// et le jour de la retenue (inclus). Lecture retenue : une retenue du mercredi affectée le lundi laisse mardi et
/// mercredi à la famille.
pub fn preavis_suffisant(
    aujourdhui: NaiveDate,
    jour_retenue: NaiveDate,
    ouvre: impl Fn(NaiveDate) -> bool,
) -> bool {
    preavis_suffisant_de(PREAVIS_JOURS_OUVRES, aujourdhui, jour_retenue, ouvre)
}

/// Même règle avec le préavis réglé par l'établissement.
pub fn preavis_suffisant_de(
    jours: u32,
    aujourdhui: NaiveDate,
    jour_retenue: NaiveDate,
    ouvre: impl Fn(NaiveDate) -> bool,
) -> bool {
    jour_retenue > aujourdhui
        && jours_ouvres_entre(aujourdhui, jour_retenue, ouvre) >= jours
}

/// Le donneur annule seul sa punition dans les 24 h (DIS-147) ; au-delà, la vie scolaire.
pub fn annulation_par_donneur_possible(
    donnee_le: DateTime<Utc>,
    maintenant: DateTime<Utc>,
) -> bool {
    maintenant - donnee_le <= Duration::hours(ANNULATION_DONNEUR_HEURES)
}

/// Capacité d'une séance : affecter un élève de plus reste dans la capacité.
pub fn place_disponible(capacite: i16, affectes: i64) -> Result<(), Refus> {
    if affectes >= i64::from(capacite) {
        return Err(Refus::SeanceComplete);
    }
    Ok(())
}

/// Ce que lit la famille d'une punition (§15) : le libellé du type, le motif rédigé pour elle, l'état en mots simples ;
/// jamais le motif interne, jamais le donneur (R-DS5).
pub fn etat_pour_famille(etat: EtatPunition) -> &'static str {
    etat.mot_famille()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, Weekday};

    fn semaine(d: NaiveDate) -> bool {
        !matches!(d.weekday(), Weekday::Sat | Weekday::Sun)
    }

    #[test]
    fn catalogue_sans_interdit() {
        for l in [
            "Zéro de conduite",
            "100 lignes",
            "Copier des lignes",
            "Punition collective",
            "Amende",
            "Pénalité",
        ] {
            assert_eq!(libelle_type(l), Err(Refus::PunitionInterdite), "{l}");
        }
        assert_eq!(
            libelle_type("  Retenue du mercredi  ").unwrap(),
            "Retenue du mercredi"
        );
        assert!(libelle_type("Mot dans le carnet de liaison").is_ok());
        for (_, l, _) in NaturePunition::PREREGLAGE {
            assert!(libelle_type(l).is_ok(), "{l}");
        }
    }

    #[test]
    fn exclusion_de_cours_seulement_depuis_l_appel_et_avec_un_travail() {
        assert_eq!(
            saisie(
                NaturePunition::ExclusionCours,
                false,
                Some("exercices p. 12")
            ),
            Err(Refus::ExclusionHorsAppel)
        );
        assert_eq!(
            saisie(NaturePunition::ExclusionCours, true, None),
            Err(Refus::TravailObligatoire)
        );
        assert!(saisie(
            NaturePunition::ExclusionCours,
            true,
            Some("exercices p. 12")
        )
        .is_ok());
        assert_eq!(
            saisie(NaturePunition::Autre, false, Some("  ")),
            Err(Refus::TravailObligatoire)
        );
        assert!(saisie(NaturePunition::Retenue, false, None).is_ok());
        assert_eq!(
            saisie(NaturePunition::DevoirSupplementaire, false, None),
            Err(Refus::TravailObligatoire)
        );
    }

    #[test]
    fn duree_reservee_a_la_retenue() {
        assert_eq!(duree(NaturePunition::Retenue, Some(60)), Ok(Some(60)));
        assert_eq!(
            duree(NaturePunition::Retenue, Some(5)),
            Err(Refus::DureeHorsBornes)
        );
        assert_eq!(
            duree(NaturePunition::DevoirSupplementaire, Some(60)),
            Err(Refus::DureeHorsBornes)
        );
        assert_eq!(duree(NaturePunition::Excuse, None), Ok(None));
    }

    #[test]
    fn cycle_de_vie() {
        use EtatPunition as E;
        use GestePunition as G;
        assert_eq!(transition(E::Donnee, G::Planifier), Ok(E::Planifiee));
        assert_eq!(transition(E::Planifiee, G::Deplanifier), Ok(E::Donnee));
        assert_eq!(transition(E::Planifiee, G::Manquer), Ok(E::NonEffectuee));
        // Une retenue manquée se replanifie (proposition de la vie scolaire), ne devient jamais une autre punition seule.
        assert_eq!(transition(E::NonEffectuee, G::Planifier), Ok(E::Planifiee));
        assert_eq!(
            transition(E::NonEffectuee, G::Manquer),
            Err(Refus::TransitionInterdite)
        );
        for t in [E::Effectuee, E::Annulee, E::Levee] {
            for g in [G::Planifier, G::Effectuer, G::Annuler, G::Lever] {
                assert_eq!(transition(t, g), Err(Refus::PunitionTerminee));
            }
        }
        assert_eq!(
            transition(E::Donnee, G::Deplanifier),
            Err(Refus::TransitionInterdite)
        );
    }

    #[test]
    fn appel_de_retenue() {
        assert_eq!(
            effet_presence(PresenceRetenue::Present),
            GestePunition::Effectuer
        );
        assert_eq!(
            effet_presence(PresenceRetenue::Retard),
            GestePunition::Effectuer
        );
        assert_eq!(
            effet_presence(PresenceRetenue::Absent),
            GestePunition::Manquer
        );
        assert_eq!(
            effet_presence(PresenceRetenue::Excuse),
            GestePunition::Deplanifier
        );
    }

    #[test]
    fn preavis_en_jours_ouvres() {
        let lundi = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mercredi = lundi + Duration::days(2);
        let mardi = lundi + Duration::days(1);
        assert!(preavis_suffisant(lundi, mercredi, semaine));
        assert!(!preavis_suffisant(lundi, mardi, semaine));
        assert!(!preavis_suffisant(lundi, lundi, semaine));
        // Vendredi pour lundi : seul le lundi est ouvré.
        let vendredi = lundi + Duration::days(4);
        assert!(!preavis_suffisant(
            vendredi,
            vendredi + Duration::days(3),
            semaine
        ));
        assert!(preavis_suffisant(
            vendredi,
            vendredi + Duration::days(4),
            semaine
        ));
        assert_eq!(
            jours_ouvres_entre(lundi, lundi + Duration::days(7), semaine),
            5
        );
    }

    #[test]
    fn annulation_et_capacite() {
        let t0 = Utc::now();
        assert!(annulation_par_donneur_possible(
            t0,
            t0 + Duration::hours(23)
        ));
        assert!(!annulation_par_donneur_possible(
            t0,
            t0 + Duration::hours(25)
        ));
        assert!(place_disponible(2, 1).is_ok());
        assert_eq!(place_disponible(2, 2), Err(Refus::SeanceComplete));
    }

    #[test]
    fn la_famille_lit_des_mots_simples() {
        for e in EtatPunition::TOUS {
            let m = etat_pour_famille(*e);
            assert!(!m.contains("motif") && !m.is_empty(), "{m}");
        }
    }
}
