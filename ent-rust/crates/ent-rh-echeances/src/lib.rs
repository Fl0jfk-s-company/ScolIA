//! Échéances légales du personnel de l'OGEC (socle 49, lot RH6a ; §1 point 6, §16, RHP-199) : fonctions pures qui calculent la date
//! d'une échéance à partir des faits du dossier, puis son niveau d'alerte. Aucun accès à la base, aucune horloge (la date du jour est
//! un argument). [NV] Les durées et délais ci-dessous sont des lectures à faire valider par le juriste en droit social (Q-RH5).
//!
//! Une échéance ne contient jamais de donnée de santé : une visite est une date et un avis « apte / apte avec aménagements /
//! inapte » est hors de ce lot (R-RH6).

use ent_dsn::date::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Nature {
    Dpae,
    FinEssai,
    FinCdd,
    VisiteInformation,
    EntretienParcours,
    BilanHuitAns,
    TitreSejour,
    SignalementDsn,
    DsnMensuelle,
}

impl Nature {
    /// Code stocké (colonne `nature` de `ent_rh_echeance`, §25).
    pub fn code(self) -> &'static str {
        match self {
            Nature::Dpae => "dpae",
            Nature::FinEssai => "fin_essai",
            Nature::FinCdd => "fin_cdd",
            Nature::VisiteInformation => "visite",
            Nature::EntretienParcours => "entretien_parcours",
            Nature::BilanHuitAns => "bilan_8_ans",
            Nature::TitreSejour => "titre_sejour",
            Nature::SignalementDsn => "signalement_dsn",
            Nature::DsnMensuelle => "dsn_mensuelle",
        }
    }

    /// Nombre de jours avant l'échéance où elle devient « proche ».
    pub fn preavis_jours(self) -> i64 {
        match self {
            Nature::Dpae | Nature::SignalementDsn => 2,
            Nature::DsnMensuelle => 7,
            Nature::FinEssai | Nature::FinCdd => 30,
            Nature::VisiteInformation => 30,
            Nature::TitreSejour => 90,
            Nature::EntretienParcours | Nature::BilanHuitAns => 60,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Niveau {
    Depassee,
    Aujourdhui,
    Proche,
    Lointaine,
}

pub fn niveau(nature: Nature, echeance: Date, aujourdhui: Date) -> Niveau {
    if echeance < aujourdhui {
        return Niveau::Depassee;
    }
    if echeance == aujourdhui {
        return Niveau::Aujourdhui;
    }
    let reste = jours_entre(aujourdhui, echeance);
    if reste <= nature.preavis_jours() {
        Niveau::Proche
    } else {
        Niveau::Lointaine
    }
}

fn jours_entre(a: Date, b: Date) -> i64 {
    // b - a, calculé par ajouts successifs bornés : les écarts utiles sont inférieurs à dix ans
    let mut n = 0i64;
    let mut c = a;
    while c < b {
        c = c.ajouter_jours(1);
        n += 1;
        if n > 4000 {
            break;
        }
    }
    n
}

/// DPAE : au plus tôt 8 jours avant l'embauche, au plus tard **avant** l'embauche : l'échéance est la veille de l'embauche
/// (le jour même est déjà en retard).
pub fn dpae(embauche: Date) -> Date {
    embauche.ajouter_jours(-1)
}

/// Dernier jour de la période d'essai : début + durée (mois) − 1 jour. Le renouvellement ajoute ses propres mois.
pub fn fin_essai(debut: Date, duree_mois: i32, renouvellement_mois: i32) -> Date {
    debut
        .ajouter_mois(duree_mois + renouvellement_mois)
        .ajouter_jours(-1)
}

/// Fin du CDD : la date de fin prévue au contrat, dont l'échéance de décision (renouvellement, fin) est connue d'avance.
pub fn fin_cdd(fin_prevue: Date) -> Date {
    fin_prevue
}

/// Visite d'information et de prévention : dans les 3 mois suivant la prise de poste (apprenti : 2 mois ; travailleur de nuit : avant
/// l'affectation, non traité ici). [NV]
pub fn visite_information(embauche: Date, apprenti: bool) -> Date {
    embauche.ajouter_mois(if apprenti { 2 } else { 3 })
}

/// Entretien de parcours professionnel : dans l'année de l'embauche, puis tous les 4 ans (loi n° 2025-989). [NV] « Dans l'année »
/// est lu comme 12 mois après l'embauche.
pub fn entretien_parcours(embauche: Date, dernier_entretien: Option<Date>) -> Date {
    match dernier_entretien {
        Some(d) => d.ajouter_mois(48),
        None => embauche.ajouter_mois(12),
    }
}

/// Bilan à 8 ans d'ancienneté dans l'entreprise.
pub fn bilan_huit_ans(embauche: Date) -> Date {
    embauche.ajouter_mois(96)
}

/// Titre de séjour : l'échéance est la date d'expiration ; l'alerte part 90 jours avant (`Nature::preavis_jours`).
pub fn titre_sejour(expiration: Date) -> Date {
    expiration
}

/// Signalement DSN : 5 jours calendaires après la connaissance (RR-35).
pub fn signalement_dsn(connaissance: Date) -> Date {
    ent_dsn::delai_signalement(connaissance)
}

/// DSN mensuelle du mois `(annee, mois)`.
pub fn dsn_mensuelle(
    annee: i32,
    mois: u8,
    cinquante_et_plus: bool,
    paie_decalee: bool,
) -> Option<Date> {
    ent_dsn::echeance_depot(
        annee,
        mois,
        ent_dsn::jour_echeance(cinquante_et_plus, paie_decalee),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Echeance {
    pub nature: Nature,
    pub date: Date,
    /// Identifiant interne du salarié (jamais le nom ni le NIR) ; `None` pour une échéance de l'établissement.
    pub salarie: Option<String>,
}

/// Tableau trié : dépassées d'abord, puis par date, puis par nature. Ne garde que ce qui est dépassé, du jour ou à moins de `horizon_jours` (une échéance proche au-delà de l'horizon est écartée).
pub fn tableau(
    mut v: Vec<Echeance>,
    aujourdhui: Date,
    horizon_jours: i64,
) -> Vec<(Echeance, Niveau)> {
    v.sort_by(|a, b| {
        (a.date, a.nature.code(), &a.salarie).cmp(&(b.date, b.nature.code(), &b.salarie))
    });
    v.into_iter()
        .map(|e| {
            let n = niveau(e.nature, e.date, aujourdhui);
            (e, n)
        })
        .filter(|(e, n)| {
            matches!(n, Niveau::Depassee | Niveau::Aujourdhui)
                || jours_entre(aujourdhui, e.date) <= horizon_jours
        })
        .collect()
}
