//! Socle 8, lot N4 — moteur de gabarits : langues, variantes FALC, valeurs typées, rendu et empreinte
//! (`08_NOTIFICATIONS.md` §9.7, R-N30, R-N62).
//!
//! Le gabarit **français** de chaque nature reste dans le catalogue (`Gabarit`). Les traductions et les variantes
//! FALC sont dans `traductions.rs` (textes écrits par ScolIA, jamais traduits automatiquement, versionnés avec la
//! nature). Le rendu :
//! - choisit la variante demandée (langue, FALC) et **retombe sur le français** si elle n'existe pas : jamais de
//!   texte vide, jamais deux langues dans un même message (R-N62) ;
//! - remplace chaque `{variable}` en **une seule passe** (une valeur qui contient des accolades n'est pas
//!   réinterprétée) et refuse une variable inconnue ou sans valeur (`ErreurRendu`) ;
//! - localise les valeurs codées (demi-journée, sens d'une décision, date) dans la langue du message ;
//! - prépare l'enveloppe SMS (normalisation GSM, décompte des segments) et calcule l'empreinte du texte rendu,
//!   pour le journal des envois (lot N8).

use super::contrat::{variables_de, NatureAvisDecl};
use super::sms::{analyser, normaliser_gsm, normaliser_signes, AnalyseSms};
use super::traductions::{variante, Variante};
use chrono::NaiveDate;
use sha2::{Digest, Sha256};

/// Langues livrées en V1 (§9.7, Q-N15) ; le français est la langue de repli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Langue {
    Fr,
    En,
    Ar,
    Es,
    Pt,
    Tr,
    Ro,
    Uk,
    Ru,
    Zh,
}

impl Langue {
    pub const TOUTES: [Langue; 10] = [
        Langue::Fr,
        Langue::En,
        Langue::Ar,
        Langue::Es,
        Langue::Pt,
        Langue::Tr,
        Langue::Ro,
        Langue::Uk,
        Langue::Ru,
        Langue::Zh,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Langue::Fr => "fr",
            Langue::En => "en",
            Langue::Ar => "ar",
            Langue::Es => "es",
            Langue::Pt => "pt",
            Langue::Tr => "tr",
            Langue::Ro => "ro",
            Langue::Uk => "uk",
            Langue::Ru => "ru",
            Langue::Zh => "zh",
        }
    }

    /// Lit la préférence d'une personne (`ent_personne_preference.langue`) : sous-étiquette principale,
    /// insensible à la casse (`pt-BR`, `zh-Hans`, `FR`). `None` : langue non livrée ou illisible.
    pub fn depuis_code(code: &str) -> Option<Langue> {
        let principal = code.trim().split(['-', '_']).next()?.to_ascii_lowercase();
        Langue::TOUTES.into_iter().find(|l| l.code() == principal)
    }

    /// L'arabe s'écrit de droite à gauche : l'interface et l'e-mail HTML en tiennent compte (`dir="rtl"`).
    pub fn droite_a_gauche(self) -> bool {
        self == Langue::Ar
    }

    /// Les langues sans translittération possible vers GSM-7 : leur SMS part en UCS-2 (coût affiché à l'aperçu).
    pub fn alphabet_latin(self) -> bool {
        !matches!(self, Langue::Ar | Langue::Uk | Langue::Ru | Langue::Zh)
    }

    fn ce_jour(self) -> &'static str {
        match self {
            Langue::Fr => "ce jour",
            Langue::En => "this day",
            Langue::Ar => "هذا اليوم",
            Langue::Es => "ese día",
            Langue::Pt => "esse dia",
            Langue::Tr => "o gün",
            Langue::Ro => "această zi",
            Langue::Uk => "цей день",
            Langue::Ru => "этот день",
            Langue::Zh => "当日",
        }
    }

    fn jour(self, j: NaiveDate) -> String {
        match self {
            Langue::Zh => j.format("%Y年%m月%d日").to_string(),
            // Chiffres latins partout, jour avant mois : le même format qu'à l'écran de l'ENT.
            _ => j.format("%d/%m/%Y").to_string(),
        }
    }

    /// Demi-journée : le texte commence par l'espace qui le sépare du mot précédent (sauf en chinois).
    fn periode(self, p: Option<&str>) -> &'static str {
        let (matin, apres_midi) = match self {
            Langue::Fr => (" (matin)", " (après-midi)"),
            Langue::En => (" (morning)", " (afternoon)"),
            Langue::Ar => (" (صباحًا)", " (بعد الظهر)"),
            Langue::Es => (" (mañana)", " (tarde)"),
            Langue::Pt => (" (manhã)", " (tarde)"),
            Langue::Tr => (" (sabah)", " (öğleden sonra)"),
            Langue::Ro => (" (dimineața)", " (după-amiaza)"),
            Langue::Uk => (" (ранок)", " (після обіду)"),
            Langue::Ru => (" (утро)", " (вторая половина дня)"),
            Langue::Zh => ("（上午）", "（下午）"),
        };
        match p {
            Some("matin") => matin,
            Some("apres_midi") => apres_midi,
            _ => "",
        }
    }

    /// Sens d'une décision d'assiduité ; une valeur inconnue se rend « modifiée », comme avant le lot N4.
    fn decision(self, d: Option<&str>) -> &'static str {
        let (oui, non, autre) = match self {
            Langue::Fr => ("justifiée", "non justifiée", "modifiée"),
            Langue::En => ("justified", "not justified", "changed"),
            Langue::Ar => ("مبررة", "غير مبررة", "معدّلة"),
            Langue::Es => ("justificada", "no justificada", "modificada"),
            Langue::Pt => ("justificada", "não justificada", "alterada"),
            Langue::Tr => ("mazeretli", "mazeretsiz", "değiştirildi"),
            Langue::Ro => ("motivată", "nemotivată", "modificată"),
            Langue::Uk => ("виправдано", "не виправдано", "змінено"),
            Langue::Ru => ("оправдано", "не оправдано", "изменено"),
            Langue::Zh => ("已获准", "未获准", "已更改"),
        };
        match d {
            Some("justifiee") => oui,
            Some("non_justifiee") => non,
            _ => autre,
        }
    }
}

/// Choix demandé pour une personne : sa langue et, si elle l'a demandé, la variante FALC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choix {
    pub langue: Langue,
    pub falc: bool,
}

impl Choix {
    pub const FRANCAIS: Choix = Choix {
        langue: Langue::Fr,
        falc: false,
    };

    /// Depuis la préférence stockée ; langue absente ou non livrée : français.
    pub fn depuis_preference(langue: Option<&str>, falc: bool) -> Choix {
        Choix {
            langue: langue.and_then(Langue::depuis_code).unwrap_or(Langue::Fr),
            falc,
        }
    }
}

/// Valeurs d'un avis au rendu. Typées : un prénom est du texte, un jour est une date, une demi-journée et une
/// décision sont des **codes** (jamais du texte libre), localisés au rendu.
#[derive(Debug, Clone, Default)]
pub struct Valeurs {
    pub prenom: Option<String>,
    pub jour: Option<NaiveDate>,
    pub periode: Option<String>,
    pub decision: Option<String>,
}

/// Erreur de rendu : le gabarit est corrigé, jamais deviné.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurRendu {
    #[error("variable « {0} » inconnue du moteur de gabarits")]
    VariableInconnue(String),
    #[error("accolade non fermée dans le gabarit")]
    AccoladeOuverte,
}

/// Sortie du rendu : les trois textes d'un avis et ce qu'il faut tracer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendu {
    /// Langue réellement servie (le repli sur le français est visible ici).
    pub langue: Langue,
    pub falc: bool,
    /// `true` si la variante demandée n'existe pas pour cette nature (langue ou FALC non livré).
    pub repli: bool,
    pub titre: String,
    pub corps: String,
    /// Enveloppe SMS déjà normalisée GSM : une seule langue (R-N62).
    pub sms: String,
    pub sms_analyse: AnalyseSms,
    /// Version du gabarit de la nature (tracée avec le rendu).
    pub gabarit_version: u16,
    /// SHA-256 hexadécimal de `titre \0 corps \0 sms` : preuve de ce qui est parti (journal figé, lot N8).
    pub empreinte: String,
}

/// Valeur d'une variable, localisée ; `None` pour un nom inconnu du moteur.
fn valeur(nom: &str, langue: Langue, v: &Valeurs) -> Option<String> {
    Some(match nom {
        "prenom" => v.prenom.clone().unwrap_or_default(),
        "jour" => v
            .jour
            .map(|j| langue.jour(j))
            .unwrap_or_else(|| langue.ce_jour().to_string()),
        "periode" => langue.periode(v.periode.as_deref()).to_string(),
        "decision" => langue.decision(v.decision.as_deref()).to_string(),
        _ => return None,
    })
}

/// Remplace les `{variable}` en une seule passe. `traiter` s'applique à chaque valeur insérée (le SMS y met la
/// normalisation des signes, jamais la translittération d'un nom propre).
fn substituer(
    texte: &str,
    langue: Langue,
    v: &Valeurs,
    traiter: impl Fn(&str) -> String,
) -> Result<String, ErreurRendu> {
    let mut sortie = String::with_capacity(texte.len() + 16);
    let mut reste = texte;
    while let Some(i) = reste.find('{') {
        sortie.push_str(&reste[..i]);
        let apres = &reste[i + 1..];
        let Some(j) = apres.find('}') else {
            return Err(ErreurRendu::AccoladeOuverte);
        };
        let nom = &apres[..j];
        let val =
            valeur(nom, langue, v).ok_or_else(|| ErreurRendu::VariableInconnue(nom.to_string()))?;
        sortie.push_str(&traiter(&val));
        reste = &apres[j + 1..];
    }
    sortie.push_str(reste);
    Ok(sortie)
}

/// Les trois textes d'une variante de gabarit (français du catalogue ou traduction).
fn textes<'a>(n: &'a NatureAvisDecl, choix: Choix) -> (Langue, bool, bool, Variante<'a>) {
    if let Some(v) = variante(n, choix.langue, choix.falc) {
        return (choix.langue, choix.falc, false, v);
    }
    // FALC non livré dans cette langue : même langue, variante courante. Langue non livrée : français.
    if choix.falc {
        if let Some(v) = variante(n, choix.langue, false) {
            return (choix.langue, false, true, v);
        }
    }
    let g = &n.gabarit;
    (
        Langue::Fr,
        false,
        choix != Choix::FRANCAIS,
        Variante {
            titre: g.titre,
            corps: g.corps,
            sms: g.sms,
        },
    )
}

/// Rend une nature pour une personne (R-N30 : à appeler au dernier moment, avec les valeurs lues avec ses droits).
pub fn rendre(n: &NatureAvisDecl, choix: Choix, v: &Valeurs) -> Result<Rendu, ErreurRendu> {
    let (langue, falc, repli, t) = textes(n, choix);
    let titre = substituer(t.titre, langue, v, |s| s.to_string())?;
    let corps = substituer(t.corps, langue, v, |s| s.to_string())?;
    // SMS : le texte du gabarit est normalisé (et translittéré), les valeurs seulement nettoyées de leurs signes.
    let sms = substituer(&normaliser_gsm(t.sms), langue, v, normaliser_signes)?;
    let sms_analyse = analyser(&sms);
    let mut h = Sha256::new();
    h.update(titre.as_bytes());
    h.update([0]);
    h.update(corps.as_bytes());
    h.update([0]);
    h.update(sms.as_bytes());
    let empreinte = h.finalize().iter().map(|o| format!("{o:02x}")).collect();
    Ok(Rendu {
        langue,
        falc,
        repli,
        titre,
        corps,
        sms,
        sms_analyse,
        gabarit_version: n.version,
        empreinte,
    })
}

/// Variables d'un texte, triées et sans doublon (comparaison des traductions au français).
pub fn ensemble_variables(texte: &str) -> Vec<&str> {
    let mut v = variables_de(texte);
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntf::catalogue::{
        ABSENCE_CONSTATEE, ABSENCE_DECISION, ABSENCE_JUSTIFIEE, NATURES, RETARD_CONSTATE,
    };
    use crate::ntf::sms::Codage;

    fn valeurs() -> Valeurs {
        Valeurs {
            prenom: Some("Léa".into()),
            jour: NaiveDate::from_ymd_opt(2026, 12, 10),
            periode: Some("matin".into()),
            decision: Some("justifiee".into()),
        }
    }

    #[test]
    fn le_francais_rend_comme_avant_le_lot_n4() {
        let r = rendre(&ABSENCE_CONSTATEE, Choix::FRANCAIS, &valeurs()).unwrap();
        assert_eq!(r.titre, "Absence de Léa");
        assert_eq!(
            r.corps,
            "Léa a été noté(e) absent(e) à l'appel le 10/12/2026 (matin). \
             Vous pouvez justifier cette absence depuis le portail famille."
        );
        assert!(!r.repli);
        assert_eq!(r.langue, Langue::Fr);
        // Sans demi-journée ni jour.
        let r = rendre(
            &ABSENCE_CONSTATEE,
            Choix::FRANCAIS,
            &Valeurs {
                prenom: Some("Léa".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(r.corps.contains("le ce jour"), "{}", r.corps);
        let d = rendre(
            &ABSENCE_DECISION,
            Choix::FRANCAIS,
            &Valeurs {
                decision: Some("x".into()),
                ..valeurs()
            },
        )
        .unwrap();
        assert!(d.corps.contains("désormais modifiée"), "{}", d.corps);
    }

    #[test]
    fn dix_langues_pour_le_parcours_minimal_rendent_sans_variable_residuelle() {
        for n in [
            &ABSENCE_CONSTATEE,
            &RETARD_CONSTATE,
            &ABSENCE_JUSTIFIEE,
            &ABSENCE_DECISION,
        ] {
            for l in Langue::TOUTES {
                let r = rendre(
                    n,
                    Choix {
                        langue: l,
                        falc: false,
                    },
                    &valeurs(),
                )
                .unwrap();
                assert!(!r.repli, "{} / {}", n.code, l.code());
                assert_eq!(r.langue, l);
                for t in [&r.titre, &r.corps, &r.sms] {
                    assert!(
                        !t.is_empty() && !t.contains('{') && !t.contains('}'),
                        "{} / {} : {t}",
                        n.code,
                        l.code()
                    );
                }
                // Le prénom est dans chaque texte d'enveloppe, tel quel.
                assert!(
                    r.titre.contains("Léa") && r.sms.contains("Léa"),
                    "{} / {}",
                    n.code,
                    l.code()
                );
            }
        }
    }

    #[test]
    fn valeurs_localisees_dans_la_langue_du_message() {
        let en = rendre(
            &ABSENCE_CONSTATEE,
            Choix {
                langue: Langue::En,
                falc: false,
            },
            &valeurs(),
        )
        .unwrap();
        assert!(en.corps.contains("10/12/2026 (morning)"), "{}", en.corps);
        let zh = rendre(
            &ABSENCE_CONSTATEE,
            Choix {
                langue: Langue::Zh,
                falc: false,
            },
            &valeurs(),
        )
        .unwrap();
        assert!(zh.corps.contains("2026年12月10日（上午）"), "{}", zh.corps);
        let ru = rendre(
            &ABSENCE_DECISION,
            Choix {
                langue: Langue::Ru,
                falc: false,
            },
            &valeurs(),
        )
        .unwrap();
        assert!(ru.corps.contains("оправдано"), "{}", ru.corps);
        let sans = Valeurs {
            jour: None,
            ..valeurs()
        };
        let tr = rendre(
            &RETARD_CONSTATE,
            Choix {
                langue: Langue::Tr,
                falc: false,
            },
            &sans,
        )
        .unwrap();
        assert!(tr.corps.contains("o gün"), "{}", tr.corps);
    }

    #[test]
    fn repli_sur_le_francais_jamais_deux_langues() {
        // Nature sans traduction : français, repli signalé, SMS en français seul (R-N62).
        let n = crate::ntf::catalogue::nature("sante.passage_infirmerie").unwrap();
        let r = rendre(
            n,
            Choix {
                langue: Langue::Uk,
                falc: false,
            },
            &valeurs(),
        )
        .unwrap();
        assert!(r.repli);
        assert_eq!(r.langue, Langue::Fr);
        assert!(r.corps.contains("L'établissement"));
        assert!(!r.sms.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c)));
        // Choix français explicite : pas un repli.
        assert!(!rendre(n, Choix::FRANCAIS, &valeurs()).unwrap().repli);
    }

    #[test]
    fn falc_proposee_pour_trois_natures_sinon_variante_courante() {
        let falc = rendre(
            &ABSENCE_CONSTATEE,
            Choix {
                langue: Langue::Fr,
                falc: true,
            },
            &valeurs(),
        )
        .unwrap();
        let courant = rendre(&ABSENCE_CONSTATEE, Choix::FRANCAIS, &valeurs()).unwrap();
        assert!(falc.falc && !falc.repli);
        assert_ne!(falc.corps, courant.corps);
        // FALC : phrases courtes (≤ 12 mots), une idée par phrase.
        for phrase in falc
            .corps
            .split('.')
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            assert!(
                phrase.split_whitespace().count() <= 12,
                "phrase trop longue : {phrase}"
            );
        }
        // Nature sans FALC : variante courante, repli signalé.
        let r = rendre(
            &ABSENCE_DECISION,
            Choix {
                langue: Langue::Fr,
                falc: true,
            },
            &valeurs(),
        )
        .unwrap();
        assert!(!r.falc && r.repli);
        // FALC demandé dans une langue qui n'en a pas : la langue est gardée.
        let r = rendre(
            &ABSENCE_CONSTATEE,
            Choix {
                langue: Langue::En,
                falc: true,
            },
            &valeurs(),
        )
        .unwrap();
        assert!(!r.falc && r.repli && r.langue == Langue::En);
    }

    #[test]
    fn une_valeur_n_est_jamais_reinterpretee() {
        let v = Valeurs {
            prenom: Some("{jour}".into()),
            ..valeurs()
        };
        let r = rendre(&RETARD_CONSTATE, Choix::FRANCAIS, &v).unwrap();
        assert_eq!(r.titre, "Retard de {jour}");
        let fausse = NatureAvisDecl {
            gabarit: crate::ntf::contrat::Gabarit {
                titre: "x {inconnue}",
                ..RETARD_CONSTATE.gabarit
            },
            ..RETARD_CONSTATE
        };
        assert_eq!(
            rendre(&fausse, Choix::FRANCAIS, &valeurs()).unwrap_err(),
            ErreurRendu::VariableInconnue("inconnue".into())
        );
        let ouverte = NatureAvisDecl {
            gabarit: crate::ntf::contrat::Gabarit {
                titre: "x {prenom",
                ..RETARD_CONSTATE.gabarit
            },
            ..RETARD_CONSTATE
        };
        assert_eq!(
            rendre(&ouverte, Choix::FRANCAIS, &valeurs()).unwrap_err(),
            ErreurRendu::AccoladeOuverte
        );
    }

    #[test]
    fn sms_normalise_une_langue_segments_exacts() {
        // Français : l'enveloppe est entièrement en GSM-7 (« ç » et apostrophes courbes normalisés), un segment.
        for n in NATURES {
            let r = rendre(n, Choix::FRANCAIS, &valeurs()).unwrap();
            assert_eq!(r.sms_analyse.codage, Codage::Gsm7, "{} : {}", n.code, r.sms);
            assert_eq!(r.sms_analyse.segments, 1, "{}", n.code);
            // Même choix de codage que le fournisseur (source unique du jeu de caractères).
            assert_eq!(ent_sms::ovh::codage_pour(&r.sms), "7bit", "{}", n.code);
        }
        // Langues à alphabet latin : GSM-7 (translittération du gabarit), un segment.
        for l in Langue::TOUTES.into_iter().filter(|l| l.alphabet_latin()) {
            let r = rendre(
                &ABSENCE_CONSTATEE,
                Choix {
                    langue: l,
                    falc: false,
                },
                &valeurs(),
            )
            .unwrap();
            assert_eq!(
                r.sms_analyse.codage,
                Codage::Gsm7,
                "{} : {}",
                l.code(),
                r.sms
            );
            assert_eq!(r.sms_analyse.segments, 1, "{}", l.code());
        }
        // Autres alphabets : UCS-2, au plus deux segments (coût visible à l'aperçu, CN-72).
        for l in Langue::TOUTES.into_iter().filter(|l| !l.alphabet_latin()) {
            let r = rendre(
                &ABSENCE_CONSTATEE,
                Choix {
                    langue: l,
                    falc: false,
                },
                &valeurs(),
            )
            .unwrap();
            assert_eq!(r.sms_analyse.codage, Codage::Ucs2, "{}", l.code());
            assert!(
                r.sms_analyse.segments <= 2,
                "{} : {} segments",
                l.code(),
                r.sms_analyse.segments
            );
            assert_eq!(ent_sms::ovh::codage_pour(&r.sms), "8bit");
        }
        // Un prénom à caractères spéciaux n'est pas translittéré : il fait passer le SMS en UCS-2, c'est le prix.
        let v = Valeurs {
            prenom: Some("Çağla".into()),
            ..valeurs()
        };
        let r = rendre(&ABSENCE_CONSTATEE, Choix::FRANCAIS, &v).unwrap();
        assert!(r.sms.contains("Çağla"));
        assert_eq!(r.sms_analyse.codage, Codage::Ucs2);
    }

    #[test]
    fn empreinte_stable_et_sensible_au_texte() {
        let a = rendre(&ABSENCE_CONSTATEE, Choix::FRANCAIS, &valeurs()).unwrap();
        let b = rendre(&ABSENCE_CONSTATEE, Choix::FRANCAIS, &valeurs()).unwrap();
        assert_eq!(a.empreinte, b.empreinte);
        assert_eq!(a.empreinte.len(), 64);
        let c = rendre(
            &ABSENCE_CONSTATEE,
            Choix {
                langue: Langue::En,
                falc: false,
            },
            &valeurs(),
        )
        .unwrap();
        assert_ne!(a.empreinte, c.empreinte);
        assert_eq!(a.gabarit_version, 1);
    }

    #[test]
    fn lecture_de_la_preference_de_langue() {
        assert_eq!(Langue::depuis_code("fr"), Some(Langue::Fr));
        assert_eq!(Langue::depuis_code("PT-br"), Some(Langue::Pt));
        assert_eq!(Langue::depuis_code("zh-Hans"), Some(Langue::Zh));
        assert_eq!(Langue::depuis_code("uk_UA"), Some(Langue::Uk));
        assert_eq!(Langue::depuis_code("de"), None);
        assert_eq!(Langue::depuis_code(""), None);
        assert_eq!(Choix::depuis_preference(Some("xx"), false), Choix::FRANCAIS);
        assert_eq!(
            Choix::depuis_preference(None, true),
            Choix {
                langue: Langue::Fr,
                falc: true
            }
        );
        assert!(Langue::Ar.droite_a_gauche() && !Langue::Fr.droite_a_gauche());
    }
}
