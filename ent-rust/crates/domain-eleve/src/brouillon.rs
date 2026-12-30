//! Socle 30 (assistant IA), lot CH3a : cycle de vie et empreinte d'un **brouillon d'action** (domaine pur, sans base).
//!
//! Un brouillon est la carte côté serveur d'une action préparée (par l'assistant, la palette, une règle ou un contrôle) qu'une personne
//! confirme, modifie ou abandonne. Ce module ne fait que deux choses, toutes deux déterministes :
//!
//! - la **machine à états** ([`transition`]) : `propose → confirme → execute`, et les sorties `abandonne`, `expire`,
//!   `refuse_reverification`, `echec`. Aucune autre transition n'existe ; les états finals sont définitifs ;
//! - l'**empreinte** ([`empreinte`]) : SHA-256 de la forme canonique `(commande, paramètres résolus triés par nom, état simulé)`. L'ordre
//!   des paramètres est sans effet ; toute valeur modifiée change l'empreinte. La re-vérification (CH3b) recalcule l'empreinte à la
//!   confirmation : si elle diffère, rien ne s'exécute en silence.
//!
//! Les paramètres sont des identifiants **résolus** avant la simulation : jamais de jeton, jamais de chaîne produite par le modèle.

use chrono::{DateTime, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Délai de validité d'un brouillon, en minutes (R-CH, fiche CH3a).
pub const VALIDITE_MINUTES: i64 = 15;
/// Nombre maximal d'éléments décochables d'un lot.
pub const ELEMENTS_MAX: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Etat {
    Propose,
    Confirme,
    Execute,
    Abandonne,
    Expire,
    RefuseReverification,
    Echec,
}

impl Etat {
    pub const TOUS: [Etat; 7] = [
        Etat::Propose,
        Etat::Confirme,
        Etat::Execute,
        Etat::Abandonne,
        Etat::Expire,
        Etat::RefuseReverification,
        Etat::Echec,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Etat::Propose => "propose",
            Etat::Confirme => "confirme",
            Etat::Execute => "execute",
            Etat::Abandonne => "abandonne",
            Etat::Expire => "expire",
            Etat::RefuseReverification => "refuse_reverification",
            Etat::Echec => "echec",
        }
    }

    pub fn depuis_code(code: &str) -> Option<Etat> {
        Etat::TOUS.into_iter().find(|e| e.code() == code)
    }

    /// Un brouillon `propose` est le seul à pouvoir encore être confirmé ; `confirme` attend son exécution ; le reste est définitif.
    pub const fn est_final(self) -> bool {
        !matches!(self, Etat::Propose | Etat::Confirme)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Evenement {
    /// La personne confirme (les contrôles de CH3b ont déjà eu lieu).
    Confirmer,
    /// La commande métier s'est exécutée (fait, journal, outbox dans la même transaction).
    Executer,
    Abandonner,
    /// Le délai est dépassé.
    Expirer,
    /// L'état simulé a changé entre l'aperçu et la confirmation : rien n'est exécuté.
    RefuserReverification,
    /// L'exécution a échoué (la transaction est annulée, le brouillon garde la trace).
    Echouer,
}

impl Evenement {
    pub const TOUS: [Evenement; 6] = [
        Evenement::Confirmer,
        Evenement::Executer,
        Evenement::Abandonner,
        Evenement::Expirer,
        Evenement::RefuserReverification,
        Evenement::Echouer,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("transition interdite : {} ne peut pas recevoir {:?}", .etat.code(), .evenement)]
pub struct TransitionInterdite {
    pub etat: Etat,
    pub evenement: Evenement,
}

/// Table de transitions **exhaustive** (aucun `_ =>` : un nouvel état ou événement ne compile pas sans décision).
pub fn transition(etat: Etat, evenement: Evenement) -> Result<Etat, TransitionInterdite> {
    use Etat as E;
    use Evenement as V;
    let suite = match (etat, evenement) {
        (E::Propose, V::Confirmer) => Some(E::Confirme),
        (E::Propose, V::Abandonner) => Some(E::Abandonne),
        (E::Propose, V::Expirer) => Some(E::Expire),
        (E::Propose, V::RefuserReverification) => Some(E::RefuseReverification),
        (E::Propose, V::Echouer) => Some(E::Echec),
        (E::Propose, V::Executer) => None,
        (E::Confirme, V::Executer) => Some(E::Execute),
        (E::Confirme, V::Echouer) => Some(E::Echec),
        (E::Confirme, V::Confirmer | V::Abandonner | V::Expirer | V::RefuserReverification) => None,
        (E::Execute | E::Abandonne | E::Expire | E::RefuseReverification | E::Echec, _) => None,
    };
    suite.ok_or(TransitionInterdite { etat, evenement })
}

/// Valeur résolue d'un paramètre : un seul type par paramètre (même modèle que les réponses du socle 18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valeur {
    Uuid(Uuid),
    Date(NaiveDate),
    Instant(DateTime<Utc>),
    Entier(i64),
    /// Décimal en notation canonique (`-12.50`) : jamais de flottant.
    Decimal(String),
    TexteCourt(String),
    /// Code d'une liste fermée (`^[a-z][a-z0-9_]{0,59}$`).
    Code(String),
    Booleen(bool),
}

impl Valeur {
    pub const fn type_code(&self) -> &'static str {
        match self {
            Valeur::Uuid(_) => "uuid",
            Valeur::Date(_) => "date",
            Valeur::Instant(_) => "instant",
            Valeur::Entier(_) => "entier",
            Valeur::Decimal(_) => "decimal",
            Valeur::TexteCourt(_) => "texte_court",
            Valeur::Code(_) => "code",
            Valeur::Booleen(_) => "booleen",
        }
    }

    fn canonique(&self) -> String {
        match self {
            Valeur::Uuid(u) => u.hyphenated().to_string(),
            Valeur::Date(d) => d.format("%Y-%m-%d").to_string(),
            Valeur::Instant(i) => i.to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
            Valeur::Entier(n) => n.to_string(),
            Valeur::Decimal(s) => normaliser_decimal(s),
            Valeur::TexteCourt(s) | Valeur::Code(s) => s.clone(),
            Valeur::Booleen(b) => b.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parametre {
    pub nom: String,
    pub valeur: Valeur,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ParametreInvalide {
    #[error("nom de paramètre invalide (minuscules, chiffres, tiret bas ; 1 à 60 caractères)")]
    Nom,
    #[error("deux paramètres portent le même nom")]
    Doublon,
    #[error("valeur de paramètre invalide")]
    Valeur,
}

fn nom_valide(n: &str) -> bool {
    let mut it = n.chars();
    matches!(it.next(), Some(c) if c.is_ascii_lowercase())
        && n.len() <= 60
        && it.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Forme canonique d'un décimal : sans zéro de fin, sans point orphelin, sans « -0 ». La base (`NUMERIC(20,6)`) rend `12.500000` pour
/// `12.5` : l'empreinte porte donc toujours la forme canonique, jamais la forme brute.
pub fn normaliser_decimal(s: &str) -> String {
    let (neg, t) = s.strip_prefix('-').map_or((false, s), |t| (true, t));
    let (ent, frac) = t.split_once('.').map_or((t, ""), |(a, b)| (a, b));
    let ent = ent.trim_start_matches('0');
    let ent = if ent.is_empty() { "0" } else { ent };
    let frac = frac.trim_end_matches('0');
    let corps = if frac.is_empty() {
        ent.to_string()
    } else {
        format!("{ent}.{frac}")
    };
    if neg && corps != "0" {
        format!("-{corps}")
    } else {
        corps
    }
}

fn decimal_valide(s: &str) -> bool {
    let t = s.strip_prefix('-').unwrap_or(s);
    let (ent, frac) = t.split_once('.').map_or((t, ""), |(a, b)| (a, b));
    !ent.is_empty()
        && ent.len() <= 14
        && frac.len() <= 6
        && ent.bytes().all(|b| b.is_ascii_digit())
        && frac.bytes().all(|b| b.is_ascii_digit())
        && (t.contains('.') == !frac.is_empty())
}

/// Contrôle les paramètres résolus : noms uniques et conformes, valeurs bornées (le texte court tient en 200 caractères, sans saut de ligne).
pub fn verifier_parametres(parametres: &[Parametre]) -> Result<(), ParametreInvalide> {
    let mut vus: Vec<&str> = Vec::with_capacity(parametres.len());
    for p in parametres {
        if !nom_valide(&p.nom) {
            return Err(ParametreInvalide::Nom);
        }
        if vus.contains(&p.nom.as_str()) {
            return Err(ParametreInvalide::Doublon);
        }
        vus.push(&p.nom);
        let ok = match &p.valeur {
            Valeur::Decimal(s) => decimal_valide(s),
            Valeur::TexteCourt(s) => {
                !s.trim().is_empty() && s.chars().count() <= 200 && !s.contains(['\n', '\r', '\0'])
            }
            Valeur::Code(s) => nom_valide(s),
            _ => true,
        };
        if !ok {
            return Err(ParametreInvalide::Valeur);
        }
    }
    Ok(())
}

fn champ(h: &mut Sha256, octets: &[u8]) {
    // Préfixe de longueur : « ab »+« c » ne se confond jamais avec « a »+« bc ».
    h.update((octets.len() as u64).to_be_bytes());
    h.update(octets);
}

/// Empreinte SHA-256 (hexadécimal minuscule, 64 caractères) de `(commande, paramètres triés par nom, état simulé)`.
///
/// `etat_simule` est le condensé de l'état que la simulation a lu (fourni par la commande du socle) : si les données changent entre
/// l'aperçu et la confirmation, l'empreinte recalculée diffère.
pub fn empreinte(commande_code: &str, parametres: &[Parametre], etat_simule: &str) -> String {
    let mut tries: Vec<&Parametre> = parametres.iter().collect();
    tries.sort_by(|a, b| a.nom.cmp(&b.nom));
    let mut h = Sha256::new();
    champ(&mut h, b"ent-brouillon:v1");
    champ(&mut h, commande_code.as_bytes());
    h.update((tries.len() as u64).to_be_bytes());
    for p in tries {
        champ(&mut h, p.nom.as_bytes());
        champ(&mut h, p.valeur.type_code().as_bytes());
        champ(&mut h, p.valeur.canonique().as_bytes());
    }
    champ(&mut h, etat_simule.as_bytes());
    h.finalize().iter().map(|o| format!("{o:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(nom: &str, v: Valeur) -> Parametre {
        Parametre {
            nom: nom.into(),
            valeur: v,
        }
    }

    #[test]
    fn table_de_verite_des_transitions() {
        use Etat::*;
        use Evenement as V;
        let permises = [
            (Propose, V::Confirmer, Confirme),
            (Propose, V::Abandonner, Abandonne),
            (Propose, V::Expirer, Expire),
            (Propose, V::RefuserReverification, RefuseReverification),
            (Propose, V::Echouer, Echec),
            (Confirme, V::Executer, Execute),
            (Confirme, V::Echouer, Echec),
        ];
        for etat in Etat::TOUS {
            for ev in Evenement::TOUS {
                let attendu = permises
                    .iter()
                    .find(|(e, v, _)| *e == etat && *v == ev)
                    .map(|(_, _, s)| *s);
                assert_eq!(transition(etat, ev).ok(), attendu, "{etat:?} + {ev:?}");
            }
        }
    }

    #[test]
    fn les_etats_finals_ne_repartent_jamais() {
        for etat in Etat::TOUS.into_iter().filter(|e| e.est_final()) {
            assert!(
                Evenement::TOUS
                    .into_iter()
                    .all(|v| transition(etat, v).is_err()),
                "{etat:?}"
            );
        }
        assert!(!Etat::Propose.est_final() && !Etat::Confirme.est_final());
    }

    #[test]
    fn les_codes_d_etat_sont_ceux_de_la_base() {
        for e in Etat::TOUS {
            assert_eq!(Etat::depuis_code(e.code()), Some(e));
        }
        assert_eq!(Etat::depuis_code("autre"), None);
        assert_eq!(Etat::RefuseReverification.code(), "refuse_reverification");
    }

    #[test]
    fn meme_parametres_meme_empreinte_quel_que_soit_l_ordre() {
        let a = p("eleve_id", Valeur::Uuid(Uuid::from_u128(1)));
        let b = p("motif", Valeur::Code("retard".into()));
        let e1 = empreinte("absence.justifier", &[a.clone(), b.clone()], "etat-1");
        let e2 = empreinte("absence.justifier", &[b, a], "etat-1");
        assert_eq!(e1, e2);
        assert_eq!(e1.len(), 64);
        assert!(e1
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    }

    #[test]
    fn tout_changement_modifie_l_empreinte() {
        let base = [
            p("n", Valeur::Entier(3)),
            p("t", Valeur::TexteCourt("ab".into())),
        ];
        let ref_ = empreinte("c", &base, "s");
        assert_ne!(ref_, empreinte("d", &base, "s"), "commande");
        assert_ne!(ref_, empreinte("c", &base, "autre"), "état simulé");
        assert_ne!(
            ref_,
            empreinte("c", &[p("n", Valeur::Entier(4)), base[1].clone()], "s"),
            "valeur"
        );
        assert_ne!(
            ref_,
            empreinte("c", &[p("m", Valeur::Entier(3)), base[1].clone()], "s"),
            "nom"
        );
        assert_ne!(ref_, empreinte("c", &base[..1], "s"), "paramètre retiré");
        // Même texte, autre type : ne se confond pas.
        assert_ne!(
            empreinte("c", &[p("x", Valeur::Code("ab".into()))], "s"),
            empreinte("c", &[p("x", Valeur::TexteCourt("ab".into()))], "s")
        );
    }

    #[test]
    fn un_decimal_a_une_seule_forme_canonique() {
        for (brut, canon) in [
            ("12.500000", "12.5"),
            ("12.5", "12.5"),
            ("007", "7"),
            ("-0.000", "0"),
            ("0.0", "0"),
            ("-3.10", "-3.1"),
            ("5", "5"),
        ] {
            assert_eq!(normaliser_decimal(brut), canon, "{brut}");
        }
        assert_eq!(
            empreinte("c", &[p("m", Valeur::Decimal("12.500000".into()))], "s"),
            empreinte("c", &[p("m", Valeur::Decimal("12.5".into()))], "s")
        );
    }

    #[test]
    fn la_concatenation_est_sans_ambiguite() {
        let a = empreinte("ab", &[p("c", Valeur::Entier(1))], "s");
        let b = empreinte("a", &[p("bc", Valeur::Entier(1))], "s");
        assert_ne!(a, b);
        assert_ne!(empreinte("c", &[], "ab"), empreinte("ca", &[], "b"));
    }

    #[test]
    fn les_parametres_mal_formes_sont_refuses() {
        assert!(verifier_parametres(&[p("ok_1", Valeur::Booleen(true))]).is_ok());
        assert_eq!(
            verifier_parametres(&[p("Ok", Valeur::Booleen(true))]),
            Err(ParametreInvalide::Nom)
        );
        assert_eq!(
            verifier_parametres(&[p("", Valeur::Booleen(true))]),
            Err(ParametreInvalide::Nom)
        );
        assert_eq!(
            verifier_parametres(&[p("a", Valeur::Entier(1)), p("a", Valeur::Entier(2))]),
            Err(ParametreInvalide::Doublon)
        );
        for mauvais in ["", "1.", ".5", "1,5", "abc", "1.1234567", "--1"] {
            assert_eq!(
                verifier_parametres(&[p("d", Valeur::Decimal(mauvais.into()))]),
                Err(ParametreInvalide::Valeur),
                "{mauvais}"
            );
        }
        for bon in ["0", "-12.50", "1234.000001"] {
            assert!(
                verifier_parametres(&[p("d", Valeur::Decimal(bon.into()))]).is_ok(),
                "{bon}"
            );
        }
        assert!(verifier_parametres(&[p("t", Valeur::TexteCourt("a\nb".into()))]).is_err());
        assert!(verifier_parametres(&[p("t", Valeur::TexteCourt("x".repeat(201)))]).is_err());
        assert!(verifier_parametres(&[p("c", Valeur::Code("Majuscule".into()))]).is_err());
    }
}
