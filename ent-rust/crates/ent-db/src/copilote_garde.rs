//! Socle 30, lot CH0 — correctifs urgents du copilote (DI-01 à DI-07).
//!
//! Aides de lecture du copilote : résolution d'une classe **par identifiant** (DI-07), effectif d'une classe
//! par identifiant (DI-02), journal minimal sans contenu (DI-03). Aucune migration : le journal métier
//! existant (`ent_journal_modif`, domaine `copilote`) reçoit l'intention, le volume et le refus, jamais la
//! question ni la réponse.

use chrono::NaiveDate;
use serde_json::json;
use uuid::Uuid;

use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Domaine du journal métier pour les questions posées au copilote.
pub const DOMAINE_JOURNAL_COPILOTE: &str = "copilote";

/// Plafond d'une liste nominative servie par le copilote (DI-05).
pub const COPILOTE_PLAFOND_LISTE: usize = 50;

/// CH4c : identifiants des capacités du registre qui portent les questions fréquentes. Le copilote n'a **aucun contrôle de droits
/// propre** : les droits exigés sont ceux déclarés par ces capacités (`ent_ia::registre`).
pub const CAP_EFFECTIF: &str = "copilote.effectif.lire";
pub const CAP_ABSENCES: &str = "copilote.absences_a_traiter.lire";
pub const CAP_IMPAYES: &str = "copilote.impayes.compter";
pub const CAP_SANS_COMPTE: &str = "copilote.sans_compte.compter";
pub const CAP_ALERTES_CPE: &str = "copilote.alertes_cpe.compter";
pub const CAP_MOYENNES: &str = "copilote.moyennes.lire";
pub const CAP_APPELS: &str = "copilote.appels.lire";
pub const CAP_EDT: &str = "copilote.edt.lire";
pub const CAP_SALLES: &str = "copilote.salles_libres.lire";
pub const CAP_MENU: &str = "copilote.menu.lire";
pub const CAP_PROGRAMME: &str = "copilote.programme_semaine.lire";
pub const CAP_CLASSE: &str = "copilote.classe.lister";
pub const CAP_EQUIPE: &str = "copilote.equipe.lire";
/// Tâche sans modèle qui regroupe ces capacités (journal IA).
pub const TACHE_QUESTION_FREQUENTE: &str = "question.frequente";

/// CH4c : la capacité du registre qui porte l'intention reconnue (aucune pour l'aide, l'inconnu et le refus des besoins particuliers,
/// qui ne lisent rien).
pub fn capacite_de(intention: &crate::copilote::Intention) -> Option<&'static str> {
    use crate::copilote::Intention as I;
    match intention {
        I::Effectif { .. } => Some(CAP_EFFECTIF),
        I::AbsencesNonJustifiees { .. } | I::Retards { .. } => Some(CAP_ABSENCES),
        I::Moyennes { .. } | I::ElevesEnDifficulte { .. } => Some(CAP_MOYENNES),
        I::Impayes { .. } => Some(CAP_IMPAYES),
        I::SansCompte => Some(CAP_SANS_COMPTE),
        I::AlertesCpe => Some(CAP_ALERTES_CPE),
        I::AppelsManquants => Some(CAP_APPELS),
        I::EmploiDuTemps { .. } => Some(CAP_EDT),
        I::SallesLibres { .. } => Some(CAP_SALLES),
        I::MenuCantine { .. } => Some(CAP_MENU),
        I::ProgrammeSemaine { .. } => Some(CAP_PROGRAMME),
        I::Absents { .. } => Some(CAP_ABSENCES),
        I::ListeEleves { .. } => Some(CAP_CLASSE),
        I::Professeurs { .. } => Some(CAP_EQUIPE),
        I::Coordonnees
        | I::BesoinsParticuliers
        | I::Sante
        | I::CourrierFamilles
        | I::Capacites
        | I::Inconnu => None,
    }
}

/// Exécuteur des lectures du copilote pour l'orchestrateur du cœur IA : il appelle le calcul existant **avec les droits de la personne**
/// (le service recalcule droits et portée) et garde la réponse structurée, que la façade `POST /copilote/ask` rend inchangée.
struct ExecCopilote<'a> {
    ent: &'a PgEnt,
    etab: Uuid,
    user: Uuid,
    role: &'a str,
    question: &'a str,
    jour: NaiveDate,
    reponse: tokio::sync::Mutex<Option<(crate::copilote::ReponseCopilote, i64)>>,
    erreur: tokio::sync::Mutex<Option<EntDbError>>,
}

impl ent_ia::Executeur for ExecCopilote<'_> {
    fn lire<'a>(
        &'a self,
        capacite: &'static ent_ia::Capacite,
    ) -> ent_ia::orchestrateur::VueFuture<'a> {
        Box::pin(async move {
            match self
                .ent
                .copilote_calculer(self.etab, self.user, self.role, self.question, self.jour)
                .await
            {
                Ok((rep, volume)) => {
                    let vue = ent_ia::VueCapacite {
                        capacite: capacite.id,
                        texte: rep.reponse.clone(),
                        lignes: u32::try_from(volume.max(0)).unwrap_or(u32::MAX),
                        tronquee: false,
                    };
                    *self.reponse.lock().await = Some((rep, volume));
                    Ok(vue)
                }
                Err(e) => {
                    *self.erreur.lock().await = Some(e);
                    Err(ent_ia::orchestrateur::ErreurCapacite::Indisponible)
                }
            }
        })
    }
}

/// Issue de la résolution d'une classe citée dans une question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClasseResolue {
    /// Aucune classe de ce code dans l'année en cours.
    Aucune,
    /// Une seule classe : son identifiant et son code.
    Une { id: Uuid, code: String },
    /// Plusieurs classes possibles : liste de choix (identifiant, code, libellé).
    Ambigue(Vec<(Uuid, String, String)>),
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("copilote", e))
}

/// Forme de comparaison d'un code de classe : sans espaces, sans point, en majuscules.
pub fn cle_classe(texte: &str) -> String {
    texte
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_uppercase())
        .collect()
}

impl PgEnt {
    /// CH4c : une question fréquente passe par **l'orchestrateur du cœur IA** : tâche `question.frequente` restreinte à la capacité de
    /// l'intention, décision « sans modèle » (le déterministe répond toujours, R-CH25), budget d'appels et de durée du cœur. Rend la
    /// réponse structurée et le volume servi ; une erreur de service (base, droit) remonte telle quelle.
    pub(crate) async fn copilote_via_orchestrateur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
        capacite_id: &'static str,
    ) -> Result<(crate::copilote::ReponseCopilote, i64), EntDbError> {
        let modele = ent_ia::tache(TACHE_QUESTION_FREQUENTE).ok_or(EntDbError::Domain(
            domain_eleve::DomainError::Infrastructure,
        ))?;
        // La tâche, restreinte à la seule capacité demandée (sous-tranche statique de la liste du registre).
        let rang = modele
            .capacites
            .iter()
            .position(|c| *c == capacite_id)
            .ok_or(EntDbError::Domain(
                domain_eleve::DomainError::Infrastructure,
            ))?;
        let restreinte = ent_ia::Tache {
            capacites: &modele.capacites[rang..=rang],
            ..*modele
        };
        let exec = ExecCopilote {
            ent: self,
            etab,
            user,
            role,
            question,
            jour,
            reponse: tokio::sync::Mutex::new(None),
            erreur: tokio::sync::Mutex::new(None),
        };
        let decision = ent_ia::Decision {
            mode: ent_ia::Mode::SansModele,
            plancher: None,
        };
        let pseudo = ent_ia::Pseudonymiseur::new();
        let garde = ent_ia::Garde {
            pseudo: &pseudo,
            nonce: "00000000000000000000000000000000",
        };
        let _sortie = ent_ia::executer_tache(
            &ent_ia::orchestrateur::Limites::default(),
            &restreinte,
            &decision,
            "",
            &garde,
            &exec,
            &ent_ia::fournisseur::FournisseurNul,
        )
        .await;
        if let Some(e) = exec.erreur.into_inner() {
            return Err(e);
        }
        exec.reponse.into_inner().ok_or(EntDbError::Domain(
            domain_eleve::DomainError::Infrastructure,
        ))
    }

    /// CH4c : la personne détient-elle **tous** les droits que la capacité du registre déclare ? (`quelconque` : à n'importe quelle portée,
    /// la portée fine étant ensuite appliquée par `eleves_autorises`.) Une capacité inconnue refuse.
    pub(crate) async fn copilote_capacite_autorisee(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        capacite_id: &str,
        quelconque: bool,
    ) -> Result<bool, EntDbError> {
        let Some(c) = ent_ia::capacite(capacite_id) else {
            return Ok(false);
        };
        for d in c.droits {
            let ok = if quelconque {
                self.a_action_quelconque(etab, user, role, *d).await?
            } else {
                self.a_action_etablissement(etab, user, role, *d).await?
            };
            if !ok {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Exemples de questions que les droits de la personne permettent (à n'importe quelle portée) : on ne propose pas les
    /// factures à un professeur. Les familles n'en ont aucune, le copilote étant réservé au personnel.
    pub(crate) async fn copilote_exemples(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<&'static str>, EntDbError> {
        if !ent_auth::Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(Vec::new());
        }
        let mut exemples = Vec::new();
        for ligne in crate::copilote::CAPACITES {
            let premiere = ligne.split('?').next().unwrap_or(ligne);
            let ok = match capacite_de(&crate::copilote::analyser(premiere)) {
                Some(c) => {
                    self.copilote_capacite_autorisee(etab, user, role, c, true)
                        .await?
                }
                None => true,
            };
            if ok {
                exemples.push(*ligne);
            }
        }
        Ok(exemples)
    }

    /// DI-07 : classe de l'année contenant `jour`, retrouvée par son **code** exact (ou son libellé complet),
    /// jamais par fragment. Une classe archivée est ignorée. Plusieurs correspondances → choix.
    pub(crate) async fn copilote_resoudre_classe(
        &self,
        etablissement_id: Uuid,
        texte: &str,
        jour: NaiveDate,
    ) -> Result<ClasseResolue, EntDbError> {
        let cle = cle_classe(texte);
        if cle.is_empty() {
            return Ok(ClasseResolue::Aucune);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT c.id, c.code, c.libelle
               FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1
                AND a.date_debut <= $2 AND a.date_fin >= $2
                AND c.archivee_le IS NULL
                AND (upper(regexp_replace(c.code, '[^[:alnum:]]', '', 'g')) = $3
                  OR upper(regexp_replace(c.libelle, '[^[:alnum:]]', '', 'g')) = $3)
              ORDER BY c.code",
        )
        .bind(etablissement_id)
        .bind(jour)
        .bind(&cle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(match rows.len() {
            0 => ClasseResolue::Aucune,
            1 => {
                let (id, code, _) = rows.into_iter().next().expect("une ligne");
                ClasseResolue::Une { id, code }
            }
            _ => ClasseResolue::Ambigue(rows),
        })
    }

    /// RD-06 : un groupe de l'année en cours porte-t-il ce nom (même normalisation que les classes) ?
    pub(crate) async fn copilote_est_un_groupe(
        &self,
        etablissement_id: Uuid,
        texte: &str,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let cle = cle_classe(texte);
        if cle.is_empty() {
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM ent_groupe g
                  JOIN ent_annee_scolaire a ON a.id = g.annee_id AND a.etablissement_id = g.etablissement_id
                 WHERE g.etablissement_id = $1 AND a.date_debut <= $2 AND a.date_fin >= $2
                   AND (upper(regexp_replace(g.code, '[^[:alnum:]]', '', 'g')) = $3
                     OR upper(regexp_replace(g.libelle, '[^[:alnum:]]', '', 'g')) = $3))",
        )
        .bind(etablissement_id)
        .bind(jour)
        .bind(&cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(existe)
    }

    /// DI-03 : trace d'une question posée au copilote. Intention, volume et refus seulement : ni la
    /// question, ni la réponse, ni un nom ne sont écrits. Un échec d'écriture ne bloque pas la réponse
    /// (la lecture est déjà faite) mais est consigné.
    pub(crate) async fn copilote_journaliser(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        intention: &str,
        volume: i64,
        refusee: bool,
    ) {
        let r = async {
            let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle,
                                                 payload, visible_famille, actor_user_id, created_at)
                 VALUES ($1,$2,NULL,$3,$4,$5,$6,false,$7, now())",
            )
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(DOMAINE_JOURNAL_COPILOTE)
            .bind(if refusee { "question_refusee" } else { "question" })
            .bind("Question posée au copilote")
            .bind(json!({ "intention": intention, "volume": volume }))
            .bind(actor_user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            Ok::<(), EntDbError>(())
        }
        .await;
        if let Err(e) = r {
            tracing::warn!("journal du copilote non écrit : {e:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cle_classe;

    #[test]
    fn la_cle_de_classe_ignore_casse_espaces_et_ponctuation() {
        assert_eq!(cle_classe("4 b"), "4B");
        assert_eq!(cle_classe("4.B"), "4B");
        assert_eq!(cle_classe("4B"), cle_classe("4b"));
        assert_ne!(cle_classe("4B"), cle_classe("4"));
        assert_eq!(cle_classe("  "), "");
    }
}
