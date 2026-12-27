//! **Conformité, palier G9** (socle 27) : questionnaire pré-rempli, AIPD assistée, revue annuelle et rapport
//! annuel de conformité. Réf. : `27_RGPD_ARCHIVES.md` §8.9, §14.1 (RGP-116, RGP-117), §14.7 (RGP-200, RGP-205 à
//! RGP-209), §14.9 (RGP-237, RGP-239), §17.1. Migration 715.
//!
//! * **Questionnaire** (RGP-200) : ScolIA ne demande que ce qu'il ignore. Ce qu'il sait (profil quand la
//!   gouvernance est posée, DPO, module santé) est **recalculé** à chaque lecture, jamais copié en base ; une
//!   réponse saisie pour une question déjà connue est refusée. La reprise se fait à la première étape qui a une
//!   question obligatoire sans réponse.
//! * **AIPD assistée** (RGP-207 à RGP-209) : les neuf critères des lignes directrices du CEPD (reprises par la
//!   CNIL), chacun **déduit** des faits ou **déclaré** au questionnaire. L'AIPD est **requise** dès deux critères
//!   remplis (règle de la CNIL). Une version validée est figée (base) ; quand les critères recalculés diffèrent
//!   de ceux de la version en vigueur, elle passe « à revoir » (RGP-209, R-RG26).
//! * **Revue annuelle** (RGP-237) : quatre points (habilitations, règles de conservation, sous-traitants, AIPD),
//!   chacun « revu sans suite » ou « suite à donner » (avec un commentaire), une fois par année scolaire.
//! * **Rapport annuel** (RGP-239) : des chiffres, **aucun nom**, pour le conseil d'administration ou l'OGEC.
//!
//! ScolIA ne dit jamais « conforme » (R-RG9) : les textes décrivent un état du paramétrage.

use crate::gouvernance_rgpd::{Gravite, PointOuvert};
use crate::registre_rgpd::{soustraitants_plateforme, VueRegistre};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

/// Nombre de critères remplis à partir duquel l'AIPD est requise (CNIL : « au moins deux critères »).
pub const SEUIL_CRITERES_AIPD: usize = 2;

// ---------------------------------------------------------------------------------------------
// Questionnaire (RGP-200, RGP-205, RGP-206)
// ---------------------------------------------------------------------------------------------

/// Étapes du questionnaire, dans l'ordre (reprise de NX27-01, sans l'étape « outils » que porte G2).
pub const ETAPES: &[(&str, &str)] = &[
    ("profil", "Profil et gouvernance"),
    ("traitements_sensibles", "Traitements sensibles"),
    ("analyse_impact", "Éléments de l'analyse d'impact"),
    ("mesures", "Mesures en place dans l'établissement"),
    ("synthese", "Synthèse"),
];

/// Nature de la valeur attendue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeQuestion {
    OuiNon,
    Texte,
    Nombre,
}

/// Une question du catalogue.
#[derive(Clone, Copy, Debug)]
pub struct Question {
    pub code: &'static str,
    pub etape: &'static str,
    pub libelle: &'static str,
    pub type_question: TypeQuestion,
    pub obligatoire: bool,
}

const fn q(
    code: &'static str,
    etape: &'static str,
    libelle: &'static str,
    type_question: TypeQuestion,
    obligatoire: bool,
) -> Question {
    Question {
        code,
        etape,
        libelle,
        type_question,
        obligatoire,
    }
}

use TypeQuestion::{Nombre, OuiNon, Texte};

/// Catalogue des questions. `dpo_designe` est **toujours connu** de ScolIA (G1), `profil_etablissement` l'est
/// quand la gouvernance est posée (il ne se saisit jamais ici) ; `sante` l'est quand le module santé est actif ;
/// les autres sont déclarées.
pub const QUESTIONS: &[Question] = &[
    q("profil_etablissement", "profil", "Statut de l'établissement", Texte, true),
    q("dpo_designe", "profil", "Un délégué à la protection des données est-il désigné ?", OuiNon, true),
    q("nombre_personnels", "profil", "Combien de personnels utilisent l'ENT (ordre de grandeur) ?", Nombre, false),
    q("photos_videos", "traitements_sensibles", "Des photos ou vidéos d'élèves sont-elles prises (sorties, spectacles, trombinoscope) ?", OuiNon, true),
    q("publications_en_ligne", "traitements_sensibles", "Des contenus montrant des élèves sont-ils publiés en ligne (site, réseaux) ?", OuiNon, true),
    q("sante", "traitements_sensibles", "Des données de santé sont-elles traitées (infirmerie, PAI, allergies) ?", OuiNon, true),
    q("videosurveillance", "traitements_sensibles", "L'établissement a-t-il une vidéosurveillance ?", OuiNon, true),
    q("biometrie", "traitements_sensibles", "Un dispositif biométrique est-il utilisé (cantine, accès) ?", OuiNon, true),
    q("outils_ia", "traitements_sensibles", "Des outils d'intelligence artificielle sont-ils utilisés avec des données d'élèves, hors ScolIA ?", OuiNon, true),
    q("grande_echelle", "analyse_impact", "Le traitement porte-t-il sur un grand nombre de personnes (au-delà de l'établissement : réseau, cité scolaire, plusieurs sites) ?", OuiNon, true),
    q("croisement_donnees", "analyse_impact", "Des données de l'ENT sont-elles croisées avec d'autres fichiers (mairie, transport, logiciel tiers) ?", OuiNon, true),
    q("charte_informatique", "mesures", "Une charte informatique est-elle signée par les utilisateurs ?", OuiNon, true),
    q("sensibilisation_personnels", "mesures", "Les personnels ont-ils été sensibilisés à la protection des données depuis moins de deux ans ?", OuiNon, true),
    q("controle_acces_locaux", "mesures", "Les locaux qui abritent des dossiers papier sont-ils fermés à clé ?", OuiNon, true),
    q("postes_verrouilles", "mesures", "Les postes de travail se verrouillent-ils automatiquement ?", OuiNon, true),
    q("mesures_complementaires", "mesures", "Autres mesures en place (texte libre)", Texte, false),
];

/// Valeur saisie pour une question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", content = "valeur", rename_all = "snake_case")]
pub enum ValeurReponse {
    Code(String),
    Texte(String),
    Nombre(i32),
}

/// Une question telle que l'établissement la voit.
#[derive(Clone, Debug, Serialize)]
pub struct QuestionVue {
    pub code: &'static str,
    pub etape: &'static str,
    pub libelle: &'static str,
    pub type_question: TypeQuestion,
    pub obligatoire: bool,
    /// `connu` (ScolIA le sait : non demandé), `repondu` ou `a_repondre`.
    pub statut: &'static str,
    pub valeur: Option<ValeurReponse>,
    pub repondu_le: Option<DateTime<Utc>>,
}

/// Le questionnaire, avec l'étape où reprendre.
#[derive(Clone, Debug, Serialize)]
pub struct Questionnaire {
    pub questions: Vec<QuestionVue>,
    /// Première étape qui a une question obligatoire sans réponse ; `synthese` quand tout est rempli.
    pub etape_courante: &'static str,
    pub nb_connues: usize,
    pub nb_a_repondre: usize,
}

/// Ce que ScolIA sait déjà, recalculé (jamais copié en base). Le profil n'est « connu » que si la gouvernance
/// de l'établissement est posée : sinon `lire_gouvernance` rend une **valeur par défaut**, qu'on ne présente pas
/// comme un fait (RGP-200) ; la question reste alors « à répondre », à renseigner dans la gouvernance.
fn connues(
    vue: &VueRegistre,
    gouvernance_posee: bool,
    module_sante: bool,
) -> BTreeMap<&'static str, ValeurReponse> {
    let mut m = BTreeMap::new();
    if gouvernance_posee {
        m.insert(
            "profil_etablissement",
            ValeurReponse::Texte(vue.politique.profil.clone()),
        );
    }
    m.insert(
        "dpo_designe",
        ValeurReponse::Code(
            if vue.politique.dpo_nomme {
                "oui"
            } else {
                "non"
            }
            .into(),
        ),
    );
    if module_sante {
        m.insert("sante", ValeurReponse::Code("oui".into()));
    }
    m
}

async fn reponses_de(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<BTreeMap<String, (ValeurReponse, DateTime<Utc>)>, EntDbError> {
    let rows = sqlx::query(
        "SELECT question_code, valeur_code, valeur_texte, valeur_nombre, repondu_le
           FROM rgp_questionnaire_reponse WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut m = BTreeMap::new();
    for r in rows {
        let v = if let Some(code) = r.get::<Option<String>, _>("valeur_code") {
            ValeurReponse::Code(code)
        } else if let Some(t) = r.get::<Option<String>, _>("valeur_texte") {
            ValeurReponse::Texte(t)
        } else {
            ValeurReponse::Nombre(r.get::<Option<i32>, _>("valeur_nombre").unwrap_or(0))
        };
        m.insert(r.get("question_code"), (v, r.get("repondu_le")));
    }
    Ok(m)
}

fn assembler_questionnaire(
    connu: &BTreeMap<&'static str, ValeurReponse>,
    reponses: &BTreeMap<String, (ValeurReponse, DateTime<Utc>)>,
) -> Questionnaire {
    let mut questions = Vec::with_capacity(QUESTIONS.len());
    for qu in QUESTIONS {
        let (statut, valeur, le) = if let Some(v) = connu.get(qu.code) {
            ("connu", Some(v.clone()), None)
        } else if let Some((v, le)) = reponses.get(qu.code) {
            ("repondu", Some(v.clone()), Some(*le))
        } else {
            ("a_repondre", None, None)
        };
        questions.push(QuestionVue {
            code: qu.code,
            etape: qu.etape,
            libelle: qu.libelle,
            type_question: qu.type_question,
            obligatoire: qu.obligatoire,
            statut,
            valeur,
            repondu_le: le,
        });
    }
    let manque = |etape: &str| {
        questions
            .iter()
            .any(|x| x.etape == etape && x.obligatoire && x.statut == "a_repondre")
    };
    let etape_courante = ETAPES
        .iter()
        .map(|(e, _)| *e)
        .find(|e| manque(e))
        .unwrap_or("synthese");
    let nb_connues = questions.iter().filter(|x| x.statut == "connu").count();
    let nb_a_repondre = questions
        .iter()
        .filter(|x| x.obligatoire && x.statut == "a_repondre")
        .count();
    Questionnaire {
        questions,
        etape_courante,
        nb_connues,
        nb_a_repondre,
    }
}

/// Valide une valeur au regard du type de la question (fonction pure).
pub fn valider_valeur(qu: &Question, v: &ValeurReponse) -> Result<ValeurReponse, EntDbError> {
    match (qu.type_question, v) {
        (OuiNon, ValeurReponse::Code(c)) if c == "oui" || c == "non" => Ok(v.clone()),
        (OuiNon, _) => Err(invalide("réponse attendue : oui ou non")),
        (Texte, ValeurReponse::Texte(t)) => {
            let t = t.trim();
            if t.is_empty()
                || t.chars().count() > 2000
                || t.chars().any(|c| c.is_control() && c != '\n')
            {
                Err(invalide("texte vide, trop long ou invalide"))
            } else {
                Ok(ValeurReponse::Texte(t.to_string()))
            }
        }
        (Texte, _) => Err(invalide("réponse attendue : un texte")),
        (Nombre, ValeurReponse::Nombre(n)) if (0..=1_000_000).contains(n) => Ok(v.clone()),
        (Nombre, _) => Err(invalide(
            "réponse attendue : un nombre entre 0 et 1 000 000",
        )),
    }
}

impl PgEnt {
    /// Contexte commun : registre, politique, module santé, réponses. Sans contrôle de droit.
    async fn contexte_g9(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
    ) -> Result<ContexteG9, EntDbError> {
        let vue = self.vue_registre_tx(c, etab).await?;
        let module_sante = self.module_sante_actif(etab).await?;
        let reponses = reponses_de(c, etab).await?;
        let gouvernance_posee: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM rgp_gouvernance WHERE etablissement_id = $1)",
        )
        .bind(etab)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        let connu = connues(&vue, gouvernance_posee, module_sante);
        let questionnaire = assembler_questionnaire(&connu, &reponses);
        Ok(ContexteG9 {
            module_sante,
            questionnaire,
        })
    }

    /// Le questionnaire pré-rempli et l'étape où reprendre (RGP-200). Droit `conformite.lire`.
    pub async fn questionnaire_conformite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Questionnaire, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        Ok(self.contexte_g9(&mut tx, etab).await?.questionnaire)
    }

    /// Répond à une question (RGP-205, RGP-206). Droit `conformite.gerer`. Refuse une question inconnue, une
    /// valeur du mauvais type et une question **déjà connue** de ScolIA (on ne la redemande pas : la corriger
    /// à sa source). `None` efface une réponse facultative ou obligatoire (elle redevient « à répondre »).
    pub async fn repondre_question(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        valeur: Option<ValeurReponse>,
    ) -> Result<Questionnaire, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteGerer)
            .await?;
        let qu = QUESTIONS
            .iter()
            .find(|x| x.code == code)
            .ok_or(invalide("question inconnue"))?;
        // Le statut de l'établissement a sa source dans la gouvernance (G1), même tant qu'il n'y est pas posé.
        if code == "profil_etablissement" {
            return Err(EntDbError::ConflitDossier(
                "le statut de l'établissement se renseigne dans la gouvernance, pas au questionnaire",
            ));
        }
        let valeur = valeur.map(|v| valider_valeur(qu, &v)).transpose()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ctx = self.contexte_g9(&mut tx, etab).await?;
        if ctx
            .questionnaire
            .questions
            .iter()
            .any(|x| x.code == code && x.statut == "connu")
        {
            return Err(EntDbError::ConflitDossier(
                "ScolIA connaît déjà cette réponse : la corriger à sa source (gouvernance, modules)",
            ));
        }
        match valeur {
            None => {
                sqlx::query(
                    "DELETE FROM rgp_questionnaire_reponse WHERE etablissement_id = $1 AND question_code = $2",
                )
                .bind(etab)
                .bind(code)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            Some(v) => {
                let (c, t, n) = match v {
                    ValeurReponse::Code(c) => (Some(c), None, None),
                    ValeurReponse::Texte(t) => (None, Some(t), None),
                    ValeurReponse::Nombre(n) => (None, None, Some(n)),
                };
                sqlx::query(
                    "INSERT INTO rgp_questionnaire_reponse
                        (id, etablissement_id, question_code, valeur_code, valeur_texte, valeur_nombre, repondu_par_compte_id)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)
                     ON CONFLICT (etablissement_id, question_code) DO UPDATE
                        SET valeur_code = EXCLUDED.valeur_code, valeur_texte = EXCLUDED.valeur_texte,
                            valeur_nombre = EXCLUDED.valeur_nombre,
                            repondu_par_compte_id = EXCLUDED.repondu_par_compte_id, repondu_le = now()",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(code)
                .bind(c)
                .bind(t)
                .bind(n)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        let q = self.contexte_g9(&mut tx, etab).await?.questionnaire;
        tx.commit().await?;
        Ok(q)
    }
}

struct ContexteG9 {
    module_sante: bool,
    questionnaire: Questionnaire,
}

// ---------------------------------------------------------------------------------------------
// Critères de l'AIPD (fonction pure)
// ---------------------------------------------------------------------------------------------

/// Les neuf critères (lignes directrices WP248 du CEPD, reprises par la CNIL).
pub const CRITERES: &[(&str, &str)] = &[
    ("evaluation_notation", "Évaluation ou notation de personnes"),
    (
        "decision_automatisee",
        "Décision automatisée avec effet juridique ou similaire",
    ),
    ("surveillance_systematique", "Surveillance systématique"),
    (
        "donnees_sensibles",
        "Données sensibles ou hautement personnelles",
    ),
    ("grande_echelle", "Traitement à grande échelle"),
    ("croisement_donnees", "Croisement ou combinaison de données"),
    (
        "personnes_vulnerables",
        "Personnes vulnérables (élèves mineurs)",
    ),
    (
        "technologie_innovante",
        "Usage innovant ou nouvelle technologie (IA, biométrie)",
    ),
    (
        "obstacle_droit",
        "Traitement qui empêche d'exercer un droit ou de bénéficier d'un service",
    ),
];

/// Un critère évalué.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CritereEvalue {
    pub code: &'static str,
    pub libelle: &'static str,
    pub rempli: bool,
    /// `deduit` (des faits), `declare` (au questionnaire) ou `a_declarer` (question sans réponse).
    pub source: &'static str,
    /// D'où vient le constat (code de la question ou du fait), sans donnée personnelle.
    pub motif: &'static str,
}

fn oui(q: &Questionnaire, code: &str) -> Option<bool> {
    q.questions
        .iter()
        .find(|x| x.code == code)
        .and_then(|x| match &x.valeur {
            Some(ValeurReponse::Code(c)) => Some(c == "oui"),
            _ => None,
        })
}

/// Évalue les neuf critères à partir des faits et du questionnaire (fonction pure).
///
/// * `evaluation_notation`, `personnes_vulnerables` : **toujours remplis** (ScolIA tient des évaluations
///   d'élèves, en majorité mineurs) — déduits.
/// * `decision_automatisee`, `obstacle_droit` : **jamais remplis** du fait de ScolIA (aucune décision
///   automatique, §10.2 ; aucun service refusé par le traitement) — déduits.
/// * `donnees_sensibles` : module santé actif, ou santé / biométrie déclarée.
/// * `surveillance_systematique` : vidéosurveillance déclarée.
/// * `technologie_innovante` : biométrie ou outils d'IA déclarés.
/// * `grande_echelle`, `croisement_donnees` : déclarés.
pub fn evaluer_criteres(q: &Questionnaire, module_sante: bool) -> Vec<CritereEvalue> {
    let lib = |code: &str| {
        CRITERES
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, l)| *l)
            .unwrap_or("")
    };
    // Combine des questions déclarées : rempli si une est « oui » ; à déclarer si une manque et aucune n'est « oui ».
    let declare = |code: &'static str, questions: &[&'static str]| -> CritereEvalue {
        let valeurs: Vec<(&'static str, Option<bool>)> =
            questions.iter().map(|qc| (*qc, oui(q, qc))).collect();
        if let Some((qc, _)) = valeurs.iter().find(|(_, v)| *v == Some(true)) {
            CritereEvalue {
                code,
                libelle: lib(code),
                rempli: true,
                source: "declare",
                motif: qc,
            }
        } else if let Some((qc, _)) = valeurs.iter().find(|(_, v)| v.is_none()) {
            CritereEvalue {
                code,
                libelle: lib(code),
                rempli: false,
                source: "a_declarer",
                motif: qc,
            }
        } else {
            CritereEvalue {
                code,
                libelle: lib(code),
                rempli: false,
                source: "declare",
                motif: questions[0],
            }
        }
    };
    let deduit = |code: &'static str, rempli: bool, motif: &'static str| CritereEvalue {
        code,
        libelle: lib(code),
        rempli,
        source: "deduit",
        motif,
    };
    vec![
        deduit("evaluation_notation", true, "evaluations_bulletins"),
        deduit("decision_automatisee", false, "aucune_decision_automatique"),
        declare("surveillance_systematique", &["videosurveillance"]),
        if module_sante {
            deduit("donnees_sensibles", true, "module_sante_actif")
        } else {
            declare("donnees_sensibles", &["sante", "biometrie"])
        },
        declare("grande_echelle", &["grande_echelle"]),
        declare("croisement_donnees", &["croisement_donnees"]),
        deduit("personnes_vulnerables", true, "eleves_mineurs"),
        declare("technologie_innovante", &["biometrie", "outils_ia"]),
        deduit("obstacle_droit", false, "aucun_service_refuse"),
    ]
}

/// Empreinte des critères et des fiches concernées : « rempli » et la liste des fiches, jamais la source (une
/// précision de source ne rouvre pas l'AIPD ; une fiche nouvellement concernée, si : R-RG26). Les fiches sont une
/// fonction pure des critères remplis et du module santé : activer le module santé alors que la santé était déjà
/// déclarée change l'empreinte (la fiche `sante` devient concernée).
pub fn empreinte_criteres(c: &[CritereEvalue], concernes: &[&str]) -> String {
    let mut lignes: Vec<String> = c
        .iter()
        .map(|x| format!("{}={}", x.code, x.rempli))
        .chain(concernes.iter().map(|f| format!("fiche={f}")))
        .collect();
    lignes.sort();
    let mut h = Sha256::new();
    for l in lignes {
        h.update(l.as_bytes());
        h.update(b"\n");
    }
    format!("{:x}", h.finalize())
}

/// Fiches du registre concernées par l'AIPD (RGP-116) : celles qui portent un critère propre, et la santé quand
/// le module est actif. Fonction pure sur les codes des traitements de base.
pub fn traitements_concernes(criteres: &[CritereEvalue], module_sante: bool) -> Vec<&'static str> {
    let rempli = |c: &str| criteres.iter().any(|x| x.code == c && x.rempli);
    let mut v = vec![
        "evaluations_bulletins",
        "discipline",
        "vie_scolaire_assiduite",
    ];
    if module_sante {
        v.push("sante");
    }
    if rempli("technologie_innovante") || rempli("croisement_donnees") {
        v.push("scolarite_dossier");
    }
    if rempli("surveillance_systematique") {
        v.push("comptes_securite");
    }
    v.sort_unstable();
    v.dedup();
    v
}

// ---------------------------------------------------------------------------------------------
// AIPD (RGP-116, RGP-117, RGP-207 à RGP-209)
// ---------------------------------------------------------------------------------------------

/// Une version d'AIPD.
#[derive(Clone, Debug, Serialize)]
pub struct VersionAipd {
    pub id: Uuid,
    pub version: i32,
    /// `brouillon`, `validee`, `a_revoir` ou `remplacee`.
    pub etat: String,
    pub criteres: Vec<(String, bool, String)>,
    /// Codes des fiches du registre liées.
    pub traitements: Vec<String>,
    pub mesures_locales: Option<String>,
    pub valide_le: Option<DateTime<Utc>>,
    pub a_revoir_motif: Option<String>,
    /// Les critères de cette version sont-ils ceux d'aujourd'hui ?
    pub a_jour: bool,
}

/// État de l'AIPD de l'établissement.
#[derive(Clone, Debug, Serialize)]
pub struct EtatAipd {
    pub criteres: Vec<CritereEvalue>,
    pub nb_remplis: usize,
    /// Au moins deux critères remplis. Tant qu'un critère reste à déclarer, `requise` vaut ce qu'on sait déjà.
    pub requise: bool,
    pub a_declarer: Vec<&'static str>,
    /// RGP-116 : fiches qui exigent l'AIPD (codes des traitements de base).
    pub traitements_concernes: Vec<&'static str>,
    pub brouillon: Option<VersionAipd>,
    pub en_vigueur: Option<VersionAipd>,
    /// Mesures de la plateforme, pré-remplies (§8.9).
    pub mesures_plateforme: Vec<&'static str>,
    pub texte: String,
}

async fn version_aipd(
    c: &mut PgConnection,
    etab: Uuid,
    filtre: &str,
    empreinte_courante: &str,
) -> Result<Option<VersionAipd>, EntDbError> {
    let r = sqlx::query(&format!(
        "SELECT id, version, etat, empreinte_criteres, mesures_locales, valide_le, a_revoir_motif
           FROM rgp_aipd WHERE etablissement_id = $1 AND {filtre} ORDER BY version DESC LIMIT 1"
    ))
    .bind(etab)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(r) = r else { return Ok(None) };
    let id: Uuid = r.get("id");
    let criteres = sqlx::query(
        "SELECT critere_code, rempli, source FROM rgp_aipd_critere
          WHERE etablissement_id = $1 AND aipd_id = $2 ORDER BY critere_code",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .iter()
    .map(|x| (x.get("critere_code"), x.get("rempli"), x.get("source")))
    .collect();
    let traitements: Vec<String> = sqlx::query_scalar(
        "SELECT t.code FROM rgp_aipd_traitement l
           JOIN rgp_traitement t ON t.etablissement_id = l.etablissement_id AND t.id = l.traitement_id
          WHERE l.etablissement_id = $1 AND l.aipd_id = $2 ORDER BY t.code",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let empreinte: String = r.get("empreinte_criteres");
    Ok(Some(VersionAipd {
        id,
        version: r.get("version"),
        etat: r.get("etat"),
        criteres,
        traitements,
        mesures_locales: r.get("mesures_locales"),
        valide_le: r.get("valide_le"),
        a_revoir_motif: r.get("a_revoir_motif"),
        a_jour: empreinte == empreinte_courante,
    }))
}

fn texte_aipd(e: &EtatAipd) -> String {
    let vigueur = match &e.en_vigueur {
        Some(v) if v.etat == "validee" && v.a_jour => {
            format!("La version {} est validée et à jour.", v.version)
        }
        Some(v) => format!(
            "La version {} validée est à revoir : les critères ont changé depuis sa validation.",
            v.version
        ),
        None => "Aucune version n'est validée.".to_string(),
    };
    let besoin = if e.requise {
        format!(
            "{} critère(s) rempli(s) sur {} : l'analyse d'impact est requise.",
            e.nb_remplis,
            CRITERES.len()
        )
    } else if e.a_declarer.is_empty() {
        format!(
            "{} critère(s) rempli(s) : l'analyse d'impact n'est pas requise d'après la règle des deux critères ; le DPO peut en décider autrement.",
            e.nb_remplis
        )
    } else {
        format!(
            "{} critère(s) rempli(s) pour l'instant ; {} question(s) restent à renseigner.",
            e.nb_remplis,
            e.a_declarer.len()
        )
    };
    format!("{besoin} {vigueur}")
}

impl PgEnt {
    async fn etat_aipd_tx(&self, c: &mut PgConnection, etab: Uuid) -> Result<EtatAipd, EntDbError> {
        let ctx = self.contexte_g9(c, etab).await?;
        let criteres = evaluer_criteres(&ctx.questionnaire, ctx.module_sante);
        // Les fiches concernées entrent dans l'empreinte : calculées avant elle.
        let traitements = traitements_concernes(&criteres, ctx.module_sante);
        let empreinte = empreinte_criteres(&criteres, &traitements);
        let nb_remplis = criteres.iter().filter(|x| x.rempli).count();
        let mut a_declarer: Vec<&'static str> = criteres
            .iter()
            .filter(|x| x.source == "a_declarer")
            .map(|x| x.motif)
            .collect();
        a_declarer.sort_unstable();
        a_declarer.dedup();
        let brouillon = version_aipd(c, etab, "etat = 'brouillon'", &empreinte).await?;
        let en_vigueur =
            version_aipd(c, etab, "etat IN ('validee', 'a_revoir')", &empreinte).await?;
        let mut e = EtatAipd {
            requise: nb_remplis >= SEUIL_CRITERES_AIPD,
            criteres,
            nb_remplis,
            a_declarer,
            traitements_concernes: traitements,
            brouillon,
            en_vigueur,
            mesures_plateforme: crate::registre_rgpd::MESURES_SECURITE.to_vec(),
            texte: String::new(),
        };
        e.texte = texte_aipd(&e);
        Ok(e)
    }

    /// L'AIPD de l'établissement : critères déduits et déclarés, fiches concernées (RGP-116), brouillon et version
    /// en vigueur. Droit `conformite.lire`.
    pub async fn etat_aipd(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EtatAipd, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        self.etat_aipd_tx(&mut tx, etab).await
    }

    /// Rédige l'AIPD assistée (RGP-207) : crée le brouillon, ou le **recalcule** s'il existe (critères du jour,
    /// mesures locales). Droit `conformite.gerer`. Refuse tant qu'une question qui fonde un critère est sans
    /// réponse. `mesures_locales = None` **garde** les mesures déjà rédigées, un texte vide les efface. À chaque rédaction, le brouillon
    /// est lié aux fiches concernées **initialisées** du registre (une fiche déjà liée le reste).
    pub async fn rediger_aipd(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mesures_locales: Option<&str>,
    ) -> Result<EtatAipd, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteGerer)
            .await?;
        // Un texte vide efface les mesures ; `None` les garde.
        let effacer = mesures_locales.is_some_and(|m| m.trim().is_empty());
        let mesures = mesures_locales.map(str::trim).filter(|m| !m.is_empty());
        if mesures.is_some_and(|m| {
            m.chars().count() > 4000 || m.chars().any(|c| c.is_control() && c != '\n')
        }) {
            return Err(invalide("mesures locales trop longues ou invalides"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        if !e.a_declarer.is_empty() {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "questions à renseigner avant de rédiger l'analyse d'impact : {}",
                e.a_declarer.join(", ")
            )));
        }
        let empreinte = empreinte_criteres(&e.criteres, &e.traitements_concernes);
        let id = match &e.brouillon {
            Some(b) => {
                sqlx::query(
                    "UPDATE rgp_aipd SET empreinte_criteres = $3, mesures_locales = CASE WHEN $5 THEN NULL ELSE COALESCE($4, mesures_locales) END,
                            modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(b.id)
                .bind(&empreinte)
                .bind(mesures)
                .bind(effacer)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "DELETE FROM rgp_aipd_critere WHERE etablissement_id = $1 AND aipd_id = $2",
                )
                .bind(etab)
                .bind(b.id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                b.id
            }
            None => {
                let id = Uuid::new_v4();
                let version: i32 = sqlx::query_scalar(
                    "SELECT COALESCE(max(version), 0) + 1 FROM rgp_aipd WHERE etablissement_id = $1",
                )
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "INSERT INTO rgp_aipd (id, etablissement_id, version, empreinte_criteres, mesures_locales, redige_par_compte_id)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(id)
                .bind(etab)
                .bind(version)
                .bind(&empreinte)
                .bind(mesures)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        // Création comme recalcul : le brouillon couvre les fiches concernées du jour (RGP-116, RGP-117).
        let concernes: Vec<String> = e
            .traitements_concernes
            .iter()
            .map(|s| s.to_string())
            .collect();
        sqlx::query(
            "INSERT INTO rgp_aipd_traitement (id, etablissement_id, aipd_id, traitement_id, lie_par_compte_id)
             SELECT gen_random_uuid(), t.etablissement_id, $2, t.id, $3
               FROM rgp_traitement t WHERE t.etablissement_id = $1 AND t.code = ANY($4)
             ON CONFLICT (aipd_id, traitement_id) DO NOTHING",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(&concernes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &e.criteres {
            sqlx::query(
                "INSERT INTO rgp_aipd_critere (id, etablissement_id, aipd_id, critere_code, rempli, source)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(c.code)
            .bind(c.rempli)
            .bind(c.source)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        tx.commit().await?;
        Ok(e)
    }

    /// Lie ou délie une fiche du registre au brouillon d'AIPD (RGP-117). Droit `conformite.gerer`. La fiche doit
    /// être initialisée ; seul un brouillon se modifie.
    pub async fn lier_traitement_aipd(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code_traitement: &str,
        lier: bool,
    ) -> Result<EtatAipd, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let brouillon: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM rgp_aipd WHERE etablissement_id = $1 AND etat = 'brouillon' FOR UPDATE",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(aipd) = brouillon else {
            return Err(EntDbError::ConflitDossier(
                "aucun brouillon d'analyse d'impact : la rédiger d'abord",
            ));
        };
        let traitement: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM rgp_traitement WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(code_traitement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(traitement) = traitement else {
            return Err(invalide("fiche du registre inconnue ou non initialisée"));
        };
        if lier {
            sqlx::query(
                "INSERT INTO rgp_aipd_traitement (id, etablissement_id, aipd_id, traitement_id, lie_par_compte_id)
                 VALUES ($1, $2, $3, $4, $5) ON CONFLICT (aipd_id, traitement_id) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(aipd)
            .bind(traitement)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else {
            sqlx::query(
                "DELETE FROM rgp_aipd_traitement WHERE etablissement_id = $1 AND aipd_id = $2 AND traitement_id = $3",
            )
            .bind(etab)
            .bind(aipd)
            .bind(traitement)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        tx.commit().await?;
        Ok(e)
    }

    /// Valide et signe l'AIPD (RGP-208) : le brouillon devient la version en vigueur, la précédente est
    /// remplacée, le document « aipd » du catalogue passe « validé ». Droit `conformite.valider`.
    ///
    /// Refuse : sans brouillon ; tant qu'une question qui fonde un critère reste à renseigner ; si les critères ont
    /// changé depuis la rédaction (le brouillon doit être recalculé) ; si l'AIPD est requise et qu'aucune fiche
    /// n'est liée.
    pub async fn valider_aipd(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EtatAipd, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Verrou des versions de l'établissement : deux validations simultanées ne se croisent pas.
        sqlx::query("SELECT id FROM rgp_aipd WHERE etablissement_id = $1 FOR UPDATE")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        let Some(b) = &e.brouillon else {
            return Err(EntDbError::ConflitDossier(
                "aucun brouillon d'analyse d'impact à valider",
            ));
        };
        // Une réponse effacée après la rédaction peut laisser l'empreinte inchangée : on revérifie ici.
        if !e.a_declarer.is_empty() {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "questions à renseigner avant de valider l'analyse d'impact : {}",
                e.a_declarer.join(", ")
            )));
        }
        if !b.a_jour {
            return Err(EntDbError::ConflitDossier(
                "les critères ont changé depuis la rédaction : rédiger de nouveau avant de valider",
            ));
        }
        if e.requise && b.traitements.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "l'analyse d'impact requise doit couvrir au moins une fiche du registre",
            ));
        }
        sqlx::query(
            "UPDATE rgp_aipd SET etat = 'remplacee', modifie_le = now()
              WHERE etablissement_id = $1 AND etat IN ('validee', 'a_revoir')",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE rgp_aipd SET etat = 'validee', valide_le = now(), valide_par_compte_id = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::registre_rgpd::document_valide_tx(&mut tx, etab, acteur, "aipd").await?;
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        tx.commit().await?;
        Ok(e)
    }

    /// Révision au changement (RGP-209, appel **système** : tâche planifiée, activation d'un module). Si la version
    /// validée ne correspond plus aux critères recalculés, elle passe « à revoir » avec un motif neutre
    /// (`module_active` quand le module santé fonde la différence, `criteres_changes` sinon). Idempotent. Renvoie
    /// le motif posé, ou `None`.
    pub async fn reviser_aipd_si_change(&self, etab: Uuid) -> Result<Option<String>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        let Some(v) = &e.en_vigueur else {
            return Ok(None);
        };
        if v.etat != "validee" || v.a_jour {
            return Ok(None);
        }
        // Motif sur la **source** du critère « données sensibles » : déduit du module santé maintenant, pas dans
        // la version validée (la santé seulement déclarée y laissait déjà le critère rempli).
        let avant = v
            .criteres
            .iter()
            .any(|(c, _, s)| c == "donnees_sensibles" && s == "deduit");
        let maintenant = e
            .criteres
            .iter()
            .any(|c| c.code == "donnees_sensibles" && c.source == "deduit");
        let motif = if maintenant && !avant {
            "module_active"
        } else {
            "criteres_changes"
        };
        sqlx::query(
            "UPDATE rgp_aipd SET etat = 'a_revoir', a_revoir_motif = $3, a_revoir_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'validee'",
        )
        .bind(etab)
        .bind(v.id)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(Some(motif.to_string()))
    }

    /// Points ouverts de l'AIPD, pour le tableau de bord (G2). **Avertissements seulement** : l'AIPD ne conditionne
    /// pas l'état « prêt pour les données réelles » (elle est signée par l'établissement, hors ScolIA, §24.2).
    pub(crate) async fn points_aipd_tx(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
    ) -> Result<Vec<PointOuvert>, EntDbError> {
        let e = self.etat_aipd_tx(c, etab).await?;
        let mut p = Vec::new();
        let point = |code: &'static str, libelle: String| PointOuvert {
            code,
            gravite: Gravite::Avertissement,
            libelle,
        };
        match &e.en_vigueur {
            Some(v) if v.etat == "a_revoir" || !v.a_jour => p.push(point(
                "aipd_a_revoir",
                format!(
                    "L'analyse d'impact (version {}) est à revoir : les critères ont changé.",
                    v.version
                ),
            )),
            Some(_) => {}
            None if e.requise => p.push(point(
                "aipd_non_validee",
                "L'analyse d'impact est requise et n'est pas encore validée.".to_string(),
            )),
            None => {}
        }
        if !e.a_declarer.is_empty() {
            p.push(point(
                "questionnaire_incomplet",
                format!(
                    "Questionnaire de conformité : {} question(s) à renseigner.",
                    e.a_declarer.len()
                ),
            ));
        }
        Ok(p)
    }
}

// ---------------------------------------------------------------------------------------------
// Revue annuelle (RGP-237) et rapport annuel (RGP-239)
// ---------------------------------------------------------------------------------------------

/// Points de la revue annuelle, dans l'ordre.
pub const POINTS_REVUE: &[(&str, &str)] = &[
    (
        "habilitations",
        "Habilitations : qui accède à quelles données",
    ),
    ("regles_conservation", "Règles de conservation"),
    ("soustraitants", "Sous-traitants"),
    ("aipd", "Analyse d'impact"),
];

/// Année scolaire (année de la rentrée) d'un jour : la rentrée est comptée au 1er septembre.
pub fn annee_scolaire(jour: NaiveDate) -> i32 {
    if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    }
}

fn bornes_annee(annee: i32) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let debut = NaiveDate::from_ymd_opt(annee, 9, 1).ok_or(invalide("année scolaire invalide"))?;
    let fin =
        NaiveDate::from_ymd_opt(annee + 1, 8, 31).ok_or(invalide("année scolaire invalide"))?;
    Ok((debut, fin))
}

/// Ce que la revue annuelle présente, point par point : des faits, sans nom.
#[derive(Clone, Debug, Serialize)]
pub struct FaitRevue {
    pub code: &'static str,
    pub libelle: &'static str,
    pub constats: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PointRevueVue {
    pub code: String,
    pub constat: String,
    pub commentaire: Option<String>,
}

/// La revue enregistrée.
#[derive(Clone, Debug, Serialize)]
pub struct RevueEnregistree {
    pub annee_scolaire: i32,
    pub faite_le: DateTime<Utc>,
    pub observations: Option<String>,
    pub points: Vec<PointRevueVue>,
}

/// Préparation de la revue de l'année scolaire en cours.
#[derive(Clone, Debug, Serialize)]
pub struct PreparationRevue {
    pub annee_scolaire: i32,
    pub faits: Vec<FaitRevue>,
    pub faite: Option<RevueEnregistree>,
}

/// Saisie d'un point de la revue.
#[derive(Clone, Copy, Debug)]
pub struct SaisiePointRevue<'a> {
    pub code: &'a str,
    /// `revu_sans_suite` ou `suite_a_donner`.
    pub constat: &'a str,
    pub commentaire: Option<&'a str>,
}

async fn revue_de(
    c: &mut PgConnection,
    etab: Uuid,
    annee: i32,
) -> Result<Option<RevueEnregistree>, EntDbError> {
    let r = sqlx::query(
        "SELECT id, faite_le, observations FROM rgp_revue_annuelle
          WHERE etablissement_id = $1 AND annee_scolaire = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(r) = r else { return Ok(None) };
    let id: Uuid = r.get("id");
    let mut points: Vec<PointRevueVue> = sqlx::query(
        "SELECT point_code, constat, commentaire FROM rgp_revue_annuelle_point
          WHERE etablissement_id = $1 AND revue_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .iter()
    .map(|x| PointRevueVue {
        code: x.get("point_code"),
        constat: x.get("constat"),
        commentaire: x.get("commentaire"),
    })
    .collect();
    let rang = |c: &str| POINTS_REVUE.iter().position(|(p, _)| *p == c).unwrap_or(99);
    points.sort_by_key(|p| rang(&p.code));
    Ok(Some(RevueEnregistree {
        annee_scolaire: annee,
        faite_le: r.get("faite_le"),
        observations: r.get("observations"),
        points,
    }))
}

impl PgEnt {
    async fn faits_revue_tx(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<FaitRevue>, EntDbError> {
        let e = self.etat_aipd_tx(c, etab).await?;
        let vue = self.vue_registre_tx(c, etab).await?;
        let roles: BTreeSet<&str> = vue
            .registre
            .fiches
            .iter()
            .filter(|f| f.fiche.actif)
            .flat_map(|f| f.fiche.destinataires_internes.iter().map(String::as_str))
            .collect();
        let plateforme = soustraitants_plateforme(c, jour).await?.len();
        let (locaux, sans_accord): (i64, i64) = {
            let r = sqlx::query(
                "SELECT count(*) AS n, count(*) FILTER (WHERE NOT accord_connu) AS s
                   FROM rgp_soustraitant_local WHERE etablissement_id = $1",
            )
            .bind(etab)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            (r.get("n"), r.get("s"))
        };
        let pol = &vue.politique;
        let aipd = match &e.en_vigueur {
            Some(v) if v.etat == "validee" && v.a_jour => {
                format!("Version {} validée, à jour.", v.version)
            }
            Some(v) => format!("Version {} à revoir.", v.version),
            None if e.requise => "Requise, non validée.".to_string(),
            None => "Non requise d'après les critères connus.".to_string(),
        };
        Ok(vec![
            FaitRevue {
                code: "habilitations",
                libelle: POINTS_REVUE[0].1,
                constats: vec![format!(
                    "{} rôle(s) lisent des données personnelles : {}.",
                    roles.len(),
                    roles.iter().copied().collect::<Vec<_>>().join(", ")
                )],
            },
            FaitRevue {
                code: "regles_conservation",
                libelle: POINTS_REVUE[1].1,
                constats: vec![
                    format!(
                        "{} règle(s) validée(s) sur {}.",
                        pol.nb_validees,
                        pol.regles.len()
                    ),
                    format!("{} catégorie(s) non chargée(s).", pol.non_chargees.len()),
                ],
            },
            FaitRevue {
                code: "soustraitants",
                libelle: POINTS_REVUE[2].1,
                constats: vec![
                    format!("{plateforme} sous-traitant(s) de la plateforme."),
                    format!(
                        "{locaux} sous-traitant(s) propre(s) à l'établissement, dont {sans_accord} sans accord de traitement connu."
                    ),
                ],
            },
            FaitRevue {
                code: "aipd",
                libelle: POINTS_REVUE[3].1,
                constats: vec![aipd],
            },
        ])
    }

    /// Prépare la revue annuelle de l'année scolaire en cours (RGP-237) : les faits de chaque point, et la revue
    /// déjà enregistrée s'il y en a une. Droit `conformite.lire`.
    pub async fn preparer_revue_annuelle(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PreparationRevue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let annee = annee_scolaire(jour);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let faits = self.faits_revue_tx(&mut tx, etab, jour).await?;
        let faite = revue_de(&mut tx, etab, annee).await?;
        Ok(PreparationRevue {
            annee_scolaire: annee,
            faits,
            faite,
        })
    }

    /// Enregistre la revue annuelle de l'année scolaire en cours (RGP-237). Droit `conformite.valider`. Les
    /// quatre points sont exigés, une fois chacun ; « suite à donner » exige un commentaire. Une seule revue par
    /// année scolaire ; elle est figée.
    pub async fn enregistrer_revue_annuelle(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        points: &[SaisiePointRevue<'_>],
        observations: Option<&str>,
    ) -> Result<RevueEnregistree, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteValider)
            .await?;
        let codes: BTreeSet<&str> = points.iter().map(|p| p.code).collect();
        if points.len() != POINTS_REVUE.len()
            || codes.len() != POINTS_REVUE.len()
            || POINTS_REVUE.iter().any(|(c, _)| !codes.contains(c))
        {
            return Err(invalide(
                "la revue porte sur les quatre points, une fois chacun",
            ));
        }
        let texte_ok = |t: &str, min: usize, max: usize| {
            let n = t.chars().count();
            n >= min && n <= max && !t.chars().any(|c| c.is_control() && c != '\n')
        };
        let mut propres = Vec::with_capacity(points.len());
        for p in points {
            if !matches!(p.constat, "revu_sans_suite" | "suite_a_donner") {
                return Err(invalide("constat inconnu"));
            }
            let com = p.commentaire.map(str::trim).filter(|c| !c.is_empty());
            if p.constat == "suite_a_donner" && com.is_none() {
                return Err(invalide("une suite à donner exige un commentaire"));
            }
            if com.is_some_and(|c| !texte_ok(c, 3, 2000)) {
                return Err(invalide("commentaire trop court, trop long ou invalide"));
            }
            propres.push((p.code, p.constat, com));
        }
        let observations = observations.map(str::trim).filter(|o| !o.is_empty());
        if observations.is_some_and(|o| !texte_ok(o, 1, 4000)) {
            return Err(invalide("observations trop longues ou invalides"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let annee = annee_scolaire(jour);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO rgp_revue_annuelle (id, etablissement_id, annee_scolaire, observations, faite_par_compte_id)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (etablissement_id, annee_scolaire) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(annee)
        .bind(observations)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "la revue annuelle de cette année scolaire est déjà enregistrée",
            ));
        }
        for (code, constat, com) in propres {
            sqlx::query(
                "INSERT INTO rgp_revue_annuelle_point (id, etablissement_id, revue_id, point_code, constat, commentaire)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(code)
            .bind(constat)
            .bind(com)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let revue = revue_de(&mut tx, etab, annee)
            .await?
            .ok_or(EntDbError::ConflitDossier(
                "revue introuvable après écriture",
            ))?;
        tx.commit().await?;
        Ok(revue)
    }
}

/// Rapport annuel de conformité (RGP-239) : des chiffres, aucun nom.
#[derive(Clone, Debug, Serialize)]
pub struct RapportAnnuel {
    pub annee_scolaire: i32,
    pub fiches_actives: usize,
    pub fiches_validees: usize,
    pub regles_validees: usize,
    pub regles_total: usize,
    pub mentions_publiees: i64,
    /// (code du document, état), catalogue G2.
    pub documents: Vec<(String, String)>,
    pub demandes_recues: i64,
    pub demandes_closes: i64,
    pub demandes_hors_delai: i64,
    pub demandes_en_cours: i64,
    pub aipd: String,
    pub revue_faite: bool,
    pub soustraitants_plateforme: usize,
    pub soustraitants_locaux: i64,
    /// Jour (de l'établissement) de l'état courant : registre, règles, mentions, documents, AIPD et
    /// sous-traitants sont lus **aujourd'hui**, pas à la fin de l'année du rapport ; seules les demandes et la
    /// revue portent sur l'année.
    pub etat_au: NaiveDate,
    pub texte: String,
}

impl PgEnt {
    /// Rapport annuel de conformité d'une année scolaire (par défaut l'année en cours), pour le conseil
    /// d'administration ou l'OGEC (RGP-239). Droit `conformite.lire`. Aucun nom, aucun contenu de demande.
    pub async fn rapport_annuel_conformite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<i32>,
    ) -> Result<RapportAnnuel, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let courante = annee_scolaire(jour);
        let annee = annee.unwrap_or(courante);
        if !(2000..=courante).contains(&annee) {
            return Err(invalide("année scolaire hors de la période connue"));
        }
        let (debut, fin) = bornes_annee(annee)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let vue = self.vue_registre_tx(&mut tx, etab).await?;
        let e = self.etat_aipd_tx(&mut tx, etab).await?;
        let actives: Vec<_> = vue
            .registre
            .fiches
            .iter()
            .filter(|f| f.fiche.actif)
            .collect();
        let fiches_validees = actives.iter().filter(|f| f.etat == "valide").count();
        let mentions_publiees: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT public) FROM rgp_mention WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let documents = crate::registre_rgpd::documents_tx(&mut tx, etab)
            .await?
            .into_iter()
            .map(|(c, _, etat)| (c, etat))
            .collect();
        // Demandes reçues dans l'année ; hors délai = close après l'échéance (prolongation comprise), ou encore
        // ouverte à une échéance dépassée.
        let r = sqlx::query(
            "SELECT count(*) AS recues,
                    count(*) FILTER (WHERE etat IN ('close', 'refusee')) AS closes,
                    count(*) FILTER (WHERE (etat IN ('close', 'refusee')
                                             AND close_le::date > COALESCE(prolongee_jusqu_au, echeance_le))
                                        OR (etat NOT IN ('close', 'refusee')
                                             AND COALESCE(prolongee_jusqu_au, echeance_le) < $4)) AS hors_delai,
                    count(*) FILTER (WHERE etat NOT IN ('close', 'refusee')) AS en_cours
               FROM rgp_demande WHERE etablissement_id = $1 AND recue_le BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let plateforme = soustraitants_plateforme(&mut tx, jour).await?.len();
        let locaux: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM rgp_soustraitant_local WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let revue_faite = revue_de(&mut tx, etab, annee).await?.is_some();
        let aipd = match &e.en_vigueur {
            Some(v) if v.etat == "validee" && v.a_jour => {
                format!("validée (version {})", v.version)
            }
            Some(v) => format!("à revoir (version {})", v.version),
            None if e.requise => "requise, non validée".to_string(),
            None => "non requise d'après les critères connus".to_string(),
        };
        let recues: i64 = r.get("recues");
        let hors_delai: i64 = r.get("hors_delai");
        // Ce qui porte sur l'année (demandes, revue) d'abord ; l'état courant ensuite, daté.
        let texte = format!(
            "Année scolaire {annee}-{} : {recues} demande(s) de droits reçue(s), dont {hors_delai} hors délai ; revue annuelle {}. État au {} : registre {fiches_validees}/{} fiche(s) validée(s) ; analyse d'impact {aipd}. Ce rapport décrit l'état du paramétrage dans ScolIA ; il ne vaut pas attestation de conformité.",
            annee + 1,
            if revue_faite { "faite" } else { "non faite" },
            jour.format("%d/%m/%Y"),
            actives.len(),
        );
        Ok(RapportAnnuel {
            annee_scolaire: annee,
            fiches_actives: actives.len(),
            fiches_validees,
            regles_validees: vue.politique.nb_validees,
            regles_total: vue.politique.regles.len(),
            mentions_publiees,
            documents,
            demandes_recues: recues,
            demandes_closes: r.get("closes"),
            demandes_hors_delai: hors_delai,
            demandes_en_cours: r.get("en_cours"),
            aipd,
            revue_faite,
            soustraitants_plateforme: plateforme,
            soustraitants_locaux: locaux,
            etat_au: jour,
            texte,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn questionnaire(reponses: &[(&str, &str)], sante: bool) -> Questionnaire {
        let mut connu = BTreeMap::new();
        connu.insert(
            "profil_etablissement",
            ValeurReponse::Texte("public".into()),
        );
        connu.insert("dpo_designe", ValeurReponse::Code("non".into()));
        if sante {
            connu.insert("sante", ValeurReponse::Code("oui".into()));
        }
        let le = Utc::now();
        let r = reponses
            .iter()
            .map(|(c, v)| (c.to_string(), (ValeurReponse::Code(v.to_string()), le)))
            .collect();
        assembler_questionnaire(&connu, &r)
    }

    #[test]
    fn catalogue_coherent() {
        let codes: BTreeSet<_> = QUESTIONS.iter().map(|q| q.code).collect();
        assert_eq!(codes.len(), QUESTIONS.len(), "codes uniques");
        for q in QUESTIONS {
            assert!(ETAPES.iter().any(|(e, _)| *e == q.etape), "{}", q.code);
        }
        assert_eq!(CRITERES.len(), 9);
    }

    #[test]
    fn reprise_a_la_premiere_etape_incomplete() {
        let q = questionnaire(&[], false);
        // Le profil est connu de ScolIA : on reprend aux traitements sensibles.
        assert_eq!(q.etape_courante, "traitements_sensibles");
        assert_eq!(q.nb_connues, 2);
        let tout: Vec<(&str, &str)> = QUESTIONS
            .iter()
            .filter(|x| x.type_question == OuiNon && !["dpo_designe"].contains(&x.code))
            .map(|x| (x.code, "non"))
            .collect();
        let q = questionnaire(&tout, false);
        assert_eq!(q.etape_courante, "synthese");
        assert_eq!(q.nb_a_repondre, 0);
    }

    #[test]
    fn criteres_deduits_et_declares() {
        // Sans réponse : deux critères déduits toujours remplis → AIPD requise même avant le questionnaire.
        let c = evaluer_criteres(&questionnaire(&[], false), false);
        assert_eq!(c.iter().filter(|x| x.rempli).count(), 2);
        assert!(c.iter().any(|x| x.source == "a_declarer"));
        // Module santé actif : critère déduit, la question n'est pas posée.
        let q = questionnaire(&[], true);
        assert!(q
            .questions
            .iter()
            .any(|x| x.code == "sante" && x.statut == "connu"));
        let c = evaluer_criteres(&q, true);
        let ds = c.iter().find(|x| x.code == "donnees_sensibles").unwrap();
        assert!(ds.rempli && ds.source == "deduit");
        // Biométrie : deux critères (sensibles et technologie innovante).
        let q = questionnaire(&[("biometrie", "oui"), ("sante", "non")], false);
        let c = evaluer_criteres(&q, false);
        assert!(c.iter().any(|x| x.code == "donnees_sensibles" && x.rempli));
        assert!(c
            .iter()
            .any(|x| x.code == "technologie_innovante" && x.rempli));
    }

    #[test]
    fn empreinte_ignore_la_source() {
        let mut a = evaluer_criteres(&questionnaire(&[], false), false);
        let e1 = empreinte_criteres(&a, &[]);
        a[2].source = "declare";
        assert_eq!(e1, empreinte_criteres(&a, &[]));
        a[2].rempli = true;
        assert_ne!(e1, empreinte_criteres(&a, &[]));
    }

    #[test]
    fn empreinte_suit_les_fiches_concernees() {
        // E1 : santé déclarée « oui », puis module santé activé. Le critère reste rempli (déclaré puis déduit),
        // mais la fiche `sante` devient concernée : l'empreinte doit changer.
        let declare = evaluer_criteres(&questionnaire(&[("sante", "oui")], false), false);
        let deduit = evaluer_criteres(&questionnaire(&[], true), true);
        fn rempli(c: &[CritereEvalue]) -> Option<bool> {
            c.iter()
                .find(|x| x.code == "donnees_sensibles")
                .map(|x| x.rempli)
        }
        assert_eq!(rempli(&declare), Some(true));
        assert_eq!(rempli(&deduit), Some(true));
        let f_avant = traitements_concernes(&declare, false);
        let f_apres = traitements_concernes(&deduit, true);
        assert!(!f_avant.contains(&"sante") && f_apres.contains(&"sante"));
        assert_ne!(
            empreinte_criteres(&declare, &f_avant),
            empreinte_criteres(&deduit, &f_apres)
        );
        // L'ordre des fiches ne compte pas.
        assert_eq!(
            empreinte_criteres(&declare, &["discipline", "sante"]),
            empreinte_criteres(&declare, &["sante", "discipline"])
        );
    }

    #[test]
    fn valeurs_typees() {
        let q = QUESTIONS.iter().find(|x| x.code == "biometrie").unwrap();
        assert!(valider_valeur(q, &ValeurReponse::Code("oui".into())).is_ok());
        assert!(valider_valeur(q, &ValeurReponse::Code("peut_etre".into())).is_err());
        assert!(valider_valeur(q, &ValeurReponse::Nombre(1)).is_err());
        let n = QUESTIONS
            .iter()
            .find(|x| x.code == "nombre_personnels")
            .unwrap();
        assert!(valider_valeur(n, &ValeurReponse::Nombre(-1)).is_err());
        assert!(valider_valeur(n, &ValeurReponse::Nombre(80)).is_ok());
        let t = QUESTIONS
            .iter()
            .find(|x| x.code == "mesures_complementaires")
            .unwrap();
        assert!(valider_valeur(t, &ValeurReponse::Texte("   ".into())).is_err());
    }

    #[test]
    fn annee_scolaire_a_la_rentree() {
        let d = |y, m, j| NaiveDate::from_ymd_opt(y, m, j).unwrap();
        assert_eq!(annee_scolaire(d(2026, 8, 31)), 2025);
        assert_eq!(annee_scolaire(d(2026, 9, 1)), 2026);
        assert_eq!(annee_scolaire(d(2027, 1, 15)), 2026);
    }
}
