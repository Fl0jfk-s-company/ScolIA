//! Socle 18, lot FO6 — résultats, ventilations, suivi, exports et publication des résultats
//! (`docs/socles/18_FORMULAIRES.md` §15, §21.5 ; FRM-190, FRM-195 à FRM-198, FRM-202 ; règles S18-07, R-FC29).
//!
//! * **Qui lit** : l'auteur, un co-auteur ou `formulaires.gerer` lisent les **agrégats**. Les lignes **nominatives** (suivi par
//!   cible, export) ne vont qu'à eux pour un formulaire nominatif, **au seul destinataire** pour un formulaire confidentiel
//!   (jamais à l'auteur s'il est autre), et **à personne** pour un sondage anonyme.
//! * **Sondage anonyme** : rien sous [`SEUIL_ANONYMAT`] répondants, cellules masquées avec suppression complémentaire, texte libre
//!   mélangé et seulement au-dessus du seuil, aucune ventilation (les réponses ne portent aucune classe), export des seuls agrégats.
//! * **Export** : journalisé (acteur, formulaire, colonnes, nombre de lignes, jamais une valeur), **formules neutralisées**
//!   (`=`, `+`, `-`, `@`, tabulation, retour chariot), colonnes **C2 exclues** sauf pour la direction (`formulaires.valider`).
//! * **Publication** : les agrégats peuvent être montrés aux répondants (seuil de [`SEUIL_ANONYMAT`] pour tous les formulaires, sans texte
//!   libre) ; l'auteur peut les retirer.

use crate::frm_anonyme::{masquer_cellules, SEUIL_ANONYMAT};
use crate::frm_moteur::*;
use crate::frm_service::{
    charger, charger_structure, derniere_publiee, frm_journaliser, introuvable, FormRow,
};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatOption {
    pub option_id: Uuid,
    pub libelle: String,
    /// `None` : cellule masquée (sondage anonyme, sous le seuil).
    pub nombre: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatLigne {
    pub ligne_id: Uuid,
    pub libelle: String,
    pub options: Vec<ResultatOption>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatQuestion {
    pub question_id: Uuid,
    pub libelle: String,
    #[serde(rename = "type")]
    pub type_question: String,
    /// `None` : masqué (sondage anonyme sous le seuil).
    pub nb_reponses: Option<i64>,
    pub masque: bool,
    pub options: Vec<ResultatOption>,
    pub grille: Vec<ResultatLigne>,
    /// Échelle ou nombre : moyenne des réponses.
    pub moyenne: Option<f64>,
    /// Classement : rang moyen par option (1 = premier), dans `options` ordre de la question.
    pub rangs_moyens: Vec<(Uuid, f64)>,
    /// Réponses écrites (texte libre), dans un ordre sans rapport avec l'arrivée ; vide si masqué ou non demandé.
    pub textes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatsVue {
    pub formulaire_id: Uuid,
    pub titre: String,
    pub confidentialite: String,
    pub version_numero: i32,
    pub statut: String,
    /// Destinataires (élèves ciblés).
    pub cibles: i64,
    /// `None` : masqué (sondage anonyme sous le seuil).
    pub repondants: Option<i64>,
    pub seuil: Option<i64>,
    pub resultats_publies: bool,
    pub questions: Vec<ResultatQuestion>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CelluleVentilation {
    pub groupe: String,
    pub repondants: i64,
    pub options: Vec<ResultatOption>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VentilationVue {
    pub question_id: Uuid,
    pub par: String,
    pub cellules: Vec<CelluleVentilation>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneSuivi {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub a_repondu: bool,
    pub repondu_le: Option<NaiveDate>,
    pub canal: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviVue {
    pub formulaire_id: Uuid,
    pub cibles: i64,
    pub repondus: i64,
    pub lignes: Vec<LigneSuivi>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportCsv {
    pub nom_fichier: String,
    pub lignes: i32,
    pub contenu: String,
}

/// Neutralise une cellule de tableur : une valeur qui commencerait par `=`, `+`, `-`, `@`, tabulation ou retour chariot est
/// précédée d'une apostrophe (elle ne s'exécutera pas à l'ouverture), puis la cellule est protégée par des guillemets.
pub fn cellule_csv(v: &str) -> String {
    let neutre = match v.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{v}"),
        _ => v.to_string(),
    };
    if neutre.contains([',', '"', '\n', '\r']) || neutre.starts_with('\'') {
        format!("\"{}\"", neutre.replace('"', "\"\""))
    } else {
        neutre
    }
}

fn ligne_csv(cellules: &[String]) -> String {
    cellules
        .iter()
        .map(|c| cellule_csv(c))
        .collect::<Vec<_>>()
        .join(",")
}

/// Une réponse lue (nominative ou anonyme) : la soumission et sa valeur.
struct Val {
    soumission: Uuid,
    question: Uuid,
    option: Option<Uuid>,
    ligne: Option<Uuid>,
    rang: Option<i16>,
    texte: Option<String>,
    nombre: Option<f64>,
    date: Option<NaiveDate>,
}

type RowVal = (
    Uuid,
    Uuid,
    Option<Uuid>,
    Option<Uuid>,
    Option<i16>,
    Option<String>,
    Option<f64>,
    Option<NaiveDate>,
);

async fn lire_valeurs(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    formulaire: Uuid,
    version: Uuid,
    anonyme: bool,
) -> Result<(HashSet<Uuid>, Vec<Val>), EntDbError> {
    let soumissions: Vec<(Uuid,)> = if anonyme {
        sqlx::query_as(
            "SELECT id FROM ent_frm_soumission_anonyme WHERE etablissement_id = $1 AND formulaire_id = $2 AND version_id = $3",
        )
    } else {
        sqlx::query_as(
            "SELECT id FROM ent_frm_soumission WHERE etablissement_id = $1 AND formulaire_id = $2 AND version_id = $3 AND statut = 'envoyee'",
        )
    }
    .bind(etab)
    .bind(formulaire)
    .bind(version)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: HashSet<Uuid> = soumissions.into_iter().map(|(i,)| i).collect();
    let rows: Vec<RowVal> = if anonyme {
        sqlx::query_as(
            "SELECT v.soumission_id, v.question_id, v.option_id, v.ligne_id, v.rang, v.valeur_texte, v.valeur_nombre::float8, v.valeur_date
               FROM ent_frm_valeur_anonyme v
               JOIN ent_frm_soumission_anonyme s ON s.etablissement_id = v.etablissement_id AND s.id = v.soumission_id
              WHERE v.etablissement_id = $1 AND s.formulaire_id = $2 AND v.version_id = $3
              ORDER BY v.id",
        )
    } else {
        sqlx::query_as(
            "SELECT v.soumission_id, v.question_id, v.option_id, v.ligne_id, v.rang, v.valeur_texte, v.valeur_nombre::float8, v.valeur_date
               FROM ent_frm_valeur v
               JOIN ent_frm_soumission s ON s.etablissement_id = v.etablissement_id AND s.id = v.soumission_id
              WHERE v.etablissement_id = $1 AND s.formulaire_id = $2 AND v.version_id = $3 AND s.statut = 'envoyee'",
        )
    }
    .bind(etab)
    .bind(formulaire)
    .bind(version)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let vals = rows
        .into_iter()
        .map(
            |(soumission, question, option, ligne, rang, texte, nombre, date)| Val {
                soumission,
                question,
                option,
                ligne,
                rang,
                texte,
                nombre,
                date,
            },
        )
        .collect();
    Ok((ids, vals))
}

fn options_comptees(
    options: &[OptionVue],
    comptes: &HashMap<Uuid, i64>,
    masquer: bool,
) -> Vec<ResultatOption> {
    let bruts: Vec<i64> = options
        .iter()
        .map(|o| comptes.get(&o.id).copied().unwrap_or(0))
        .collect();
    let vus: Vec<Option<i64>> = if masquer {
        masquer_cellules(&bruts, SEUIL_ANONYMAT)
    } else {
        bruts.iter().map(|c| Some(*c)).collect()
    };
    options
        .iter()
        .zip(vus)
        .map(|(o, n)| ResultatOption {
            option_id: o.id,
            libelle: o.libelle.clone(),
            nombre: n,
        })
        .collect()
}

/// Agrégats d'une version (pur : testable sans base). `seuil` : nombre minimal de répondants (anonyme ou publication).
fn agreger(
    s: &StructureVue,
    soumissions: &HashSet<Uuid>,
    vals: &[Val],
    seuil: Option<i64>,
    avec_textes: bool,
) -> (Option<i64>, Vec<ResultatQuestion>) {
    let total = soumissions.len() as i64;
    let masque_global = seuil.is_some_and(|t| total < t);
    let mut par_question: HashMap<Uuid, Vec<&Val>> = HashMap::new();
    for v in vals {
        par_question.entry(v.question).or_default().push(v);
    }
    let mut sortie = Vec::new();
    for sec in &s.sections {
        for q in &sec.questions {
            if !type_repondable(&q.type_question) || q.type_question == "accord" {
                continue;
            }
            let vs: &[&Val] = par_question.get(&q.id).map_or(&[], Vec::as_slice);
            let repondants: HashSet<Uuid> = vs.iter().map(|v| v.soumission).collect();
            let nb = repondants.len() as i64;
            let masque = masque_global || seuil.is_some_and(|t| nb < t);
            let mut rq = ResultatQuestion {
                question_id: q.id,
                libelle: q.libelle.clone(),
                type_question: q.type_question.clone(),
                nb_reponses: if masque { None } else { Some(nb) },
                masque,
                options: vec![],
                grille: vec![],
                moyenne: None,
                rangs_moyens: vec![],
                textes: vec![],
            };
            if masque {
                sortie.push(rq);
                continue;
            }
            let masquer_petites = seuil.is_some();
            match q.type_question.as_str() {
                "choix_unique" | "choix_multiple" | "liste" | "oui_non" => {
                    let mut c: HashMap<Uuid, i64> = HashMap::new();
                    for v in vs {
                        if let Some(o) = v.option {
                            *c.entry(o).or_default() += 1;
                        }
                    }
                    rq.options = options_comptees(&q.options, &c, masquer_petites);
                }
                "echelle" | "nombre" => {
                    let xs: Vec<f64> = vs.iter().filter_map(|v| v.nombre).collect();
                    if !xs.is_empty() {
                        rq.moyenne = Some(xs.iter().sum::<f64>() / xs.len() as f64);
                    }
                    // Répartition par valeur entière pour une échelle.
                    if q.type_question == "echelle" {
                        let mut r: BTreeMap<i64, i64> = BTreeMap::new();
                        for x in &xs {
                            *r.entry(x.round() as i64).or_default() += 1;
                        }
                        let bruts: Vec<i64> = r.values().copied().collect();
                        let vus: Vec<Option<i64>> = if masquer_petites {
                            masquer_cellules(&bruts, SEUIL_ANONYMAT)
                        } else {
                            bruts.iter().map(|c| Some(*c)).collect()
                        };
                        rq.options = r
                            .keys()
                            .zip(vus)
                            .map(|(k, n)| ResultatOption {
                                option_id: Uuid::nil(),
                                libelle: k.to_string(),
                                nombre: n,
                            })
                            .collect();
                        // Une cellule masquée : la moyenne permettrait de la retrouver.
                        if rq.options.iter().any(|o| o.nombre.is_none()) {
                            rq.moyenne = None;
                        }
                    }
                }
                "grille" => {
                    for l in &q.lignes {
                        let mut c: HashMap<Uuid, i64> = HashMap::new();
                        for v in vs.iter().filter(|v| v.ligne == Some(l.id)) {
                            if let Some(o) = v.option {
                                *c.entry(o).or_default() += 1;
                            }
                        }
                        rq.grille.push(ResultatLigne {
                            ligne_id: l.id,
                            libelle: l.libelle.clone(),
                            options: options_comptees(&q.options, &c, masquer_petites),
                        });
                    }
                }
                "classement" => {
                    let mut somme: HashMap<Uuid, (f64, i64)> = HashMap::new();
                    for v in vs {
                        if let (Some(o), Some(r)) = (v.option, v.rang) {
                            let e = somme.entry(o).or_default();
                            e.0 += f64::from(r);
                            e.1 += 1;
                        }
                    }
                    rq.rangs_moyens = q
                        .options
                        .iter()
                        .filter_map(|o| somme.get(&o.id).map(|(t, n)| (o.id, t / *n as f64)))
                        .collect();
                }
                "prise_connaissance" => {
                    let n = vs
                        .iter()
                        .filter(|v| v.nombre.is_some_and(|x| x > 0.0))
                        .count() as i64;
                    // Même seuil que les autres types ; la vue nominative (sans seuil) reste complète.
                    let nombre = if masquer_petites {
                        masquer_cellules(&[n], SEUIL_ANONYMAT)[0]
                    } else {
                        Some(n)
                    };
                    rq.options = vec![ResultatOption {
                        option_id: Uuid::nil(),
                        libelle: "J'ai pris connaissance".into(),
                        nombre,
                    }];
                }
                "texte_court" | "texte_long" if avec_textes => {
                    rq.textes = vs
                        .iter()
                        .filter_map(|v| v.texte.clone())
                        .take(500)
                        .collect();
                    // Ordre sans rapport avec l'arrivée : tri sur des clés aléatoires.
                    let mut cles: Vec<(Uuid, String)> =
                        rq.textes.drain(..).map(|t| (Uuid::new_v4(), t)).collect();
                    cles.sort_by_key(|(k, _)| *k);
                    rq.textes = cles.into_iter().map(|(_, t)| t).collect();
                }
                _ => {}
            }
            sortie.push(rq);
        }
    }
    (if masque_global { None } else { Some(total) }, sortie)
}

impl PgEnt {
    async fn frm_version_a_lire(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        f: &FormRow,
        numero: Option<i32>,
    ) -> Result<StructureVue, EntDbError> {
        let (v, n): (Uuid, i32) = match numero {
            Some(n) => sqlx::query_as(
                "SELECT id, numero FROM ent_frm_version WHERE etablissement_id = $1 AND formulaire_id = $2 AND numero = $3 AND publiee_le IS NOT NULL",
            )
            .bind(etab)
            .bind(f.id)
            .bind(n)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?,
            None => derniere_publiee(conn, etab, f.id)
                .await?
                .ok_or_else(|| conflit("ce formulaire n'est pas encore publié"))?,
        };
        charger_structure(conn, etab, f.id, v, n, true).await
    }

    async fn frm_nb_cibles(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<i64, EntDbError> {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_frm_cible WHERE etablissement_id = $1 AND formulaire_id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(n)
    }

    /// Formulaire dont on lit les réponses : **confidentiel**, le destinataire désigné seul (ni l'auteur ni
    /// `formulaires.gerer`, §12.2) ; sinon auteur, co-auteur ou `formulaires.gerer`. Tout autre : introuvable.
    async fn frm_pour_resultats(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<FormRow, EntDbError> {
        let f = charger(&mut *conn, etab, id).await?;
        if f.confidentialite == "confidentiel" {
            if f.destinataire_confidentiel_user_id != Some(user) {
                return Err(introuvable());
            }
            return Ok(f);
        }
        Ok(self.frm_pour_lecture(conn, etab, user, role, id).await?.0)
    }

    /// Élèves dont ce lecteur ne lit pas la ligne nominative : les protégés qu'il n'a pas à voir et, pour un co-auteur, les
    /// élèves hors de sa portée. L'auteur a ciblé dans sa portée ; le destinataire d'un formulaire confidentiel a été désigné.
    async fn frm_eleves_hors_lecture(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        user: Uuid,
        role: &str,
        f: &FormRow,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        if f.confidentialite == "confidentiel" {
            return Ok(HashSet::new());
        }
        let mut hors = self
            .eleves_caches_au_tiers_conn(&mut *conn, etab, user, role, ids)
            .await?;
        if f.auteur_user_id != user
            && !self
                .a_action_etablissement_conn(&mut *conn, etab, user, role, Action::FormulairesGerer)
                .await?
        {
            if let Some(portee) = self
                .eleves_autorises_conn(&mut *conn, etab, user, role, Action::FormulairesCreer)
                .await?
            {
                hors.extend(ids.iter().filter(|e| !portee.contains(e)));
            }
        }
        Ok(hors)
    }

    /// Résultats agrégés (FRM-195) : par question, au-dessus du seuil pour un sondage anonyme. Auteur, co-auteur ou
    /// `formulaires.gerer` ; confidentiel : le destinataire seul. Questions C2 : `formulaires.valider`.
    pub async fn frm_resultats(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        numero: Option<i32>,
    ) -> Result<ResultatsVue, EntDbError> {
        let direction = self
            .a_action_etablissement(etab, user, role, Action::FormulairesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self
            .frm_pour_resultats(&mut tx, etab, user, role, id)
            .await?;
        let mut s = Self::frm_version_a_lire(&mut tx, etab, &f, numero).await?;
        if !direction {
            sans_c2(&mut s);
        }
        anonyme_clos(&f)?;
        let anonyme = f.confidentialite == "anonyme";
        let (soums, vals) = lire_valeurs(&mut tx, etab, f.id, s.version_id, anonyme).await?;
        let seuil = anonyme.then_some(SEUIL_ANONYMAT);
        let (repondants, questions) = agreger(&s, &soums, &vals, seuil, true);
        let (publie,): (bool,) = sqlx::query_as(
            "SELECT resultats_publies_le IS NOT NULL FROM ent_frm_formulaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ResultatsVue {
            formulaire_id: f.id,
            titre: f.titre,
            confidentialite: f.confidentialite,
            version_numero: s.numero,
            statut: f.statut,
            cibles: Self::frm_nb_cibles(&mut tx, etab, id).await?,
            repondants,
            seuil,
            resultats_publies: publie,
            questions,
        })
    }

    /// Ventilation d'une question à choix par classe ou par niveau (FRM-196). Refusée pour un sondage anonyme (les réponses ne
    /// portent aucune classe) et pour un formulaire confidentiel dont on n'est pas le destinataire.
    pub async fn frm_ventilation(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        question_id: Uuid,
        par: &str,
    ) -> Result<VentilationVue, EntDbError> {
        if !matches!(par, "classe" | "niveau") {
            return Err(invalide("ventilation par « classe » ou « niveau »"));
        }
        let direction = self
            .a_action_etablissement(etab, user, role, Action::FormulairesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self
            .frm_pour_resultats(&mut tx, etab, user, role, id)
            .await?;
        if f.confidentialite == "anonyme" {
            return Err(conflit(
                "un sondage anonyme ne se ventile pas : ses réponses ne portent aucune classe",
            ));
        }
        let mut s = Self::frm_version_a_lire(&mut tx, etab, &f, None).await?;
        if !direction {
            sans_c2(&mut s);
        }
        let q = s
            .sections
            .iter()
            .flat_map(|sec| sec.questions.iter())
            .find(|q| q.id == question_id)
            .ok_or_else(introuvable)?;
        if !matches!(
            q.type_question.as_str(),
            "choix_unique" | "choix_multiple" | "liste" | "oui_non"
        ) {
            return Err(invalide("la ventilation porte sur une question à choix"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let rows: Vec<(Option<String>, Uuid, Uuid)> = sqlx::query_as(
            "SELECT CASE WHEN $4 = 'classe' THEN c.libelle ELSE COALESCE(n.libelle, c.niveau) END, s.id, v.option_id
               FROM ent_frm_valeur v
               JOIN ent_frm_soumission s ON s.etablissement_id = v.etablissement_id AND s.id = v.soumission_id
               LEFT JOIN ent_affectation a ON a.etablissement_id = s.etablissement_id AND a.eleve_id = s.eleve_id
                    AND a.date_debut <= $5 AND (a.date_fin IS NULL OR a.date_fin >= $5) AND a.classe_id IS NOT NULL
               LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
               LEFT JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
              WHERE v.etablissement_id = $1 AND s.formulaire_id = $2 AND v.version_id = $3 AND s.statut = 'envoyee'
                AND v.question_id = $6 AND v.option_id IS NOT NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(s.version_id)
        .bind(par)
        .bind(jour)
        .bind(question_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut groupes: BTreeMap<String, (HashSet<Uuid>, HashMap<Uuid, i64>)> = BTreeMap::new();
        for (g, soumission, option) in rows {
            let e = groupes
                .entry(g.unwrap_or_else(|| "Sans classe".into()))
                .or_default();
            e.0.insert(soumission);
            *e.1.entry(option).or_default() += 1;
        }
        let cellules = groupes
            .into_iter()
            .map(|(groupe, (soums, c))| CelluleVentilation {
                groupe,
                repondants: soums.len() as i64,
                options: options_comptees(&q.options, &c, false),
            })
            .collect();
        Ok(VentilationVue {
            question_id,
            par: par.into(),
            cellules,
        })
    }

    /// Suivi par cible (FRM-190, FRM-202) : qui a répondu, quand, par quel canal ; jamais le contenu. Nominatif : auteur et
    /// habilités ; confidentiel : le destinataire seul ; anonyme : refusé (la participation se compte, elle ne se liste pas).
    pub async fn frm_suivi(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SuiviVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self
            .frm_pour_resultats(&mut tx, etab, user, role, id)
            .await?;
        acces_nominatif(&f, user)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let rows: Vec<(Uuid, String, String, Option<String>, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT c.eleve_id, e.nom, e.prenom,
                    (SELECT cl.libelle FROM ent_affectation a JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id
                      WHERE a.etablissement_id = c.etablissement_id AND a.eleve_id = c.eleve_id AND a.classe_id IS NOT NULL
                        AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) LIMIT 1),
                    (SELECT max(s.envoyee_le)::date FROM ent_frm_soumission s
                      WHERE s.etablissement_id = c.etablissement_id AND s.formulaire_id = c.formulaire_id AND s.eleve_id = c.eleve_id AND s.statut = 'envoyee'),
                    (SELECT s.canal FROM ent_frm_soumission s
                      WHERE s.etablissement_id = c.etablissement_id AND s.formulaire_id = c.formulaire_id AND s.eleve_id = c.eleve_id AND s.statut = 'envoyee'
                      ORDER BY s.envoyee_le DESC LIMIT 1)
               FROM ent_frm_cible c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.formulaire_id = $2 AND c.retire_le IS NULL
              ORDER BY e.nom, e.prenom LIMIT 2000",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Les totaux portent sur toute la cible ; seules les lignes nominatives sont restreintes.
        let (cibles, repondus) = (
            rows.len() as i64,
            rows.iter().filter(|r| r.4.is_some()).count() as i64,
        );
        let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let hors = self
            .frm_eleves_hors_lecture(&mut tx, etab, user, role, &f, &ids)
            .await?;
        let lignes: Vec<LigneSuivi> = rows
            .into_iter()
            .filter(|r| !hors.contains(&r.0))
            .map(|(eleve_id, nom, prenom, classe, le, canal)| LigneSuivi {
                eleve_id,
                nom,
                prenom,
                classe,
                a_repondu: le.is_some(),
                repondu_le: le,
                canal,
            })
            .collect();
        Ok(SuiviVue {
            formulaire_id: id,
            cibles,
            repondus,
            lignes,
        })
    }

    /// Export CSV (FRM-197), journalisé. Nominatif : une ligne par réponse (élève, classe, date, une colonne par question) ;
    /// anonyme : les agrégats seulement, au-dessus du seuil. Colonnes C2 exclues sauf `formulaires.valider`.
    pub async fn frm_exporter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ExportCsv, EntDbError> {
        let direction = self
            .a_action_etablissement(etab, user, role, Action::FormulairesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self
            .frm_pour_resultats(&mut tx, etab, user, role, id)
            .await?;
        let s = Self::frm_version_a_lire(&mut tx, etab, &f, None).await?;
        anonyme_clos(&f)?;
        let anonyme = f.confidentialite == "anonyme";
        let (soums, vals) = lire_valeurs(&mut tx, etab, f.id, s.version_id, anonyme).await?;
        let questions: Vec<&QuestionVue> = s
            .sections
            .iter()
            .flat_map(|sec| sec.questions.iter())
            .filter(|q| type_repondable(&q.type_question) && q.type_question != "accord")
            .filter(|q| direction || q.sensibilite != "C2")
            .collect();
        let mut sortie = String::new();
        let (nb, colonnes): (i32, String) = if anonyme {
            let (rep, res) = agreger(&s, &soums, &vals, Some(SEUIL_ANONYMAT), true);
            if rep.is_none() {
                return Err(conflit(
                    "moins de 5 répondants : aucun export d'un sondage anonyme sous le seuil",
                ));
            }
            sortie.push_str("question,reponse,nombre\r\n");
            let mut n = 0;
            for r in res
                .iter()
                .filter(|r| questions.iter().any(|q| q.id == r.question_id))
            {
                if r.masque {
                    continue;
                }
                let mut lignes: Vec<(String, String)> = r
                    .options
                    .iter()
                    .map(|o| {
                        (
                            o.libelle.clone(),
                            o.nombre.map_or("masqué".into(), |x| x.to_string()),
                        )
                    })
                    .collect();
                if let Some(m) = r.moyenne {
                    lignes.push(("moyenne".into(), format!("{m:.2}")));
                }
                for t in &r.textes {
                    lignes.push(("texte".into(), t.clone()));
                }
                for (l, c) in lignes {
                    sortie.push_str(&ligne_csv(&[r.libelle.clone(), l, c]));
                    sortie.push_str("\r\n");
                    n += 1;
                }
            }
            (n, "question,reponse,nombre".to_string())
        } else {
            acces_nominatif(&f, user)?;
            let mut entete = vec![
                "nom".to_string(),
                "prenom".into(),
                "classe".into(),
                "date".into(),
                "canal".into(),
            ];
            entete.extend(questions.iter().map(|q| q.libelle.clone()));
            let colonnes = format!("eleve,classe,date,canal,{}_questions", questions.len());
            sortie.push_str(&ligne_csv(&entete));
            sortie.push_str("\r\n");
            let jour = self.aujourdhui_etablissement(etab).await?;
            let mut rows: Vec<(Uuid, String, String, Option<String>, NaiveDate, String, Uuid)> = sqlx::query_as(
                "SELECT s.id, e.nom, e.prenom,
                        (SELECT cl.libelle FROM ent_affectation a JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id
                          WHERE a.etablissement_id = s.etablissement_id AND a.eleve_id = s.eleve_id AND a.classe_id IS NOT NULL
                            AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4) LIMIT 1),
                        s.envoyee_le::date, s.canal, s.eleve_id
                   FROM ent_frm_soumission s
                   JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
                  WHERE s.etablissement_id = $1 AND s.formulaire_id = $2 AND s.version_id = $3 AND s.statut = 'envoyee'
                  ORDER BY e.nom, e.prenom, s.envoyee_le LIMIT 20000",
            )
            .bind(etab)
            .bind(id)
            .bind(s.version_id)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let ids: Vec<Uuid> = rows.iter().map(|r| r.6).collect();
            let hors = self
                .frm_eleves_hors_lecture(&mut tx, etab, user, role, &f, &ids)
                .await?;
            rows.retain(|r| !hors.contains(&r.6));
            let libelles_option: HashMap<Uuid, &str> = questions
                .iter()
                .flat_map(|q| q.options.iter().chain(q.lignes.iter()))
                .map(|o| (o.id, o.libelle.as_str()))
                .collect();
            let mut par_soumission: HashMap<(Uuid, Uuid), Vec<String>> = HashMap::new();
            for v in &vals {
                let mut t = String::new();
                if let Some(x) = &v.texte {
                    t = x.clone();
                } else if let Some(n) = v.nombre {
                    t = format!("{n}");
                } else if let Some(d) = v.date {
                    t = d.to_string();
                } else if let Some(o) = v.option {
                    t = libelles_option.get(&o).copied().unwrap_or("").to_string();
                    if let Some(l) = v.ligne {
                        t = format!("{} : {t}", libelles_option.get(&l).copied().unwrap_or(""));
                    }
                    if let Some(r) = v.rang {
                        t = format!("{r}. {t}");
                    }
                }
                par_soumission
                    .entry((v.soumission, v.question))
                    .or_default()
                    .push(t);
            }
            for (sid, nom, prenom, classe, date, canal, _) in &rows {
                let mut c = vec![
                    nom.clone(),
                    prenom.clone(),
                    classe.clone().unwrap_or_default(),
                    date.to_string(),
                    canal.clone(),
                ];
                for q in &questions {
                    c.push(
                        par_soumission
                            .get(&(*sid, q.id))
                            .map(|v| v.join(" ; "))
                            .unwrap_or_default(),
                    );
                }
                sortie.push_str(&ligne_csv(&c));
                sortie.push_str("\r\n");
            }
            (rows.len() as i32, colonnes)
        };
        sqlx::query(
            "INSERT INTO ent_frm_export (id, etablissement_id, formulaire_id, par_user_id, colonnes, lignes) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(&colonnes)
        .bind(nb)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        frm_journaliser(
            &mut tx,
            etab,
            "export",
            Some(id),
            Some(s.version_id),
            user,
            Some(nb),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportCsv {
            nom_fichier: format!("resultats-{}.csv", &id.simple().to_string()[..8]),
            lignes: nb,
            contenu: sortie,
        })
    }

    /// Publier ou retirer la publication des résultats aux répondants (FRM-198). Agrégats seulement, jamais de texte libre.
    pub async fn frm_publier_resultats(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        publier: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self.frm_pour_edition(&mut tx, etab, user, role, id).await?;
        if f.publie_le.is_none() {
            return Err(conflit("ce formulaire n'est pas publié"));
        }
        if f.confidentialite == "confidentiel" {
            return Err(conflit(
                "les résultats d'un formulaire confidentiel ne se publient pas",
            ));
        }
        if publier && f.statut != "clos" {
            return Err(conflit(
                "les résultats se publient une fois le formulaire clos",
            ));
        }
        if publier && f.confidentialite == "anonyme" {
            // Les dernières réponses doivent être écrites avant de publier.
            drop(tx);
            self.frm_anonyme_ecrire(etab, id, true).await?;
            tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_frm_formulaire
                SET resultats_publies_le = CASE WHEN $3 THEN now() ELSE NULL END,
                    resultats_publies_par = CASE WHEN $3 THEN $4 ELSE NULL END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(publier)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        frm_journaliser(
            &mut tx,
            etab,
            if publier {
                "resultats_publies"
            } else {
                "resultats_retires"
            },
            Some(id),
            None,
            user,
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Résultats publiés, tels que les voit un répondant (famille ou élève destinataire) : agrégats au-dessus du seuil, sans
    /// texte libre. Introuvable si rien n'est publié ou si l'on n'est pas destinataire.
    pub async fn frm_resultats_publies(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<ResultatsVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger(&mut tx, etab, id).await?;
        let (publie,): (bool,) = sqlx::query_as(
            "SELECT resultats_publies_le IS NOT NULL FROM ent_frm_formulaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let destinataire: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_frm_cible c
              WHERE c.etablissement_id = $1 AND c.formulaire_id = $2 AND c.retire_le IS NULL
                AND (EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                              WHERE l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id AND l.user_id = $3 AND l.autorite_parentale)
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte k
                                 WHERE k.etablissement_id = c.etablissement_id AND k.eleve_id = c.eleve_id AND k.user_id = $3))
              LIMIT 1",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !publie || destinataire.is_none() {
            return Err(introuvable());
        }
        let s = Self::frm_version_a_lire(&mut tx, etab, &f, None).await?;
        let anonyme = f.confidentialite == "anonyme";
        let (soums, vals) = lire_valeurs(&mut tx, etab, f.id, s.version_id, anonyme).await?;
        let mut s = s;
        sans_c2(&mut s);
        let (repondants, questions) = agreger(&s, &soums, &vals, Some(SEUIL_ANONYMAT), false);
        Ok(ResultatsVue {
            formulaire_id: f.id,
            titre: f.titre,
            confidentialite: f.confidentialite,
            version_numero: s.numero,
            statut: f.statut,
            cibles: 0,
            repondants,
            seuil: Some(SEUIL_ANONYMAT),
            resultats_publies: true,
            questions,
        })
    }

    /// Résultats publiés à ma portée : formulaires clos dont les résultats sont publiés et dont je suis destinataire.
    pub async fn frm_resultats_a_lire(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<(Uuid, String, Option<DateTime<Utc>>)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT DISTINCT f.id, f.titre, f.resultats_publies_le
               FROM ent_frm_formulaire f
               JOIN ent_frm_cible c ON c.etablissement_id = f.etablissement_id AND c.formulaire_id = f.id AND c.retire_le IS NULL
              WHERE f.etablissement_id = $1 AND f.resultats_publies_le IS NOT NULL
                AND (EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                              WHERE l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id AND l.user_id = $2 AND l.autorite_parentale)
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte k
                                 WHERE k.etablissement_id = c.etablissement_id AND k.eleve_id = c.eleve_id AND k.user_id = $2))
              ORDER BY f.resultats_publies_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }
}

/// Retire les questions sensibles (C2) pour qui n'a pas `formulaires.valider`.
fn sans_c2(s: &mut StructureVue) {
    for section in &mut s.sections {
        section.questions.retain(|q| q.sensibilite != "C2");
    }
}

/// Sondage anonyme : ni résultat ni export avant la clôture, sinon la comparaison avant et après isole les dernières réponses.
fn anonyme_clos(f: &FormRow) -> Result<(), EntDbError> {
    if f.confidentialite == "anonyme" && !matches!(f.statut.as_str(), "clos" | "archive") {
        return Err(conflit(
            "les résultats d'un sondage anonyme se lisent après sa clôture",
        ));
    }
    Ok(())
}

/// Données nominatives : formulaire nominatif (lecteur habilité), formulaire confidentiel (destinataire seul), jamais anonyme.
fn acces_nominatif(f: &FormRow, user: Uuid) -> Result<(), EntDbError> {
    match f.confidentialite.as_str() {
        "anonyme" => Err(conflit(
            "sondage anonyme : la participation se compte, elle ne se liste pas",
        )),
        "confidentiel" if f.destinataire_confidentiel_user_id != Some(user) => Err(introuvable()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cellules_csv_neutralisees() {
        assert_eq!(cellule_csv("bonjour"), "bonjour");
        assert_eq!(cellule_csv("=SOMME(A1:A2)"), "\"'=SOMME(A1:A2)\"");
        assert_eq!(cellule_csv("+33 1"), "\"'+33 1\"");
        assert_eq!(cellule_csv("-1"), "\"'-1\"");
        assert_eq!(cellule_csv("@x"), "\"'@x\"");
        assert_eq!(cellule_csv("a,b"), "\"a,b\"");
        assert_eq!(cellule_csv("dit \"oui\""), "\"dit \"\"oui\"\"\"");
        assert_eq!(cellule_csv("\tx"), "\"'\tx\"");
    }

    fn q_choix(libelles: &[&str]) -> (StructureVue, Vec<Uuid>, Uuid) {
        let opts: Vec<OptionVue> = libelles
            .iter()
            .enumerate()
            .map(|(i, l)| OptionVue {
                id: Uuid::new_v4(),
                ordre: i as i32 + 1,
                libelle: (*l).into(),
            })
            .collect();
        let ids = opts.iter().map(|o| o.id).collect();
        let qid = Uuid::new_v4();
        let q = QuestionVue {
            id: qid,
            section_id: Uuid::nil(),
            ordre: 1,
            type_question: "choix_unique".into(),
            libelle: "Q".into(),
            aide: None,
            obligatoire: false,
            sensibilite: "C0".into(),
            min_nombre: None,
            max_nombre: None,
            longueur_max: None,
            objet_accord_code: None,
            options: opts,
            lignes: vec![],
            conditions: vec![],
        };
        (
            StructureVue {
                formulaire_id: Uuid::nil(),
                version_id: Uuid::nil(),
                numero: 1,
                publiee: true,
                sections: vec![SectionVue {
                    id: Uuid::nil(),
                    ordre: 1,
                    titre: "s".into(),
                    aide: None,
                    questions: vec![q],
                }],
            },
            ids,
            qid,
        )
    }

    fn reponses(question: Uuid, choix: &[Uuid]) -> (HashSet<Uuid>, Vec<Val>) {
        let mut soums = HashSet::new();
        let mut vals = Vec::new();
        for o in choix {
            let s = Uuid::new_v4();
            soums.insert(s);
            vals.push(Val {
                soumission: s,
                question,
                option: Some(*o),
                ligne: None,
                rang: None,
                texte: None,
                nombre: None,
                date: None,
            });
        }
        (soums, vals)
    }

    #[test]
    fn agregats_sans_seuil_et_avec_seuil() {
        let (s, o, q) = q_choix(&["oui", "non", "peut-être"]);
        let (soums, vals) = reponses(q, &[o[0], o[0], o[0], o[1], o[1]]);
        let (rep, res) = agreger(&s, &soums, &vals, None, true);
        assert_eq!(rep, Some(5));
        assert_eq!(res[0].options[0].nombre, Some(3));
        assert_eq!(res[0].options[2].nombre, Some(0));
        // Avec seuil 5 : 5 répondants, aucune cellule à 1 à 4 sauf « non » (2) et « oui » (3) : deux masquées.
        let (rep, res) = agreger(&s, &soums, &vals, Some(5), true);
        assert_eq!(rep, Some(5));
        assert_eq!(res[0].options[0].nombre, None);
        assert_eq!(res[0].options[1].nombre, None);
        assert_eq!(res[0].options[2].nombre, Some(0));
        // Quatre répondants : tout est masqué, le total aussi.
        let (soums, vals) = reponses(q, &[o[0], o[0], o[1], o[1]]);
        let (rep, res) = agreger(&s, &soums, &vals, Some(5), true);
        assert_eq!(rep, None);
        assert!(res[0].masque && res[0].options.is_empty() && res[0].nb_reponses.is_none());
    }

    #[test]
    fn prise_de_connaissance_masquee_sous_le_seuil() {
        let (mut s, _, q) = q_choix(&[]);
        s.sections[0].questions[0].type_question = "prise_connaissance".into();
        // Six répondants, deux seulement ont coché.
        let mut soums = HashSet::new();
        let mut vals = Vec::new();
        for i in 0..6 {
            let sid = Uuid::new_v4();
            soums.insert(sid);
            vals.push(Val {
                soumission: sid,
                question: q,
                option: None,
                ligne: None,
                rang: None,
                texte: None,
                nombre: Some(if i < 2 { 1.0 } else { 0.0 }),
                date: None,
            });
        }
        let (_, res) = agreger(&s, &soums, &vals, Some(SEUIL_ANONYMAT), false);
        assert_eq!(res[0].options[0].nombre, None);
        let (_, res) = agreger(&s, &soums, &vals, None, false);
        assert_eq!(
            res[0].options[0].nombre,
            Some(2),
            "nominatif : compte montré"
        );
    }
}
