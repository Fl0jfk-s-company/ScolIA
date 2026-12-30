//! Socle 30 — agrégation du copilote par classe, niveau, cycle ou établissement.
//!
//! Une question (« élèves de 3e avec plus de 10 absences », « moyenne du collège par niveau », « impayés des
//! familles de 6e ») porte sur un **périmètre** ([`Perimetre`]). Ce module le résout en un ensemble d'élèves de
//! l'année en cours, puis calcule l'indicateur demandé **dans la portée de la personne** (D-017 : `eleves_autorises`),
//! sans les élèves protégés qu'elle ne doit pas voir (socle 2), avec des listes nominatives plafonnées (DI-05) et sans
//! aucun nom dans les réponses financières (DI-06). Les règles de calcul ne sont pas redéfinies ici : les moyennes
//! passent par le moteur du socle 21 (`moyennes_tx`).

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::copilote::{
    self, Cycle, Intention, Niveau, Perimetre, Regroupement, ReponseCopilote,
    SEUIL_DIFFICULTE_DEFAUT,
};
use crate::copilote_garde::{ClasseResolue, COPILOTE_PLAFOND_LISTE};
use crate::evaluations_v1::moyennes_tx;
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Nombre maximal d'élèves dont on calcule la moyenne en une question (un calcul du moteur par élève).
pub const COPILOTE_PLAFOND_MOYENNES: usize = 1_500;
/// Effectif minimal d'un groupe pour afficher sa moyenne seule (jamais la moyenne d'un ou deux élèves).
const EFFECTIF_MIN_GROUPE: usize = 3;
/// Nombre de groupes cités dans la phrase de réponse (le détail complet est dans les données).
const GROUPES_DANS_LA_PHRASE: usize = 12;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("copilote", e))
}

/// Une classe de l'année en cours.
#[derive(Debug, Clone)]
pub(crate) struct ClasseInfo {
    pub id: Uuid,
    pub code: String,
    pub niveau: Option<Niveau>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Genre {
    Etablissement,
    Classe,
    Niveau,
    Cycle,
}

/// Périmètre résolu : les classes concernées et, s'il y a lieu, la liste exacte des élèves (dans la portée).
#[derive(Debug, Clone)]
struct Ensemble {
    /// « niveau 3e », « classe 3B », « collège »… vide pour l'établissement entier.
    libelle: String,
    genre: Genre,
    classes: Vec<ClasseInfo>,
    /// `None` : tout l'établissement, sans restriction (personne à portée établissement).
    eleves: Option<Vec<Uuid>>,
    /// La portée de la personne est limitée : les chiffres ne couvrent que ses élèves.
    portee_limitee: bool,
}

impl Ensemble {
    fn nom_court(&self) -> String {
        match self.genre {
            Genre::Etablissement => "l'établissement".to_string(),
            _ => self.libelle.clone(),
        }
    }

    /// Regroupement par défaut : classe par classe pour un niveau, niveau par niveau pour un cycle ou l'établissement.
    fn regroupement_par_defaut(&self) -> Option<Regroupement> {
        match self.genre {
            Genre::Classe => None,
            Genre::Niveau => Some(Regroupement::Classe),
            Genre::Cycle | Genre::Etablissement => Some(Regroupement::Niveau),
        }
    }
}

/// Résultat de la résolution : un ensemble, ou la réponse à rendre telle quelle (précision, périmètre introuvable).
enum Resolution {
    Ensemble(Box<Ensemble>),
    Reponse(Box<ReponseCopilote>),
}

/// Les listes nominatives du quotidien restent au personnel (les familles ont leurs écrans).
fn personnel(role: &str) -> bool {
    ent_auth::Role::parse(role).is_some_and(|r| r.is_staff())
}

/// Groupe d'une répartition : (clé de tri, libellé).
type CleGroupe = (u8, String);

impl PgEnt {
    /// Point d'entrée pour toutes les questions qui portent sur un périmètre.
    pub(crate) async fn copilote_agreger(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        intention: Intention,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        match intention {
            Intention::Effectif { perimetre, par } => {
                self.copilote_effectif(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    par,
                )
                .await
            }
            Intention::AbsencesNonJustifiees {
                perimetre,
                jours,
                plus_de,
                par,
            } => {
                self.copilote_absences_ou_retards(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    jours,
                    plus_de,
                    par,
                    Mesure::Absences,
                )
                .await
            }
            Intention::Retards {
                perimetre,
                jours,
                plus_de,
                par,
            } => {
                self.copilote_absences_ou_retards(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    jours,
                    plus_de,
                    par,
                    Mesure::Retards,
                )
                .await
            }
            Intention::Moyennes { perimetre, par } => {
                self.copilote_moyennes(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    par,
                    None,
                )
                .await
            }
            Intention::ElevesEnDifficulte { perimetre, seuil } => {
                self.copilote_moyennes(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    None,
                    Some(seuil.unwrap_or(SEUIL_DIFFICULTE_DEFAUT)),
                )
                .await
            }
            Intention::Impayes { perimetre } => {
                self.copilote_impayes(etablissement_id, acteur, role, question, jour, &perimetre)
                    .await
            }
            Intention::AppelsManquants => {
                self.copilote_appels(etablissement_id, acteur, role, question, jour)
                    .await
            }
            Intention::EmploiDuTemps { perimetre, demain } => {
                self.copilote_edt(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    demain,
                )
                .await
            }
            Intention::SallesLibres {
                demain,
                heure,
                places,
            } => {
                self.copilote_salles(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    demain,
                    heure,
                    places,
                )
                .await
            }
            Intention::MenuCantine { demain } => {
                self.copilote_menu(etablissement_id, acteur, role, question, jour, demain)
                    .await
            }
            Intention::ProgrammeSemaine { prochaine } => {
                self.copilote_programme(etablissement_id, acteur, role, question, jour, prochaine)
                    .await
            }
            Intention::Absents { perimetre, hier } => {
                self.copilote_absents(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                    hier,
                )
                .await
            }
            Intention::ListeEleves { perimetre } => {
                self.copilote_liste_eleves(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                )
                .await
            }
            Intention::Professeurs { perimetre } => {
                self.copilote_professeurs(
                    etablissement_id,
                    acteur,
                    role,
                    question,
                    jour,
                    &perimetre,
                )
                .await
            }
            // Les autres intentions ne portent pas sur un périmètre : elles restent dans `copilote_calculer`.
            _ => Ok((
                ReponseCopilote::new(
                    "inconnu",
                    question,
                    "Question non prise en charge ici.",
                    Value::Null,
                ),
                0,
            )),
        }
    }

    /// Appels du jour non faits ou non clos, par le service de la route (`appel.verifier`, mêmes délais de l'établissement).
    /// Des classes, des matières et des heures : aucun élève nommé.
    async fn copilote_appels(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        let maintenant = jour.and_time(PgEnt::maintenant_local().time());
        let v = match self
            .verifier_appels_for_actor(etablissement_id, acteur, role, jour, maintenant)
            .await
        {
            Ok(v) => v,
            Err(EntDbError::Forbidden) => {
                return Ok((ReponseCopilote::refus("appels_manquants", question), 0))
            }
            Err(e) => return Err(e),
        };
        let mut sans = v.seances_sans_appel;
        sans.sort_by(|a, b| (a.heure_debut, &a.classe).cmp(&(b.heure_debut, &b.classe)));
        let total = sans.len();
        let detail = sans
            .iter()
            .take(COPILOTE_PLAFOND_LISTE)
            .map(|s| {
                let etat = if s.etat == "non_clos" {
                    "non clos"
                } else {
                    "non fait"
                };
                format!(
                    "{} {} à {} ({etat})",
                    s.classe,
                    s.matiere,
                    s.heure_debut.format("%H h %M")
                )
            })
            .collect::<Vec<_>>();
        let reponse = match total {
            0 => "Aucun appel en retard à cette heure.".to_string(),
            _ => {
                let suite = if total > detail.len() {
                    " ; et d'autres à voir dans la vie scolaire"
                } else {
                    ""
                };
                format!(
                    "{total} appel(s) à vérifier : {}{suite}.",
                    detail.join(" ; ")
                )
            }
        };
        Ok((
            ReponseCopilote::new(
                "appels_manquants",
                question,
                reponse,
                json!({ "total": total }),
            ),
            i64::try_from(total).unwrap_or(i64::MAX),
        ))
    }

    // ───────────────────────────── Résolution du périmètre ─────────────────────────────

    /// Classes (non archivées) de l'année qui contient `jour`.
    pub(crate) async fn copilote_classes_de_l_annee(
        &self,
        etablissement_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ClasseInfo>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.code, c.niveau
               FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1
                AND a.date_debut <= $2 AND a.date_fin >= $2
                AND c.archivee_le IS NULL
              ORDER BY c.code",
        )
        .bind(etablissement_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(id, code, niveau_saisi)| {
                let niveau = Niveau::TOUS
                    .into_iter()
                    .find(|n| n.contient_classe(&code, niveau_saisi.as_deref()));
                ClasseInfo { id, code, niveau }
            })
            .collect())
    }

    /// Élèves inscrits au `jour` dans l'une des classes : (classe, élève).
    async fn copilote_inscrits(
        &self,
        etablissement_id: Uuid,
        classes: &[Uuid],
        jour: NaiveDate,
    ) -> Result<Vec<(Uuid, Uuid)>, EntDbError> {
        if classes.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT p.classe_id, e.id
               FROM ent_eleve e
               JOIN ent_eleve_periode p ON p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id
              WHERE e.etablissement_id = $1
                AND p.kind = 'classe' AND p.classe_id = ANY($2)
                AND p.date_debut <= $3 AND (p.date_fin IS NULL OR p.date_fin >= $3)
                AND (e.date_entree IS NULL OR e.date_entree <= $3)
                AND (e.date_sortie IS NULL OR e.date_sortie > $3)",
        )
        .bind(etablissement_id)
        .bind(classes)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows)
    }

    /// Classe (code et niveau) de chacun des élèves donnés au `jour`.
    async fn copilote_classe_des_eleves(
        &self,
        etablissement_id: Uuid,
        eleves: &[Uuid],
        jour: NaiveDate,
    ) -> Result<HashMap<Uuid, (String, Option<Niveau>)>, EntDbError> {
        if eleves.is_empty() {
            return Ok(HashMap::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT ON (p.eleve_id) p.eleve_id, c.code, c.niveau
               FROM ent_eleve_periode p
               JOIN ent_classe c ON c.id = p.classe_id AND c.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.kind = 'classe' AND p.eleve_id = ANY($2)
                AND p.date_debut <= $3 AND (p.date_fin IS NULL OR p.date_fin >= $3)
              ORDER BY p.eleve_id, p.date_debut DESC",
        )
        .bind(etablissement_id)
        .bind(eleves)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(id, code, niveau_saisi)| {
                let niveau = Niveau::TOUS
                    .into_iter()
                    .find(|n| n.contient_classe(&code, niveau_saisi.as_deref()));
                (id, (code, niveau))
            })
            .collect())
    }

    /// Nom et prénom de chaque élève.
    async fn copilote_noms(
        &self,
        etablissement_id: Uuid,
        eleves: &[Uuid],
    ) -> Result<HashMap<Uuid, (String, String)>, EntDbError> {
        if eleves.is_empty() {
            return Ok(HashMap::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etablissement_id)
        .bind(eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(|(id, n, p)| (id, (n, p))).collect())
    }

    /// Parmi `ids`, les élèves qu'un personnel ne doit pas voir (protégés, socle 2).
    async fn copilote_caches(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        if ids.is_empty() {
            return Ok(HashSet::new());
        }
        let profil = self.profil_champs(etablissement_id, acteur, role).await?;
        self.proteges_caches(etablissement_id, role, &profil, ids)
            .await
    }

    /// Réponse commune à un périmètre inconnu **et** à un périmètre hors de la portée de la personne.
    fn copilote_perimetre_introuvable(
        &self,
        question: &str,
        perimetre: &Perimetre,
    ) -> ReponseCopilote {
        let reponse = match perimetre {
            Perimetre::Classe(c) if copilote::ressemble_a_un_niveau(c) => format!(
                "Je ne trouve aucune classe du niveau {} dans votre périmètre cette année.",
                c.to_lowercase()
            ),
            Perimetre::Classe(c) => {
                format!("Je ne trouve pas de classe « {c} » dans votre périmètre cette année.")
            }
            Perimetre::Niveau(n) => {
                format!(
                    "Je ne trouve aucune classe du niveau {} dans votre périmètre cette année.",
                    n.libelle()
                )
            }
            Perimetre::Cycle(c) => {
                format!(
                    "Je ne trouve aucune classe du {} dans votre périmètre cette année.",
                    c.libelle()
                )
            }
            Perimetre::Etablissement | Perimetre::MesClasses => {
                "Je ne trouve aucun élève dans votre périmètre cette année.".to_string()
            }
        };
        ReponseCopilote::new(
            "classe_introuvable",
            question,
            reponse,
            json!({ "classe": null }),
        )
    }

    /// Résout le périmètre en classes ; `avec_classes` force le chargement des classes de l'établissement (répartition).
    async fn copilote_resoudre_ensemble(
        &self,
        etablissement_id: Uuid,
        question: &str,
        perimetre: &Perimetre,
        jour: NaiveDate,
        avec_classes: bool,
    ) -> Result<Resolution, EntDbError> {
        let introuvable = || {
            Resolution::Reponse(Box::new(
                self.copilote_perimetre_introuvable(question, perimetre),
            ))
        };
        let niveau_de = |n: Niveau, classes: &[ClasseInfo]| -> Vec<ClasseInfo> {
            classes
                .iter()
                .filter(|c| c.niveau == Some(n))
                .cloned()
                .collect()
        };
        let ens = |libelle: String, genre: Genre, classes: Vec<ClasseInfo>| {
            Resolution::Ensemble(Box::new(Ensemble {
                libelle,
                genre,
                classes,
                eleves: None,
                portee_limitee: false,
            }))
        };
        Ok(match perimetre {
            Perimetre::Etablissement | Perimetre::MesClasses => {
                let classes = if avec_classes {
                    self.copilote_classes_de_l_annee(etablissement_id, jour).await?
                } else {
                    Vec::new()
                };
                ens(String::new(), Genre::Etablissement, classes)
            }
            Perimetre::Classe(c) => match self.copilote_resoudre_classe(etablissement_id, c, jour).await? {
                ClasseResolue::Une { id, code } => {
                    let niveau = copilote::niveau_du_code(&code);
                    // RD-06 : un groupe peut porter le même nom ; la réponse dit alors qu'elle compte la classe.
                    let libelle = if self.copilote_est_un_groupe(etablissement_id, c, jour).await? {
                        format!("classe {code} (et non du groupe de même nom)")
                    } else {
                        format!("classe {code}")
                    };
                    ens(libelle, Genre::Classe, vec![ClasseInfo { id, code, niveau }])
                }
                ClasseResolue::Ambigue(choix) => Resolution::Reponse(Box::new(ReponseCopilote::new(
                    "precision",
                    question,
                    format!("Plusieurs classes correspondent à « {c} » : laquelle ?"),
                    json!({
                        "choix": choix
                            .iter()
                            .map(|(id, code, libelle)| json!({ "classe_id": id, "code": code, "libelle": libelle }))
                            .collect::<Vec<_>>()
                    }),
                ))),
                // « 3e » s'écrit comme un code de classe : si aucune classe ne le porte, c'est le niveau.
                ClasseResolue::Aucune => match copilote::ressemble_a_un_niveau(c).then(|| Niveau::depuis_mot(c)).flatten() {
                    Some(n) => {
                        let classes = niveau_de(n, &self.copilote_classes_de_l_annee(etablissement_id, jour).await?);
                        if classes.is_empty() {
                            introuvable()
                        } else {
                            ens(format!("niveau {}", n.libelle()), Genre::Niveau, classes)
                        }
                    }
                    None if self.copilote_est_un_groupe(etablissement_id, c, jour).await? => {
                        Resolution::Reponse(Box::new(ReponseCopilote::new(
                            "precision",
                            question,
                            format!("« {c} » est un groupe, pas une classe : je ne réponds que par classe ou par niveau."),
                            json!({ "classe": null, "groupe": c }),
                        )))
                    }
                    None => introuvable(),
                },
            },
            Perimetre::Niveau(n) => {
                let classes = niveau_de(*n, &self.copilote_classes_de_l_annee(etablissement_id, jour).await?);
                if classes.is_empty() {
                    introuvable()
                } else {
                    ens(format!("niveau {}", n.libelle()), Genre::Niveau, classes)
                }
            }
            Perimetre::Cycle(c) => {
                let classes: Vec<ClasseInfo> = self
                    .copilote_classes_de_l_annee(etablissement_id, jour)
                    .await?
                    .into_iter()
                    .filter(|cl| cl.niveau.is_some_and(|n| c.contient(n)))
                    .collect();
                if classes.is_empty() {
                    introuvable()
                } else {
                    ens(c.libelle().to_string(), Genre::Cycle, classes)
                }
            }
        })
    }

    /// Résout le périmètre, puis restreint les élèves à la portée de la personne.
    ///
    /// `Err(réponse)` : réponse à rendre telle quelle (précision demandée, ou périmètre introuvable / hors portée, sans
    /// distinguer les deux).
    #[allow(clippy::too_many_arguments)]
    async fn copilote_ensemble(
        &self,
        etablissement_id: Uuid,
        question: &str,
        perimetre: &Perimetre,
        jour: NaiveDate,
        portee: &Option<HashSet<Uuid>>,
        avec_classes: bool,
    ) -> Result<Result<Ensemble, ReponseCopilote>, EntDbError> {
        let mut ens = match self
            .copilote_resoudre_ensemble(etablissement_id, question, perimetre, jour, avec_classes)
            .await?
        {
            Resolution::Reponse(r) => return Ok(Err(*r)),
            Resolution::Ensemble(e) => *e,
        };
        // Sans portée limitée, « mes classes » ne désigne rien : répondre pour tout l'établissement tromperait.
        if *perimetre == Perimetre::MesClasses && portee.is_none() {
            return Ok(Err(ReponseCopilote::new(
                "precision",
                question,
                "Précisez la classe (ex. : « … de la 3B ») : vous avez accès à tout l'établissement.",
                json!({ "classe": null }),
            )));
        }
        ens.portee_limitee = portee.is_some();
        if ens.genre == Genre::Etablissement {
            ens.eleves = portee.as_ref().map(|ids| ids.iter().copied().collect());
            return Ok(Ok(ens));
        }
        let ids: Vec<Uuid> = ens.classes.iter().map(|c| c.id).collect();
        let inscrits = self.copilote_inscrits(etablissement_id, &ids, jour).await?;
        let mut eleves: Vec<Uuid> = inscrits
            .into_iter()
            .map(|(_, e)| e)
            .filter(|e| portee.as_ref().is_none_or(|p| p.contains(e)))
            .collect();
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() {
            // Classe vide ou hors portée : on ne distingue pas (DI-02).
            return Ok(Err(self.copilote_perimetre_introuvable(question, perimetre)));
        }
        ens.eleves = Some(eleves);
        Ok(Ok(ens))
    }

    // ───────────────────────────── Questions nominatives du quotidien ─────────────────────────────

    /// Élèves avec une absence enregistrée le jour demandé, avec le droit et la portée de la lecture des absences.
    /// Une absence annulée parce que l'élève était présent ne compte pas.
    /// La marque « hors IA » ne retire personne d'une lecture déterministe (aucun modèle n'est appelé).
    #[allow(clippy::too_many_arguments)]
    async fn copilote_absents(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
        hier: bool,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        const I: &str = "absents_du_jour";
        let portee = self
            .eleves_autorises(etablissement_id, acteur, role, Action::AbsencesLire)
            .await?;
        if !personnel(role)
            || !self
                .a_action_quelconque(etablissement_id, acteur, role, Action::AbsencesLire)
                .await?
            || matches!(&portee, Some(ids) if ids.is_empty())
        {
            return Ok((ReponseCopilote::refus(I, question), 0));
        }
        let jour = if hier {
            jour - chrono::Duration::days(1)
        } else {
            jour
        };
        let ens = match self
            .copilote_ensemble(etablissement_id, question, perimetre, jour, &portee, false)
            .await?
        {
            Ok(e) => e,
            Err(r) => return Ok((r, 0)),
        };
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e
              WHERE e.etablissement_id = $1
                AND (e.date_entree IS NULL OR e.date_entree <= $2)
                AND (e.date_sortie IS NULL OR e.date_sortie > $2)
                AND ($3::uuid[] IS NULL OR e.id = ANY($3))
                AND EXISTS (SELECT 1 FROM ent_absence a
                             WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.debut <= $2 AND a.fin >= $2
                               AND a.statut <> 'annulee_present')
              ORDER BY e.nom, e.prenom, e.id
              LIMIT 5000",
        )
        .bind(etablissement_id)
        .bind(jour)
        .bind(ens.eleves.as_deref())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (eleves, detail, total) = self
            .copilote_nommer(
                etablissement_id,
                acteur,
                role,
                jour,
                ids,
                "/web/assiduite/eleves/",
            )
            .await?;
        let ou = if ens.libelle.is_empty() {
            String::new()
        } else {
            format!(", {}", ens.libelle)
        };
        let portee_txt = if ens.portee_limitee {
            ", dans votre périmètre"
        } else {
            ""
        };
        let le = jour.format("%d/%m/%Y");
        let mut texte = format!("Absences enregistrées le {le}{ou}{portee_txt} : {total} élève(s)");
        if !detail.is_empty() {
            texte.push_str(&format!(" : {detail}"));
        }
        texte.push_str(". Un appel pas encore fait n'y figure pas.");
        Ok((
            ReponseCopilote::new(
                I,
                question,
                texte,
                json!({ "total": total, "au": jour.to_string(), "eleves": eleves }),
            ),
            i64::try_from(total).unwrap_or(i64::MAX),
        ))
    }

    /// Élèves d'une classe (nom et prénom seulement), avec le droit d'annuaire de la personne.
    async fn copilote_liste_eleves(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        const I: &str = "liste_eleves";
        let portee = self
            .eleves_autorises(etablissement_id, acteur, role, Action::ElevesAnnuaire)
            .await?;
        if !personnel(role) || matches!(&portee, Some(ids) if ids.is_empty()) {
            return Ok((ReponseCopilote::refus(I, question), 0));
        }
        let ens = match self
            .copilote_ensemble(etablissement_id, question, perimetre, jour, &portee, false)
            .await?
        {
            Ok(e) => e,
            Err(r) => return Ok((r, 0)),
        };
        // Une classe à la fois (ou les siennes) : jamais la liste d'un niveau ou de l'établissement.
        if ens.genre != Genre::Classe && *perimetre != Perimetre::MesClasses {
            return Ok((
                ReponseCopilote::new(
                    "precision",
                    question,
                    "Précisez la classe (ex. : « liste des élèves de la 3B »).",
                    Value::Null,
                ),
                0,
            ));
        }
        let choisis = ens.eleves.clone().unwrap_or_default();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY nom, prenom, id LIMIT 5000",
        )
        .bind(etablissement_id)
        .bind(&choisis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (eleves, detail, total) = self
            .copilote_nommer(etablissement_id, acteur, role, jour, ids, "/web/eleves/")
            .await?;
        let libelle = if ens.genre == Genre::Classe {
            ens.libelle.clone()
        } else {
            "vos classes".to_string()
        };
        let de_qui = if ens.genre == Genre::Classe {
            format!("la {libelle}")
        } else {
            libelle
        };
        let texte = format!("Élèves de {de_qui} ({total}) : {detail}.");
        Ok((
            ReponseCopilote::new(
                I,
                question,
                texte,
                json!({ "total": total, "eleves": eleves }),
            ),
            i64::try_from(total).unwrap_or(i64::MAX),
        ))
    }

    /// Retire les élèves protégés, puis nomme au plus [`COPILOTE_PLAFOND_LISTE`] élèves : données, phrase et total.
    async fn copilote_nommer(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        mut ids: Vec<Uuid>,
        lien: &str,
    ) -> Result<(Vec<Value>, String, usize), EntDbError> {
        let caches = self
            .copilote_caches(etablissement_id, acteur, role, &ids)
            .await?;
        ids.retain(|i| !caches.contains(i));
        let total = ids.len();
        ids.truncate(COPILOTE_PLAFOND_LISTE);
        let noms = self.copilote_noms(etablissement_id, &ids).await?;
        let classes = self
            .copilote_classe_des_eleves(etablissement_id, &ids, jour)
            .await?;
        let mut phrase = Vec::new();
        let donnees = ids
            .iter()
            .map(|id| {
                let (nom, prenom) = noms.get(id).cloned().unwrap_or_default();
                let classe = classes.get(id).map(|c| c.0.clone());
                phrase.push(match &classe {
                    Some(c) => format!("{prenom} {nom} ({c})"),
                    None => format!("{prenom} {nom}"),
                });
                json!({ "eleve_id": id, "nom": nom, "prenom": prenom, "classe": classe, "lien": format!("{lien}{id}") })
            })
            .collect();
        let mut phrase = phrase.join(", ");
        if total > ids.len() {
            phrase.push_str(&format!(" et {} autre(s)", total - ids.len()));
        }
        Ok((donnees, phrase, total))
    }

    /// Équipe pédagogique d'une classe, par le service de l'écran (donc avec son droit).
    async fn copilote_professeurs(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        const I: &str = "equipe_classe";
        if !personnel(role) {
            return Ok((ReponseCopilote::refus(I, question), 0));
        }
        let ens = match self
            .copilote_ensemble(etablissement_id, question, perimetre, jour, &None, false)
            .await?
        {
            Ok(e) => e,
            Err(r) => return Ok((r, 0)),
        };
        let (Genre::Classe, Some(classe)) = (ens.genre, ens.classes.first()) else {
            return Ok((
                ReponseCopilote::new(
                    "precision",
                    question,
                    "Précisez la classe (ex. : « professeurs de la 3B »).",
                    Value::Null,
                ),
                0,
            ));
        };
        let f = ent_types::personnels_equipes::FiltreEquipeCalculee {
            nature: "classe".into(),
            cible_id: Some(classe.id),
            discipline_code: None,
            date: Some(jour),
        };
        let equipe = match self
            .equipe_calculee_for_actor(etablissement_id, acteur, role, &f)
            .await
        {
            Ok(e) => e,
            Err(EntDbError::Forbidden) => return Ok((ReponseCopilote::refus(I, question), 0)),
            Err(e) => return Err(e),
        };
        let mut noms: Vec<String> = equipe.membres.into_iter().filter_map(|m| m.nom).collect();
        noms.sort();
        noms.dedup();
        let total = noms.len();
        let texte = if total == 0 {
            format!(
                "Aucune équipe pédagogique enregistrée pour la {}.",
                classe.code
            )
        } else {
            let liste = noms
                .into_iter()
                .take(COPILOTE_PLAFOND_LISTE)
                .collect::<Vec<_>>()
                .join(", ");
            format!("Équipe de la {} : {liste}.", classe.code)
        };
        Ok((
            ReponseCopilote::new(I, question, texte, json!({ "total": total })),
            i64::try_from(total).unwrap_or(i64::MAX),
        ))
    }

    // ───────────────────────────── Effectif ─────────────────────────────

    #[allow(clippy::too_many_arguments)]
    async fn copilote_effectif(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
        par: Option<Regroupement>,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        // DI-01 : moteur D-017. Un effectif est un nombre : l'annuaire (nom et classe, ouvert à la vie scolaire) suffit ;
        // qui n'a que `eleves.lire` par un rôle paramétré garde sa portée. Aucun des deux : refus.
        let mut portee = self
            .eleves_autorises(etablissement_id, acteur, role, Action::ElevesAnnuaire)
            .await?;
        if matches!(&portee, Some(ids) if ids.is_empty()) {
            portee = self
                .eleves_autorises(etablissement_id, acteur, role, Action::ElevesLire)
                .await?;
        }
        if matches!(&portee, Some(ids) if ids.is_empty()) {
            return Ok((ReponseCopilote::refus("effectif", question), 0));
        }
        let ens = match self
            .copilote_ensemble(
                etablissement_id,
                question,
                perimetre,
                jour,
                &portee,
                par.is_some(),
            )
            .await?
        {
            Ok(e) => e,
            Err(r) => return Ok((r, 0)),
        };

        // Effectif global sans répartition : un nombre, jamais une liste.
        if ens.genre == Genre::Etablissement && par.is_none() {
            let n = self
                .copilote_compter_actifs(etablissement_id, jour, ens.eleves.as_deref())
                .await?;
            let portee_txt = if ens.portee_limitee {
                " dans votre périmètre"
            } else {
                ""
            };
            let le = jour.format("%d/%m/%Y");
            return Ok((
                ReponseCopilote::new(
                    "effectif",
                    question,
                    format!("Effectif total : {n} élève(s) actif(s) au {le}{portee_txt}."),
                    json!({ "effectif": n, "au": jour.to_string() }),
                ),
                1,
            ));
        }

        // Inscrits par classe (dans la portée).
        let ids: Vec<Uuid> = ens.classes.iter().map(|c| c.id).collect();
        let inscrits = self.copilote_inscrits(etablissement_id, &ids, jour).await?;
        let mut par_classe: BTreeMap<Uuid, HashSet<Uuid>> = BTreeMap::new();
        for (c, e) in inscrits {
            if portee.as_ref().is_none_or(|p| p.contains(&e)) {
                par_classe.entry(c).or_default().insert(e);
            }
        }
        let tous: HashSet<Uuid> = par_classe.values().flatten().copied().collect();
        let n = tous.len();
        let au = jour.to_string();
        let le = jour.format("%d/%m/%Y");

        // Une seule classe : réponse historique (classe, identifiant, effectif).
        if ens.genre == Genre::Classe && par.is_none() {
            let c = &ens.classes[0];
            return Ok((
                ReponseCopilote::new(
                    "effectif",
                    question,
                    format!(
                        "Effectif {} : {n} élève(s) au {le}{}.",
                        c.code,
                        if ens.portee_limitee {
                            ", dans votre périmètre"
                        } else {
                            ""
                        }
                    ),
                    json!({ "classe": c.code, "classe_id": c.id, "effectif": n, "au": au }),
                ),
                1,
            ));
        }

        let regroupement = par.or(ens.regroupement_par_defaut());
        let groupes = groupes_effectif(&ens.classes, &par_classe, regroupement);
        let portee_txt = if ens.portee_limitee {
            ", dans votre périmètre"
        } else {
            ""
        };
        let mut texte = match ens.genre {
            Genre::Etablissement if ens.portee_limitee => {
                format!("Effectif de vos classes : {n} élève(s) au {le}")
            }
            Genre::Etablissement => {
                format!("Effectif des classes de l'établissement : {n} élève(s) au {le}")
            }
            _ => format!(
                "Effectif ({}) : {n} élève(s) au {le}{portee_txt}",
                ens.libelle
            ),
        };
        texte.push_str(&phrase_groupes(&groupes, |g| {
            format!("{} {}", g.libelle, g.eleves)
        }));
        texte.push('.');
        // Sans cela, la somme par niveau paraîtrait être l'effectif de l'établissement.
        let mut sans_classe = 0;
        if ens.genre == Genre::Etablissement {
            let actifs = self
                .copilote_compter_actifs(etablissement_id, jour, ens.eleves.as_deref())
                .await?;
            sans_classe = (actifs - n as i64).max(0);
            if sans_classe > 0 {
                texte.push_str(&format!(
                    " S'y ajoutent {sans_classe} élève(s) sans classe, soit {actifs} en tout."
                ));
            }
        }
        Ok((
            ReponseCopilote::new(
                "effectif",
                question,
                texte,
                json!({
                    "perimetre": ens.libelle,
                    "effectif": n,
                    "sans_classe": sans_classe,
                    "au": au,
                    "regroupement": nom_regroupement(regroupement),
                    "groupes": groupes.iter().map(|g| json!({ "libelle": g.libelle, "eleves": g.eleves })).collect::<Vec<_>>(),
                }),
            ),
            groupes.len() as i64 + 1,
        ))
    }

    async fn copilote_compter_actifs(
        &self,
        etablissement_id: Uuid,
        jour: NaiveDate,
        eleves: Option<&[Uuid]>,
    ) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*)::bigint FROM ent_eleve
              WHERE etablissement_id = $1
                AND (date_entree IS NULL OR date_entree <= $2)
                AND (date_sortie IS NULL OR date_sortie > $2)
                AND ($3::uuid[] IS NULL OR id = ANY($3))",
        )
        .bind(etablissement_id)
        .bind(jour)
        .bind(eleves)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    // ───────────────────────────── Absences et retards ─────────────────────────────

    /// Compte par élève des absences à traiter, ou des retards, depuis `depuis`.
    async fn copilote_compter_par_eleve(
        &self,
        etablissement_id: Uuid,
        mesure: Mesure,
        depuis: NaiveDate,
        jour: NaiveDate,
        eleves: Option<&[Uuid]>,
        registre: bool,
    ) -> Result<Vec<(Uuid, i64)>, EntDbError> {
        let sql = match mesure {
            Mesure::Absences => {
                "SELECT e.id, COUNT(a.id)::bigint AS total
                   FROM ent_eleve e
                   JOIN ent_absence a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                  WHERE e.etablissement_id = $1
                    AND a.debut >= $2 AND a.debut <= $3
                    AND a.statut = 'a_traiter'
                    AND (e.date_sortie IS NULL OR e.date_sortie > $3)
                    AND ($4::uuid[] IS NULL OR e.id = ANY($4))
                  AND $5::boolean IS NOT NULL
                  GROUP BY e.id
                  ORDER BY total DESC, e.id
                  LIMIT 5000"
            }
            // Deux sources de retards : l'ancien registre et celui de l'assiduité (AS7, hors annulés et hors lots non comptés).
            Mesure::Retards => {
                "SELECT e.id, SUM(t.n)::bigint AS total
                   FROM (
                         SELECT eleve_id, COUNT(*) AS n FROM ent_retard
                          WHERE etablissement_id = $1 AND jour >= $2 AND jour <= $3
                          GROUP BY eleve_id
                         UNION ALL
                         SELECT eleve_id, COUNT(*) AS n FROM ent_asd_retard
                          WHERE etablissement_id = $1 AND $5 AND compte AND annule_le IS NULL AND jour >= $2 AND jour <= $3
                          GROUP BY eleve_id
                        ) t
                   JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = t.eleve_id
                  WHERE (e.date_sortie IS NULL OR e.date_sortie > $3)
                    AND ($4::uuid[] IS NULL OR e.id = ANY($4))
                  GROUP BY e.id
                  ORDER BY total DESC, e.id
                  LIMIT 5000"
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(sql)
            .bind(etablissement_id)
            .bind(depuis)
            .bind(jour)
            .bind(eleves)
            .bind(registre)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows)
    }

    #[allow(clippy::too_many_arguments)]
    async fn copilote_absences_ou_retards(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
        jours: u32,
        plus_de: Option<i64>,
        par: Option<Regroupement>,
        mesure: Mesure,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        let intention = mesure.intention();
        // Absences : `absences.lire`. Retards : le même droit de lecture de l'assiduité (la déclaration d'un retard et
        // celle d'une absence partagent le droit de lecture des élèves concernés).
        let portee = self
            .eleves_autorises(etablissement_id, acteur, role, Action::AbsencesLire)
            .await?;
        if !self
            .a_action_quelconque(etablissement_id, acteur, role, Action::AbsencesLire)
            .await?
            || matches!(&portee, Some(ids) if ids.is_empty())
        {
            return Ok((ReponseCopilote::refus(intention, question), 0));
        }
        // DI-07 : le périmètre est résolu par identifiant (année en cours) avant toute lecture.
        let ens = match self
            .copilote_ensemble(etablissement_id, question, perimetre, jour, &portee, false)
            .await?
        {
            Ok(e) => e,
            Err(r) => return Ok((r, 0)),
        };
        // « cette semaine » : depuis lundi.
        let semaine = jours == copilote::COPILOTE_CETTE_SEMAINE;
        let recul = if semaine {
            jour.weekday().num_days_from_monday()
        } else {
            jours
        };
        let depuis = jour - chrono::Duration::days(i64::from(recul));
        let depuis_lisible = depuis.format("%d/%m/%Y");
        let fenetre = if semaine {
            "cette semaine".to_string()
        } else {
            format!("{jours} derniers jours")
        };
        // Le registre d'assiduité (AS7) n'est lisible à l'écran qu'avec la vérification des appels : la réponse aussi.
        let registre = self
            .a_action_etablissement(etablissement_id, acteur, role, Action::AppelVerifier)
            .await?;
        let mut rows = self
            .copilote_compter_par_eleve(
                etablissement_id,
                mesure,
                depuis,
                jour,
                ens.eleves.as_deref(),
                registre,
            )
            .await?;
        // Élèves protégés : jamais cités à un tiers (socle 2).
        let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let caches = self
            .copilote_caches(etablissement_id, acteur, role, &ids)
            .await?;
        rows.retain(|r| !caches.contains(&r.0));
        // « plus de N » : seuil strict, appliqué après la portée (aucun nom hors périmètre).
        if let Some(seuil) = plus_de {
            rows.retain(|r| r.1 > seuil);
        }
        let total: i64 = rows.iter().map(|r| r.1).sum();
        let nb_eleves = rows.len();

        // DI-05 : plafond de la liste nominative ; le reste se lit à l'écran dédié.
        let servis = nb_eleves.min(COPILOTE_PLAFOND_LISTE);
        let autres = nb_eleves - servis;
        let liste_ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let classes_de = self
            .copilote_classe_des_eleves(etablissement_id, &liste_ids, jour)
            .await?;
        let noms = self
            .copilote_noms(
                etablissement_id,
                &rows.iter().take(servis).map(|r| r.0).collect::<Vec<_>>(),
            )
            .await?;
        let eleves: Vec<Value> = rows
            .iter()
            .take(servis)
            .map(|(id, n)| {
                let (nom, prenom) = noms.get(id).cloned().unwrap_or_default();
                let classe = classes_de.get(id).map(|c| c.0.clone());
                json!({
                    "eleve_id": id, "nom": nom, "prenom": prenom, "classe": classe, "total": n,
                    "lien": format!("/web/assiduite/eleves/{id}"),
                })
            })
            .collect();
        let detail = rows
            .iter()
            .take(5)
            .map(|(id, n)| {
                let (nom, prenom) = noms.get(id).cloned().unwrap_or_default();
                match classes_de.get(id) {
                    Some((c, _)) => format!("{prenom} {nom} ({c}) : {n}"),
                    None => format!("{prenom} {nom} : {n}"),
                }
            })
            .collect::<Vec<_>>()
            .join(", ");

        let regroupement = par.or(ens.regroupement_par_defaut());
        let groupes = groupes_valeurs(&rows, &classes_de, regroupement);

        let contexte = if ens.libelle.is_empty() {
            String::new()
        } else {
            format!("{}, ", ens.libelle)
        };
        let seuil = plus_de
            .map(|s| format!(", plus de {s} par élève"))
            .unwrap_or_default();
        let portee_txt = if ens.portee_limitee {
            ", dans votre périmètre"
        } else {
            ""
        };
        let mut msg = match mesure {
            Mesure::Absences => format!(
                "Absences à traiter, comptées par séance ({contexte}{fenetre}, depuis le {depuis_lisible}{seuil}{portee_txt}) : {total} au total chez {nb_eleves} élève(s). Ce ne sont pas des demi-journées non justifiées au sens légal."
            ),
            Mesure::Retards => format!(
                "Retards comptés ({contexte}{fenetre}, depuis le {depuis_lisible}{seuil}{portee_txt}) : {total} au total chez {nb_eleves} élève(s)."
            ),
        };
        // Sans le registre, un « 0 » ne veut pas dire « aucun retard » : la réponse le dit.
        if mesure == Mesure::Retards && !registre {
            msg.push_str(" Seuls les retards notés à l'appel sont comptés : les arrivées enregistrées par la vie scolaire n'y figurent pas.");
        }
        if !detail.is_empty() {
            msg.push_str(&format!(" Détail : {detail}."));
        }
        if autres > 0 {
            msg.push_str(&format!(
                " Et {autres} autre(s) élève(s) : ouvrez la liste complète."
            ));
        }
        if groupes.len() > 1 {
            msg.push_str(" Répartition");
            msg.push_str(&phrase_groupes(&groupes, |g| {
                format!("{} {}", g.libelle, g.total)
            }));
            msg.push('.');
        }
        let lien = match mesure {
            Mesure::Absences => "/web/absences",
            Mesure::Retards => "/web/assiduite",
        };
        Ok((
            ReponseCopilote::new(
                intention,
                question,
                msg,
                json!({
                    "classe": ens.classes.first().filter(|_| ens.genre == Genre::Classe).map(|c| c.code.clone()),
                    "perimetre": ens.libelle,
                    "jours": jours,
                    "depuis": depuis.to_string(),
                    "total": total,
                    "nb_eleves": nb_eleves,
                    "eleves": eleves,
                    "autres": autres,
                    "regroupement": nom_regroupement(regroupement),
                    "groupes": groupes.iter().map(|g| json!({ "libelle": g.libelle, "eleves": g.eleves, "total": g.total })).collect::<Vec<_>>(),
                    "lien": if autres > 0 { Some(lien) } else { None },
                }),
            ),
            servis as i64,
        ))
    }

    // ───────────────────────────── Moyennes et élèves en difficulté ─────────────────────────────

    /// Périodes candidates (la plus récente commencée d'abord), pour lire des moyennes : un trimestre qui vient de
    /// commencer n'a pas encore de notes, on retombe alors sur le précédent.
    async fn copilote_periodes_candidates(
        &self,
        etablissement_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT p.id, p.libelle
               FROM ent_periode p
               JOIN ent_annee_scolaire a ON a.id = p.annee_id AND a.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND a.date_debut <= $2 AND a.date_fin >= $2
                AND p.date_debut <= $2 AND p.kind IN ('trimestre', 'semestre', 'periode')
              ORDER BY (p.niveau_id IS NULL) DESC, p.date_debut DESC, p.ordre DESC
              LIMIT 3",
        )
        .bind(etablissement_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows)
    }

    /// Moyenne générale de chaque élève sur `periode`, en millièmes **sur 20** (le moteur du socle 21 calcule ;
    /// seule l'échelle est ramenée sur 20 pour pouvoir comparer et agréger).
    async fn copilote_moyennes_generales(
        &self,
        etablissement_id: Uuid,
        eleves: &[Uuid],
        periode: Uuid,
    ) -> Result<Vec<(Uuid, i64)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for e in eleves {
            let m = moyennes_tx(&mut tx, etablissement_id, *e, periode, false).await?;
            if let (Some(v), echelle) = (m.generale.affichee_m, m.regles.echelle_m) {
                if echelle > 0 {
                    out.push((*e, v * 20_000 / echelle));
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    async fn copilote_moyennes(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
        par: Option<Regroupement>,
        // `Some(seuil)` : liste des élèves dont la moyenne est sous ce seuil (sur 20).
        difficulte: Option<i64>,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        let intention = if difficulte.is_some() {
            "eleves_en_difficulte"
        } else {
            "moyennes"
        };
        // Même droit que les moyennes du personnel (`eva_v1_moyennes_personnel_for_actor`) : le calcul comprend les notes non
        // publiées de toutes les matières, qu'un professeur ne voit pas chez ses collègues (D-069).
        // Seule autre porte : le professeur principal, pour **sa** classe et elle seule, comme à la préparation du conseil.
        let tout = self
            .a_action_etablissement(etablissement_id, acteur, role, Action::NotesLire)
            .await?;
        if !tout {
            if !self
                .a_action_etablissement(etablissement_id, acteur, role, Action::ConseilsGerer)
                .await?
            {
                return Ok((ReponseCopilote::refus(intention, question), 0));
            }
            // Un professeur principal qui n'a pas nommé de classe : on la lui demande, au lieu d'un refus qu'il ne
            // comprendrait pas. Aucune donnée n'est lue ici.
            if !matches!(perimetre, Perimetre::Classe(_)) {
                return Ok((
                    ReponseCopilote::new(
                        "precision",
                        question,
                        "Précisez la classe dont vous êtes professeur principal, par exemple : « élèves en difficulté en 3B »."
                            .to_string(),
                        json!({}),
                    ),
                    0,
                ));
            }
        }
        let ens = match self
            .copilote_ensemble(etablissement_id, question, perimetre, jour, &None, false)
            .await?
        {
            Ok(e) => e,
            // Sans le droit général, une classe inconnue et une classe d'autrui se répondent pareil.
            Err(_) if !tout => return Ok((ReponseCopilote::refus(intention, question), 0)),
            Err(r) => return Ok((r, 0)),
        };
        if !tout {
            let sienne = match ens.classes.as_slice() {
                [c] if ens.genre == Genre::Classe => {
                    self.eva_est_pp(etablissement_id, acteur, c.id).await?
                }
                _ => false,
            };
            if !sienne {
                return Ok((ReponseCopilote::refus(intention, question), 0));
            }
        }
        // Les élèves du périmètre : classes résolues, ou — pour l'établissement entier — les élèves inscrits dans une classe.
        let eleves: Vec<Uuid> = match &ens.eleves {
            Some(v) => v.clone(),
            None => {
                let classes = self
                    .copilote_classes_de_l_annee(etablissement_id, jour)
                    .await?;
                let ids: Vec<Uuid> = classes.iter().map(|c| c.id).collect();
                let mut v: Vec<Uuid> = self
                    .copilote_inscrits(etablissement_id, &ids, jour)
                    .await?
                    .into_iter()
                    .map(|(_, e)| e)
                    .collect();
                v.sort();
                v.dedup();
                v
            }
        };
        let caches = self
            .copilote_caches(etablissement_id, acteur, role, &eleves)
            .await?;
        let eleves: Vec<Uuid> = eleves.into_iter().filter(|e| !caches.contains(e)).collect();
        if eleves.len() > COPILOTE_PLAFOND_MOYENNES {
            return Ok((
                ReponseCopilote::new(
                    "precision",
                    question,
                    format!(
                        "Ce périmètre est trop large pour calculer les moyennes d'un coup ({} élèves) : précisez un niveau ou une classe.",
                        eleves.len()
                    ),
                    json!({ "eleves": eleves.len(), "plafond": COPILOTE_PLAFOND_MOYENNES }),
                ),
                0,
            ));
        }

        // Période : la plus récente qui porte au moins une moyenne.
        let mut choisie: Option<(String, Vec<(Uuid, i64)>)> = None;
        for (periode, libelle) in self
            .copilote_periodes_candidates(etablissement_id, jour)
            .await?
        {
            let moyennes = self
                .copilote_moyennes_generales(etablissement_id, &eleves, periode)
                .await?;
            if !moyennes.is_empty() {
                choisie = Some((libelle, moyennes));
                break;
            }
        }
        let Some((periode, mut moyennes)) = choisie else {
            return Ok((
                ReponseCopilote::new(
                    intention,
                    question,
                    format!("Aucune moyenne n'est encore calculable pour {} : aucune note saisie sur la période en cours.", ens.nom_court()),
                    json!({ "eleves_avec_moyenne": 0 }),
                ),
                0,
            ));
        };
        moyennes.sort_by_key(|(e, m)| (*m, *e));
        let n = moyennes.len();
        let portee_txt = if ens.portee_limitee {
            ", dans votre périmètre"
        } else {
            ""
        };

        let ids: Vec<Uuid> = moyennes.iter().map(|m| m.0).collect();
        let classes_de = self
            .copilote_classe_des_eleves(etablissement_id, &ids, jour)
            .await?;

        // ── Élèves en difficulté : la liste nominative (plafonnée), du plus bas au plus haut.
        if let Some(seuil) = difficulte {
            let sous: Vec<&(Uuid, i64)> =
                moyennes.iter().filter(|(_, m)| *m < seuil * 1000).collect();
            let nb = sous.len();
            let servis = nb.min(COPILOTE_PLAFOND_LISTE);
            let autres = nb - servis;
            let noms = self
                .copilote_noms(
                    etablissement_id,
                    &sous.iter().take(servis).map(|m| m.0).collect::<Vec<_>>(),
                )
                .await?;
            let liste: Vec<Value> = sous
                .iter()
                .take(servis)
                .map(|(id, m)| {
                    let (nom, prenom) = noms.get(id).cloned().unwrap_or_default();
                    json!({
                        "eleve_id": id, "nom": nom, "prenom": prenom,
                        "classe": classes_de.get(id).map(|c| c.0.clone()),
                        "moyenne": moyenne_en_nombre(*m),
                        "lien": format!("/web/evaluations/eleves/{id}"),
                    })
                })
                .collect();
            let detail = sous
                .iter()
                .take(5)
                .map(|(id, m)| {
                    let (nom, prenom) = noms.get(id).cloned().unwrap_or_default();
                    match classes_de.get(id) {
                        Some((c, _)) => format!("{prenom} {nom} ({c}) : {}", format_moyenne(*m)),
                        None => format!("{prenom} {nom} : {}", format_moyenne(*m)),
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let mut msg = format!(
                "Élèves de {} dont la moyenne générale ({periode}) est inférieure à {seuil} sur 20{portee_txt} : {nb} sur {n} élève(s) ayant une moyenne.",
                ens.nom_court()
            );
            if !detail.is_empty() {
                msg.push_str(&format!(" Les plus bas : {detail}."));
            }
            if autres > 0 {
                msg.push_str(&format!(
                    " Et {autres} autre(s) élève(s) : ouvrez le suivi des évaluations."
                ));
            }
            return Ok((
                ReponseCopilote::new(
                    intention,
                    question,
                    msg,
                    json!({
                        "perimetre": ens.libelle,
                        "periode": periode,
                        "seuil": seuil,
                        "eleves_avec_moyenne": n,
                        "nb_sous_le_seuil": nb,
                        "eleves": liste,
                        "autres": autres,
                    }),
                ),
                servis as i64,
            ));
        }

        // ── Moyenne du périmètre : un agrégat, sans nom.
        let valeurs: Vec<i64> = moyennes.iter().map(|m| m.1).collect();
        let moyenne = valeurs.iter().sum::<i64>() / n as i64;
        let (min, max) = (valeurs[0], valeurs[n - 1]);
        let tranches = [
            ("moins de 8", 0, 8_000),
            ("de 8 à 10", 8_000, 10_000),
            ("de 10 à 12", 10_000, 12_000),
            ("de 12 à 15", 12_000, 15_000),
            ("15 et plus", 15_000, i64::MAX),
        ];
        let repartition: Vec<Value> = tranches
            .iter()
            .map(|(lib, a, b)| json!({ "tranche": lib, "eleves": valeurs.iter().filter(|v| **v >= *a && **v < *b).count() }))
            .collect();
        let regroupement = par.or(ens.regroupement_par_defaut());
        let paires: Vec<(Uuid, i64)> = moyennes.clone();
        let groupes: Vec<Groupe> = groupes_valeurs(&paires, &classes_de, regroupement)
            .into_iter()
            .filter(|g| g.eleves >= EFFECTIF_MIN_GROUPE)
            .map(|mut g| {
                // `total` porte ici la somme des moyennes : on la ramène à la moyenne du groupe.
                g.total /= g.eleves as i64;
                g
            })
            .collect();
        let mut msg = format!(
            "Moyenne générale de {} ({periode}{portee_txt}) : {} sur 20, calculée sur {n} élève(s) ayant une moyenne ; de {} à {}.",
            ens.nom_court(),
            format_moyenne(moyenne),
            format_moyenne(min),
            format_moyenne(max),
        );
        if groupes.len() > 1 {
            msg.push_str(" Par groupe");
            msg.push_str(&phrase_groupes(&groupes, |g| {
                format!("{} {}", g.libelle, format_moyenne(g.total))
            }));
            msg.push('.');
        }
        Ok((
            ReponseCopilote::new(
                intention,
                question,
                msg,
                json!({
                    "perimetre": ens.libelle,
                    "periode": periode,
                    "eleves_avec_moyenne": n,
                    "moyenne": moyenne_en_nombre(moyenne),
                    "minimum": moyenne_en_nombre(min),
                    "maximum": moyenne_en_nombre(max),
                    "repartition": repartition,
                    "regroupement": nom_regroupement(regroupement),
                    "groupes": groupes.iter().map(|g| json!({
                        "libelle": g.libelle, "eleves": g.eleves, "moyenne": moyenne_en_nombre(g.total),
                    })).collect::<Vec<_>>(),
                }),
            ),
            1,
        ))
    }

    // ───────────────────────────── Impayés ─────────────────────────────

    #[allow(clippy::too_many_arguments)]
    async fn copilote_impayes(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        perimetre: &Perimetre,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        // DI-01 (D-017) ; DI-06 : un compteur et un montant, aucun nom de famille tant que le port de lecture du
        // socle 24 (confidentialité de foyer) n'existe pas.
        if !self
            .a_action_etablissement(etablissement_id, acteur, role, Action::FacturationLire)
            .await?
        {
            return Ok((ReponseCopilote::refus("impayes", question), 0));
        }
        // Périmètre : les élèves du niveau ou de la classe, sans restriction de portée (aucun nom n'est rendu).
        let ens = match self
            .copilote_ensemble(etablissement_id, question, perimetre, jour, &None, false)
            .await?
        {
            Ok(e) => e,
            Err(r) => return Ok((r, 0)),
        };
        let concernees: Option<HashSet<Uuid>> = match &ens.eleves {
            None => None,
            Some(eleves) => {
                let mut tx = TenantTx::begin(self.pool(), etablissement_id)
                    .await
                    .map_err(db)?;
                let rows: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT DISTINCT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = ANY($2)",
                )
                .bind(etablissement_id)
                .bind(eleves)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                Some(rows.into_iter().map(|(f,)| f).collect())
            }
        };
        let factures: Option<Vec<Uuid>> = concernees.map(|c| c.into_iter().collect());
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        // Calcul en base sur toutes les factures émises (pas seulement les dernières pièces listées).
        let (nb, reste, nb_foyers) =
            crate::finances::impayes_des_factures(&mut tx, etablissement_id, factures.as_deref())
                .await?;
        tx.commit().await.map_err(db)?;
        // RD-07 : le solde est celui du jour de l'établissement, et la réponse le dit.
        let au = crate::copilote_quotidien::date_fr(jour);
        let (msg, perimetre_txt) = if ens.libelle.is_empty() {
            (
                format!(
                    "Factures non soldées au {au} : {nb} facture(s), reste dû {}.",
                    copilote::format_eur(reste)
                ),
                String::new(),
            )
        } else {
            (
                format!(
                    "Factures non soldées au {au} des familles d'élèves de {} : {nb} facture(s) pour {} foyer(s), reste dû {}. Une facture de fratrie compte pour chaque niveau ou classe concerné.",
                    ens.libelle,
                    nb_foyers,
                    copilote::format_eur(reste)
                ),
                ens.libelle.clone(),
            )
        };
        Ok((
            ReponseCopilote::new(
                "impayes",
                question,
                msg,
                json!({
                    "factures_non_soldees": nb,
                    "reste_du_centimes": reste,
                    "au": jour,
                    "foyers": nb_foyers,
                    "perimetre": perimetre_txt,
                }),
            ),
            1,
        ))
    }
}

// ───────────────────────────── Aides pures (testables sans base) ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mesure {
    Absences,
    Retards,
}

impl Mesure {
    fn intention(self) -> &'static str {
        match self {
            Mesure::Absences => "absences_non_justifiees",
            Mesure::Retards => "retards",
        }
    }
}

/// Un groupe d'une répartition (une classe ou un niveau).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Groupe {
    pub libelle: String,
    /// Nombre d'élèves du groupe (ayant une valeur).
    pub eleves: usize,
    /// Somme des valeurs du groupe ; pour une moyenne, la somme des moyennes puis la moyenne.
    pub total: i64,
}

pub(crate) fn nom_regroupement(r: Option<Regroupement>) -> Option<&'static str> {
    r.map(|r| match r {
        Regroupement::Classe => "classe",
        Regroupement::Niveau => "niveau",
    })
}

fn cle_groupe(code: &str, niveau: Option<Niveau>, par: Regroupement) -> (CleGroupe, String) {
    match par {
        Regroupement::Classe => (
            (niveau.map_or(99, |n| n as u8), code.to_string()),
            code.to_string(),
        ),
        Regroupement::Niveau => match niveau {
            Some(n) => ((n as u8, String::new()), n.libelle().to_string()),
            None => ((99, String::new()), "autres".to_string()),
        },
    }
}

/// Valeurs par élève regroupées par classe ou par niveau (un élève sans classe connue est ignoré).
pub(crate) fn groupes_valeurs(
    valeurs: &[(Uuid, i64)],
    classes_de: &HashMap<Uuid, (String, Option<Niveau>)>,
    par: Option<Regroupement>,
) -> Vec<Groupe> {
    let Some(par) = par else { return Vec::new() };
    let mut m: BTreeMap<CleGroupe, Groupe> = BTreeMap::new();
    for (id, v) in valeurs {
        let Some((code, niveau)) = classes_de.get(id) else {
            continue;
        };
        let (cle, libelle) = cle_groupe(code, *niveau, par);
        let g = m.entry(cle).or_insert(Groupe {
            libelle,
            eleves: 0,
            total: 0,
        });
        g.eleves += 1;
        g.total += v;
    }
    m.into_values().collect()
}

/// Effectifs par classe ou par niveau, y compris les classes sans élève dans la portée (omises).
pub(crate) fn groupes_effectif(
    classes: &[ClasseInfo],
    par_classe: &BTreeMap<Uuid, HashSet<Uuid>>,
    par: Option<Regroupement>,
) -> Vec<Groupe> {
    let Some(par) = par else { return Vec::new() };
    let mut m: BTreeMap<CleGroupe, (Groupe, HashSet<Uuid>)> = BTreeMap::new();
    for c in classes {
        let Some(eleves) = par_classe.get(&c.id).filter(|e| !e.is_empty()) else {
            continue;
        };
        let (cle, libelle) = cle_groupe(&c.code, c.niveau, par);
        let (g, tous) = m.entry(cle).or_insert((
            Groupe {
                libelle,
                eleves: 0,
                total: 0,
            },
            HashSet::new(),
        ));
        tous.extend(eleves.iter().copied());
        g.eleves = tous.len();
    }
    m.into_values().map(|(g, _)| g).collect()
}

/// « : 3A 24, 3B 23… » (au plus [`GROUPES_DANS_LA_PHRASE`] groupes ; le reste est dans les données).
fn phrase_groupes(groupes: &[Groupe], rendre: impl Fn(&Groupe) -> String) -> String {
    if groupes.len() < 2 {
        return String::new();
    }
    let mut s = String::from(" : ");
    s.push_str(
        &groupes
            .iter()
            .take(GROUPES_DANS_LA_PHRASE)
            .map(rendre)
            .collect::<Vec<_>>()
            .join(", "),
    );
    if groupes.len() > GROUPES_DANS_LA_PHRASE {
        s.push_str(&format!(
            " et {} autre(s)",
            groupes.len() - GROUPES_DANS_LA_PHRASE
        ));
    }
    s
}

/// `12345` (millièmes) → `12,35` (deux décimales, arrondi à l'entier le plus proche).
pub(crate) fn format_moyenne(milliemes: i64) -> String {
    let centiemes = (milliemes + 5).div_euclid(10);
    format!(
        "{},{:02}",
        centiemes.div_euclid(100),
        centiemes.rem_euclid(100)
    )
}

/// `12345` (millièmes) → `12.35` (nombre, pour les données).
pub(crate) fn moyenne_en_nombre(milliemes: i64) -> f64 {
    ((milliemes + 5).div_euclid(10)) as f64 / 100.0
}

/// Cycles de la question à ses niveaux (pour les tests et la documentation).
#[allow(dead_code)]
pub(crate) fn niveaux_du_cycle(c: Cycle) -> Vec<Niveau> {
    Niveau::TOUS
        .into_iter()
        .filter(|n| c.contient(*n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn moyennes_lisibles() {
        assert_eq!(format_moyenne(12_345), "12,35");
        assert_eq!(format_moyenne(8_000), "8,00");
        assert_eq!(format_moyenne(9_996), "10,00");
        assert_eq!(format_moyenne(0), "0,00");
        assert_eq!(moyenne_en_nombre(12_345), 12.35);
    }

    #[test]
    fn valeurs_regroupees_par_niveau_et_par_classe() {
        let classes_de: HashMap<Uuid, (String, Option<Niveau>)> = [
            (id(1), ("3A".to_string(), Some(Niveau::Troisieme))),
            (id(2), ("3B".to_string(), Some(Niveau::Troisieme))),
            (id(3), ("4A".to_string(), Some(Niveau::Quatrieme))),
        ]
        .into_iter()
        .collect();
        let valeurs = [(id(1), 14), (id(2), 3), (id(3), 5), (id(4), 99)];
        let niveaux = groupes_valeurs(&valeurs, &classes_de, Some(Regroupement::Niveau));
        // Ordre des niveaux (4e avant 3e) ; l'élève sans classe connue est ignoré.
        assert_eq!(
            niveaux,
            vec![
                Groupe {
                    libelle: "4e".into(),
                    eleves: 1,
                    total: 5
                },
                Groupe {
                    libelle: "3e".into(),
                    eleves: 2,
                    total: 17
                },
            ]
        );
        let classes = groupes_valeurs(&valeurs, &classes_de, Some(Regroupement::Classe));
        assert_eq!(
            classes
                .iter()
                .map(|g| g.libelle.as_str())
                .collect::<Vec<_>>(),
            ["4A", "3A", "3B"]
        );
        assert!(groupes_valeurs(&valeurs, &classes_de, None).is_empty());
    }

    #[test]
    fn effectifs_regroupes_sans_compter_deux_fois() {
        let classes = vec![
            ClasseInfo {
                id: id(10),
                code: "3A".into(),
                niveau: Some(Niveau::Troisieme),
            },
            ClasseInfo {
                id: id(11),
                code: "3B".into(),
                niveau: Some(Niveau::Troisieme),
            },
            ClasseInfo {
                id: id(12),
                code: "3C".into(),
                niveau: Some(Niveau::Troisieme),
            },
        ];
        let mut par_classe: BTreeMap<Uuid, HashSet<Uuid>> = BTreeMap::new();
        par_classe.insert(id(10), [id(1), id(2)].into_iter().collect());
        par_classe.insert(id(11), [id(3)].into_iter().collect());
        // 3C : aucun élève dans la portée, la classe n'apparaît pas.
        let niveau = groupes_effectif(&classes, &par_classe, Some(Regroupement::Niveau));
        assert_eq!(
            niveau,
            vec![Groupe {
                libelle: "3e".into(),
                eleves: 3,
                total: 0
            }]
        );
        let classe = groupes_effectif(&classes, &par_classe, Some(Regroupement::Classe));
        assert_eq!(
            classe
                .iter()
                .map(|g| (g.libelle.as_str(), g.eleves))
                .collect::<Vec<_>>(),
            [("3A", 2), ("3B", 1)]
        );
    }

    #[test]
    fn la_phrase_de_repartition_est_bornee() {
        let g = |i: usize| Groupe {
            libelle: format!("C{i}"),
            eleves: 1,
            total: 1,
        };
        let beaucoup: Vec<Groupe> = (0..15).map(g).collect();
        let s = phrase_groupes(&beaucoup, |g| g.libelle.clone());
        assert!(
            s.starts_with(" : C0, C1") && s.ends_with("et 3 autre(s)"),
            "{s}"
        );
        // Un seul groupe : pas de répartition.
        assert_eq!(phrase_groupes(&[g(0)], |g| g.libelle.clone()), "");
    }

    #[test]
    fn un_cycle_regroupe_ses_niveaux() {
        assert_eq!(
            niveaux_du_cycle(Cycle::Cycle4),
            vec![Niveau::Cinquieme, Niveau::Quatrieme, Niveau::Troisieme]
        );
        assert_eq!(niveaux_du_cycle(Cycle::College).len(), 4);
        assert_eq!(niveaux_du_cycle(Cycle::Lycee).len(), 3);
    }
}
