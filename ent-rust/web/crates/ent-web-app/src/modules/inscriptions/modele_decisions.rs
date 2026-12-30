//! Logique pure des décisions d'admission (socle 3, lot I5) : libellés, tons, contrôles de confort de la saisie et
//! construction du corps. Le serveur reste l'autorité (droits, capacité, déport, plage calme, passer devant) ;
//! ici on évite seulement l'aller-retour pour une saisie manifestement incomplète. Aucun réseau, aucun Leptos.

use chrono::{DateTime, Datelike, NaiveDateTime, Timelike, Utc, Weekday};
use ent_web_api::types_inscriptions_decisions::{
    DecisionCompleteBody, DecisionDto, PropositionDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Sens d'une décision, dans l'ordre d'affichage.
pub const SENS: [(&str, &str); 5] = [
    ("admis", "Admis"),
    ("admis_sous_reserve", "Admis sous réserve"),
    ("liste_attente", "Liste d'attente"),
    ("ajourne", "Ajourné"),
    ("refuse", "Refusé"),
];

pub const MOTIF_INTERNE_MIN: usize = 3;
pub const MOTIF_INTERNE_MAX: usize = 1000;

pub fn libelle_sens(sens: &str) -> &'static str {
    SENS.iter()
        .find(|(c, _)| *c == sens)
        .map_or("Décision inconnue", |(_, l)| l)
}

pub fn ton_sens(sens: &str) -> TonEtat {
    match sens {
        "admis" => TonEtat::Ok,
        "admis_sous_reserve" | "liste_attente" | "ajourne" => TonEtat::Avertissement,
        "refuse" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_origine(origine: &str) -> &'static str {
    match origine {
        "directe" => "Décision directe",
        "commission" => "Commission",
        "liste_attente" => "Liste d'attente",
        "guichet" => "Guichet",
        _ => "Autre origine",
    }
}

pub fn libelle_statut_proposition(statut: &str) -> &'static str {
    match statut {
        "designee" => "Désignée, à envoyer",
        "envoyee" => "Envoyée à la famille",
        "acceptee" => "Acceptée",
        "declinee" => "Déclinée",
        "expiree" => "Expirée",
        "ecartee" => "Écartée",
        _ => "État inconnu",
    }
}

pub fn ton_proposition(statut: &str) -> TonEtat {
    match statut {
        "acceptee" => TonEtat::Ok,
        "designee" | "envoyee" => TonEtat::Info,
        "declinee" | "expiree" | "ecartee" => TonEtat::Neutre,
        _ => TonEtat::Neutre,
    }
}

/// Une proposition envoyée dont la date limite est passée : le personnel doit constater l'expiration.
pub fn expiration_a_constater(p: &PropositionDto) -> bool {
    p.expiree_a_constater && p.statut == "envoyee"
}

/// Une décision est en attente de publication quand elle est prise mais pas encore visible de la famille.
pub fn en_attente_de_publication(d: &DecisionDto) -> bool {
    d.publiee_le.is_none()
}

/// Phrase d'état de publication d'une décision.
pub fn phrase_publication(d: &DecisionDto) -> String {
    match (d.publiee_le, d.publication_prevue_le) {
        (Some(_), _) => "Publiée à la famille.".to_string(),
        (None, Some(_)) => "Publication programmée.".to_string(),
        (None, None) => "Pas encore publiée à la famille.".to_string(),
    }
}

/// La saisie d'une décision est-elle possible dans cet état du dossier ? (`decider_tx` : états initiaux, ou
/// révision d'une décision prise sur un dossier admis, confirmé ou refusé.)
pub fn saisie_possible(etat: &str, deja_decide: bool) -> bool {
    matches!(
        etat,
        "deposee" | "en_instruction" | "attente_famille" | "liste_attente"
    ) || (deja_decide && matches!(etat, "admis" | "confirme" | "refuse"))
}

/// Saisie brute de la décision.
#[derive(Clone, Debug, Default)]
pub struct SaisieDecision {
    pub sens: String,
    pub reserve: String,
    pub motif_interne: String,
    pub motif_communique: String,
    pub confirmer_depassement: bool,
    pub confirmer_ecart_fratrie: bool,
    pub alternative: bool,
    pub offre_id: Option<Uuid>,
    /// Date et heure locales (Paris) de publication, `AAAA-MM-JJTHH:MM` ; vide = publication immédiate.
    pub publier_le: String,
    pub confirmer_plage_calme: bool,
    pub confirmer_passer_devant: bool,
    pub motif_passer_devant: String,
}

fn non_vide(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Lit un `datetime-local` (`2026-12-10T08:30`) en heure de Paris ; `None` si vide ou illisible.
pub fn lire_publication(saisie: &str) -> Option<NaiveDateTime> {
    let s = saisie.trim();
    if s.is_empty() {
        return None;
    }
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .ok()
}

/// Publication programmée entre 20 h et 8 h, ou un dimanche : le serveur exige une confirmation (INS-62).
pub fn plage_calme(local: NaiveDateTime) -> bool {
    local.hour() >= 20 || local.hour() < 8 || local.weekday() == Weekday::Sun
}

/// Construit le corps d'une décision, ou le message à montrer à la personne. `paris_vers_utc` convertit l'heure
/// locale saisie (injecté pour garder ce module pur et testable).
pub fn corps_decision(
    s: &SaisieDecision,
    paris_vers_utc: impl Fn(NaiveDateTime) -> DateTime<Utc>,
) -> Result<DecisionCompleteBody, String> {
    if !SENS.iter().any(|(c, _)| *c == s.sens) {
        return Err("Choisissez le sens de la décision.".into());
    }
    let motif = s.motif_interne.trim();
    let n = motif.chars().count();
    if n < MOTIF_INTERNE_MIN {
        return Err(format!(
            "Le motif interne est obligatoire ({MOTIF_INTERNE_MIN} caractères au moins). Il ne quitte jamais le personnel."
        ));
    }
    if n > MOTIF_INTERNE_MAX {
        return Err(format!(
            "Le motif interne est trop long ({n} caractères, {MOTIF_INTERNE_MAX} au plus)."
        ));
    }
    // Sans offre désignée, le serveur garderait le premier vœu et tracerait une fausse alternative.
    if s.alternative && s.offre_id.is_none() {
        return Err("Une offre alternative doit désigner l'offre proposée.".into());
    }
    let reserve = non_vide(&s.reserve);
    if s.sens == "admis_sous_reserve" && reserve.is_none() {
        return Err("Indiquez la condition de la réserve.".into());
    }
    if s.confirmer_passer_devant && non_vide(&s.motif_passer_devant).is_none() {
        return Err(
            "Pour admettre avant le premier de la liste d'attente, indiquez pourquoi.".into(),
        );
    }
    let publier_le = if s.publier_le.trim().is_empty() {
        None
    } else {
        let local = lire_publication(&s.publier_le)
            .ok_or_else(|| "La date de publication n'est pas lisible.".to_string())?;
        if plage_calme(local) && !s.confirmer_plage_calme {
            return Err(
                "Cette publication tombe entre 20 h et 8 h ou un dimanche : confirmez-la, ou choisissez un autre moment."
                    .into(),
            );
        }
        Some(paris_vers_utc(local))
    };
    Ok(DecisionCompleteBody {
        sens: s.sens.clone(),
        offre_id: s.offre_id,
        reserve: if s.sens == "admis_sous_reserve" {
            reserve
        } else {
            None
        },
        motif_interne: motif.to_string(),
        motif_communique: non_vide(&s.motif_communique),
        confirmer_depassement: s.confirmer_depassement,
        confirmer_ecart_fratrie: s.confirmer_ecart_fratrie,
        alternative: s.alternative,
        publier_le,
        confirmer_plage_calme: s.confirmer_plage_calme,
        confirmer_passer_devant: s.confirmer_passer_devant,
        motif_passer_devant: if s.confirmer_passer_devant {
            non_vide(&s.motif_passer_devant)
        } else {
            None
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    fn utc(l: NaiveDateTime) -> DateTime<Utc> {
        Utc.from_utc_datetime(&l)
    }

    fn saisie(sens: &str) -> SaisieDecision {
        SaisieDecision {
            sens: sens.into(),
            motif_interne: "Dossier complet, place disponible.".into(),
            ..Default::default()
        }
    }

    #[test]
    fn une_alternative_sans_offre_ne_part_pas() {
        let mut s = saisie("admis");
        s.alternative = true;
        assert!(corps_decision(&s, utc).is_err());
        s.offre_id = Some(Uuid::nil());
        assert!(corps_decision(&s, utc).unwrap().alternative);
    }

    #[test]
    fn une_decision_prise_reste_revisable() {
        assert!(saisie_possible("en_instruction", false));
        assert!(saisie_possible("admis", true));
        assert!(saisie_possible("refuse", true));
        assert!(!saisie_possible("admis", false));
        assert!(!saisie_possible("validee", true));
        assert!(!saisie_possible("incomplet", false));
    }

    #[test]
    fn un_motif_interne_court_est_refuse() {
        let mut s = saisie("admis");
        s.motif_interne = " a ".into();
        assert!(corps_decision(&s, utc).is_err());
    }

    #[test]
    fn la_reserve_est_obligatoire_et_propre_au_sens() {
        let mut s = saisie("admis_sous_reserve");
        assert!(corps_decision(&s, utc).is_err());
        s.reserve = "Bulletin du 1er trimestre".into();
        let c = corps_decision(&s, utc).unwrap();
        assert_eq!(c.reserve.as_deref(), Some("Bulletin du 1er trimestre"));
        // Une réserve saisie puis un autre sens choisi ne part pas.
        let mut s2 = saisie("admis");
        s2.reserve = "oubliée".into();
        assert_eq!(corps_decision(&s2, utc).unwrap().reserve, None);
    }

    #[test]
    fn passer_devant_exige_son_motif() {
        let mut s = saisie("admis");
        s.confirmer_passer_devant = true;
        assert!(corps_decision(&s, utc).is_err());
        s.motif_passer_devant = "Fratrie déjà inscrite".into();
        let c = corps_decision(&s, utc).unwrap();
        assert!(c.confirmer_passer_devant);
        assert_eq!(
            c.motif_passer_devant.as_deref(),
            Some("Fratrie déjà inscrite")
        );
    }

    #[test]
    fn la_plage_calme_demande_confirmation() {
        let mut s = saisie("admis");
        s.publier_le = "2026-12-10T21:00".into(); // jeudi soir
        assert!(corps_decision(&s, utc).is_err());
        s.confirmer_plage_calme = true;
        assert!(corps_decision(&s, utc).unwrap().publier_le.is_some());
        let mut d = saisie("admis");
        d.publier_le = "2026-12-13T10:00".into(); // dimanche
        assert!(corps_decision(&d, utc).is_err());
        let mut ok = saisie("admis");
        ok.publier_le = "2026-12-10T10:00".into();
        assert!(corps_decision(&ok, utc).unwrap().publier_le.is_some());
    }

    #[test]
    fn publication_illisible_et_immediate() {
        let mut s = saisie("admis");
        s.publier_le = "demain".into();
        assert!(corps_decision(&s, utc).is_err());
        assert_eq!(
            corps_decision(&saisie("admis"), utc).unwrap().publier_le,
            None
        );
        assert!(lire_publication("").is_none());
        assert_eq!(
            lire_publication("2026-12-10T08:30").unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 10)
                .unwrap()
                .and_hms_opt(8, 30, 0)
                .unwrap()
        );
    }

    #[test]
    fn sens_inconnu_refuse_et_libelles() {
        assert!(corps_decision(&saisie("peut-etre"), utc).is_err());
        assert_eq!(libelle_sens("admis_sous_reserve"), "Admis sous réserve");
        assert_eq!(libelle_sens("x"), "Décision inconnue");
        assert_eq!(ton_sens("refuse"), TonEtat::Mal);
    }

    #[test]
    fn relire_le_courrier_ne_recharge_pas_la_liste() {
        let vue = include_str!("decisions.rs");
        assert!(vue.contains("let lecture = Ecriture::nouveau(Callback::new(|_| {}));"));
        let debut = vue
            .find("let voir_courrier = ")
            .expect("lecture du courrier");
        let fin = vue.find("let publier = ").expect("publication");
        assert!(vue[debut..fin].contains("lecture.lancer("));
    }
}
