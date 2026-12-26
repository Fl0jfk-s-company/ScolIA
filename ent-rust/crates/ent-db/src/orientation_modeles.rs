//! Modèles de campagne préremplis (repris des gabarits de la version en service) : destinations, questions et calendrier.
//! La campagne naît en brouillon : tout se modifie avant l'activation.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use ent_auth::Action;
use ent_types::orientation::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// (code, libellé, nature, interne)
type Dest = (&'static str, &'static str, &'static str, bool);
/// (destination, nature, libellé, minimum, maximum, choix)
type Question = (
    Option<&'static str>,
    &'static str,
    &'static str,
    i16,
    i16,
    &'static [&'static str],
);

struct Modele {
    code: &'static str,
    libelle: &'static str,
    mode: &'static str,
    destinations: &'static [Dest],
    questions: &'static [Question],
}

const MAINTIEN: Dest = (
    "maintien",
    "Maintien dans le niveau actuel (redoublement)",
    "maintien",
    true,
);
const AILLEURS: Dest = ("ailleurs", "Autre établissement", "autre", false);
const AUTRE: Dest = ("autre_parcours", "Autre parcours", "autre", false);
const PRECISER: Question = (
    Some("autre_parcours"),
    "texte",
    "Précisez l'autre parcours",
    1,
    1,
    &[],
);

const OPTIONS_6E: &[&str] = &[
    "LV1 anglais",
    "Option LV1 allemand",
    "LV2 allemand",
    "LV2 espagnol",
    "Latin",
    "LCE anglais",
    "EBEP",
];
const OPTIONS_5E: &[&str] = &[
    "LV1 anglais",
    "Option LV1 allemand",
    "LV2 allemand",
    "LV2 espagnol",
    "Latin",
    "LCE anglais",
    "EBEP",
    "OSE (sciences expérimentales)",
];
const OPTIONS_4E: &[&str] = &[
    "LV1 anglais",
    "Option LV1 allemand",
    "LV2 allemand",
    "LV2 espagnol",
    "Latin",
    "LCE anglais",
    "EBEP",
    "OSE (sciences expérimentales)",
    "ODP (découverte professionnelle)",
    "3e prépa-métiers",
];
const SPECIALITES: &[&str] = &[
    "Histoire-géographie, géopolitique et sciences politiques",
    "Humanités, littérature et philosophie",
    "Langues, littératures et cultures étrangères (anglais)",
    "Mathématiques",
    "Physique-chimie",
    "Sciences de la vie et de la Terre",
    "Sciences de l'ingénieur",
    "Sciences économiques et sociales",
    "Numérique et sciences informatiques",
    "Arts",
];
const OPTIONS_TLE: &[&str] = &[
    "Droit et grands enjeux du monde contemporain",
    "Mathématiques expertes",
    "Mathématiques complémentaires",
];
const FILIERES_SUP: &[&str] = &[
    "Université",
    "Classe préparatoire (CPGE)",
    "BTS ou BUT",
    "Autres écoles post-bac",
];

const APRES_6E: &[Dest] = &[
    ("cinquieme", "Passage en 5e", "niveau", true),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_5E: &[Dest] = &[
    ("quatrieme", "Passage en 4e", "niveau", true),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_4E: &[Dest] = &[
    ("troisieme", "Passage en 3e", "niveau", true),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_3E: &[Dest] = &[
    (
        "seconde_gt",
        "Seconde générale et technologique",
        "voie",
        true,
    ),
    ("seconde_pro", "Seconde professionnelle", "voie", false),
    ("cap", "1re année de CAP", "formation", false),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_2NDE: &[Dest] = &[
    ("premiere_generale", "1re générale", "voie", true),
    ("premiere_st2s", "1re ST2S", "serie", true),
    (
        "premiere_techno",
        "1re technologique (autre série)",
        "serie",
        false,
    ),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_1RE: &[Dest] = &[
    ("terminale_generale", "Terminale générale", "niveau", true),
    ("terminale_st2s", "Terminale ST2S", "serie", true),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_1RE_ST2S: &[Dest] = &[
    ("terminale_st2s", "Terminale ST2S", "serie", true),
    MAINTIEN,
    AILLEURS,
    AUTRE,
];
const APRES_TLE: &[Dest] = &[(
    "intentions_superieur",
    "Intentions d'inscription dans l'enseignement supérieur",
    "autre",
    false,
)];

const Q_6E: &[Question] = &[
    (None, "option", "Options et langues", 0, 7, OPTIONS_6E),
    PRECISER,
];
const Q_5E: &[Question] = &[
    (None, "option", "Options et langues", 0, 8, OPTIONS_5E),
    PRECISER,
];
const Q_4E: &[Question] = &[
    (None, "option", "Options et langues", 0, 10, OPTIONS_4E),
    PRECISER,
];
const Q_2NDE: &[Question] = &[
    (
        Some("premiere_generale"),
        "specialite",
        "Trois enseignements de spécialité",
        3,
        3,
        SPECIALITES,
    ),
    PRECISER,
];
const Q_1RE: &[Question] = &[
    (
        Some("terminale_generale"),
        "specialite",
        "Deux spécialités conservées en terminale",
        2,
        2,
        SPECIALITES,
    ),
    (
        Some("terminale_generale"),
        "option",
        "Option de terminale (une seule)",
        0,
        1,
        OPTIONS_TLE,
    ),
    PRECISER,
];
const Q_1RE_ST2S: &[Question] = &[PRECISER];
const Q_TLE: &[Question] = &[
    (None, "option", "Filières envisagées", 0, 4, FILIERES_SUP),
    (
        None,
        "texte",
        "Précisions (formations, établissements visés)",
        0,
        1,
        &[],
    ),
];

const MODELES: &[Modele] = &[
    Modele {
        code: "college_6e",
        libelle: "Collège, après la 6e",
        mode: "conseil_dabord",
        destinations: APRES_6E,
        questions: Q_6E,
    },
    Modele {
        code: "college_5e",
        libelle: "Collège, après la 5e",
        mode: "conseil_dabord",
        destinations: APRES_5E,
        questions: Q_5E,
    },
    Modele {
        code: "college_4e",
        libelle: "Collège, après la 4e",
        mode: "conseil_dabord",
        destinations: APRES_4E,
        questions: Q_4E,
    },
    Modele {
        code: "college_3e",
        libelle: "Collège, après la 3e",
        mode: "conseil_dabord",
        destinations: APRES_3E,
        questions: Q_6E,
    },
    Modele {
        code: "college_trimestriel",
        libelle: "Collège, modèle général",
        mode: "conseil_dabord",
        destinations: APRES_5E,
        questions: Q_5E,
    },
    Modele {
        code: "lycee_2nde",
        libelle: "Lycée, après la 2de",
        mode: "famille_dabord",
        destinations: APRES_2NDE,
        questions: Q_2NDE,
    },
    Modele {
        code: "lycee_1ere_gen",
        libelle: "Lycée, après la 1re générale",
        mode: "famille_dabord",
        destinations: APRES_1RE,
        questions: Q_1RE,
    },
    Modele {
        code: "lycee_1ere_st2s",
        libelle: "Lycée, après la 1re ST2S",
        mode: "famille_dabord",
        destinations: APRES_1RE_ST2S,
        questions: Q_1RE_ST2S,
    },
    Modele {
        code: "lycee_semestriel",
        libelle: "Lycée, modèle général",
        mode: "famille_dabord",
        destinations: APRES_2NDE,
        questions: Q_2NDE,
    },
    Modele {
        code: "terminale",
        libelle: "Terminale, intentions après le bac",
        mode: "famille_dabord",
        destinations: APRES_TLE,
        questions: Q_TLE,
    },
];

/// (nature, ouverture, fermeture) en (mois, jour) de l'année civile qui suit la rentrée.
type Periode = (&'static str, (u32, u32), (u32, u32));
const CALENDRIER_CONSEIL: &[Periode] = &[
    ("avis_provisoire", (3, 1), (3, 31)),
    ("proposition", (5, 20), (6, 1)),
    ("demande_definitive", (6, 2), (6, 12)),
    ("decision", (6, 13), (6, 25)),
    ("appel", (6, 26), (7, 5)),
];
const CALENDRIER_FAMILLE: &[Periode] = &[
    ("demande_provisoire", (1, 5), (1, 31)),
    ("avis_provisoire", (2, 1), (2, 25)),
    ("demande_definitive", (4, 1), (5, 15)),
    ("proposition", (5, 20), (6, 10)),
    ("decision", (6, 11), (6, 25)),
    ("appel", (6, 26), (7, 5)),
];

fn instant(annee: i32, (mois, jour): (u32, u32), heure: u32) -> Result<DateTime<Utc>, EntDbError> {
    NaiveDate::from_ymd_opt(annee, mois, jour)
        .and_then(|d| d.and_hms_opt(heure, 0, 0))
        .map(|d| Utc.from_utc_datetime(&d))
        .ok_or_else(|| refus("date de modèle invalide"))
}

impl PgEnt {
    pub fn orientation_modeles(&self) -> Vec<ModeleCampagneDto> {
        MODELES
            .iter()
            .map(|m| ModeleCampagneDto {
                code: m.code.into(),
                libelle: m.libelle.into(),
            })
            .collect()
    }

    /// Crée la campagne en brouillon d'après un modèle. Les destinations de même code déjà présentes sont reprises.
    pub async fn orientation_campagne_depuis_modele_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: &ModeleSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::OrientationCampagnesGerer)
            .await?;
        let m = MODELES
            .iter()
            .find(|m| m.code == s.modele)
            .ok_or_else(|| refus("modèle inconnu"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let debut: NaiveDate = sqlx::query_scalar(
            "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("année scolaire inconnue"))?;
        let existantes: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT code, id FROM orn_destination WHERE etablissement_id = $1 AND archive_le IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let mut ids: Vec<(&str, Uuid)> = Vec::new();
        for (ordre, (code, libelle, nature, interne)) in m.destinations.iter().enumerate() {
            let id = match existantes.iter().find(|e| e.0 == *code) {
                Some(e) => e.1,
                None => {
                    self.creer_destination_a(
                        etab,
                        acteur,
                        role,
                        &DestinationSaisieDto {
                            code: (*code).into(),
                            libelle: (*libelle).into(),
                            nature: (*nature).into(),
                            interne: *interne,
                            niveau_cible_id: None,
                            ordre: ordre as i16,
                        },
                        maintenant,
                    )
                    .await?
                    .id
                }
            };
            ids.push((code, id));
        }
        let calendrier = if m.mode == "conseil_dabord" {
            CALENDRIER_CONSEIL
        } else {
            CALENDRIER_FAMILLE
        };
        let an = debut.year() + 1;
        let etapes = calendrier
            .iter()
            .map(|(nature, o, f)| {
                Ok(EtapeSaisieDto {
                    nature: (*nature).into(),
                    ouvre_le: instant(an, *o, 6)?,
                    ferme_le: instant(an, *f, 21)?,
                })
            })
            .collect::<Result<Vec<_>, EntDbError>>()?;
        let libelle = s
            .libelle
            .clone()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| m.libelle.to_string());
        let campagne = self
            .creer_campagne_a(
                etab,
                acteur,
                role,
                &CampagneSaisieDto {
                    annee_id: s.annee_id,
                    niveau_id: s.niveau_id,
                    libelle,
                    gabarit_code: m.code.into(),
                    mode: m.mode.into(),
                    destinations: ids
                        .iter()
                        .enumerate()
                        .map(|(i, (_, id))| CampagneDestinationDto {
                            destination_id: *id,
                            par_defaut: i == 0,
                        })
                        .collect(),
                    etapes,
                },
                maintenant,
            )
            .await?;
        // Une question refusée ne laisse pas un brouillon incomplet derrière elle.
        let questions = async {
            for (destination, nature, libelle, min, max, choix) in m.questions {
                let destination_id =
                    destination.and_then(|c| ids.iter().find(|i| i.0 == c).map(|i| i.1));
                self.orientation_question_creer_for_actor(
                    etab,
                    acteur,
                    role,
                    campagne.id,
                    QuestionSaisieDto {
                        destination_id,
                        nature: (*nature).into(),
                        libelle: (*libelle).into(),
                        min_choix: *min,
                        max_choix: *max,
                        choix: choix.iter().map(|c| c.to_string()).collect(),
                    },
                )
                .await?;
            }
            Ok::<(), EntDbError>(())
        };
        if let Err(e) = questions.await {
            self.abandonner_campagne_a(etab, acteur, role, campagne.id, maintenant)
                .await?;
            return Err(e);
        }
        Ok(campagne)
    }
}
