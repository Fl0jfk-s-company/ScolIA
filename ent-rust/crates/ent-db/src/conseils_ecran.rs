//! Socle 23 : lectures des écrans des conseils de classe (accueil, fiche d'un conseil) au-dessus des gestes B1 à B4.
//!
//! * l'accueil montre tous les conseils à qui planifie, et les siens seulement à un acteur (président, secrétaire,
//!   participant, délégué de la présidence) ;
//! * les élèves (moyenne, absences) ne sont lisibles que des acteurs du conseil : qui planifie sans y participer voit
//!   la date, la salle et les participants, jamais une note ;
//! * une école qui n'a rien réglé reçoit les mentions habituelles, qu'elle modifie ensuite.

use crate::evaluations::db;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::conseils::*;
use uuid::Uuid;

/// Mentions posées à la première ouverture : (code, libellé, nature).
const MENTIONS_HABITUELLES: [(&str, &str, &str); 5] = [
    ("felicitations", "Félicitations", "distinction"),
    ("complement", "Compliments", "distinction"),
    ("encouragements", "Encouragements", "distinction"),
    ("mise_en_garde_travail", "Mise en garde (travail)", "mise_en_garde"),
    ("mise_en_garde_conduite", "Mise en garde (conduite)", "mise_en_garde"),
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(sqlx::FromRow)]
struct LigneResume {
    id: Uuid,
    classe: String,
    periode: String,
    debut: DateTime<Utc>,
    debut_local: String,
    salle: Option<String>,
    president: Option<String>,
    etat: String,
}

impl From<LigneResume> for ConseilResumeDto {
    fn from(l: LigneResume) -> Self {
        ConseilResumeDto {
            id: l.id,
            classe: l.classe,
            periode: l.periode,
            debut: l.debut,
            debut_local: l.debut_local,
            salle: l.salle,
            president: l.president.unwrap_or_default(),
            etat: l.etat,
        }
    }
}

/// `$2` : fuseau.
const SELECT_RESUME: &str = "SELECT c.id, cl.code AS classe, p.libelle AS periode, c.debut, \
        to_char(c.debut AT TIME ZONE $2, 'DD/MM/YYYY HH24:MI') AS debut_local, s.libelle AS salle, \
        u.display_name AS president, c.etat \
   FROM cns_conseil c \
   JOIN ent_classe cl ON cl.id = c.classe_id AND cl.etablissement_id = c.etablissement_id \
   JOIN ent_periode p ON p.id = c.periode_id AND p.etablissement_id = c.etablissement_id \
   LEFT JOIN ent_salle s ON s.id = c.salle_id AND s.etablissement_id = c.etablissement_id \
   LEFT JOIN ent_user u ON u.id = c.president_user_id \
  WHERE c.etablissement_id = $1";

fn choix(v: Vec<(Uuid, String)>) -> Vec<ChoixDto> {
    v.into_iter().map(|(id, libelle)| ChoixDto { id, libelle }).collect()
}

impl PgEnt {
    /// Jour et heure saisis à l'heure de l'établissement, en instant.
    pub async fn cns_instant(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        heure: NaiveTime,
    ) -> Result<DateTime<Utc>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        sqlx::query_scalar("SELECT ($1::timestamp AT TIME ZONE $2)")
            .bind(jour.and_time(heure))
            .bind(fuseau)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)
    }

    async fn cns_peut(&self, etab: Uuid, actor: Uuid, role: &str, action: Action) -> Result<bool, EntDbError> {
        match self.fin_exiger(etab, actor, role, action).await {
            Ok(()) => Ok(true),
            Err(EntDbError::Forbidden) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Une école sans aucune mention (même archivée) reçoit les mentions habituelles.
    async fn cns_assurer_mentions(&self, etab: Uuid, maintenant: DateTime<Utc>) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Deux premières ouvertures simultanées : une seule pose les mentions.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cns_mentions:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (existe,): (bool,) =
            sqlx::query_as("SELECT EXISTS (SELECT 1 FROM cns_mention_type WHERE etablissement_id = $1)")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if !existe {
            for (ordre, (code, libelle, nature)) in MENTIONS_HABITUELLES.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO cns_mention_type (id, etablissement_id, code, libelle, nature, imprimee, ordre, cree_le, modifie_le) \
                     VALUES ($1,$2,$3,$4,$5,TRUE,$6,$7,$7)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(code)
                .bind(libelle)
                .bind(nature)
                .bind(ordre as i16 + 1)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)
    }

    async fn cns_mentions(&self, etab: Uuid) -> Result<Vec<MentionTypeDto>, EntDbError> {
        #[derive(sqlx::FromRow)]
        struct L {
            id: Uuid,
            code: String,
            libelle: String,
            nature: String,
            imprimee: bool,
            ordre: i16,
            regle_moyenne_min: Option<f64>,
            regle_aucune_sous: Option<f64>,
            regle_absences_nj_max: Option<i16>,
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<L> = sqlx::query_as(
            "SELECT id, code, libelle, nature, imprimee, ordre, regle_moyenne_min::float8 AS regle_moyenne_min, \
                    regle_aucune_sous::float8 AS regle_aucune_sous, regle_absences_nj_max \
               FROM cns_mention_type WHERE etablissement_id = $1 AND archive_le IS NULL ORDER BY ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|x| MentionTypeDto {
                id: x.id,
                code: x.code,
                libelle: x.libelle,
                nature: x.nature,
                imprimee: x.imprimee,
                ordre: x.ordre,
                regle_moyenne_min: x.regle_moyenne_min,
                regle_aucune_sous: x.regle_aucune_sous,
                regle_absences_nj_max: x.regle_absences_nj_max,
                archivee: false,
            })
            .collect())
    }

    async fn cns_personnel(&self, etab: Uuid) -> Result<Vec<ChoixDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT u.id, u.display_name FROM ent_membership m JOIN ent_user u ON u.id = m.user_id \
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') ORDER BY u.display_name, u.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(choix(l))
    }

    /// Accueil des conseils de classe.
    pub async fn conseils_accueil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<AccueilConseilsDto, EntDbError> {
        let peut_planifier = self.cns_peut(etab, actor, role, Action::ConseilsPlanifier).await?;
        let peut_parametrer = self.cns_peut(etab, actor, role, Action::ConseilsParametrer).await?;
        let prepare = self.cns_peut(etab, actor, role, Action::ConseilsPreparer).await?;
        let tient = self.cns_peut(etab, actor, role, Action::ConseilsTenir).await?;
        if !(peut_planifier || prepare || tient) {
            return Err(EntDbError::Forbidden);
        }
        self.cns_assurer_mentions(etab, maintenant).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let filtre = if peut_planifier {
            ""
        } else {
            " AND (c.president_user_id = $3 OR c.secretaire_user_id = $3 \
               OR EXISTS (SELECT 1 FROM cns_participant x WHERE x.etablissement_id = c.etablissement_id \
                           AND x.conseil_id = c.id AND x.user_id = $3) \
               OR EXISTS (SELECT 1 FROM cns_delegation d WHERE d.etablissement_id = c.etablissement_id \
                           AND (d.conseil_id = c.id OR d.serie_id = c.serie_id) AND d.delegue_user_id = $3))"
        };
        let sql = format!("{SELECT_RESUME}{filtre} ORDER BY c.debut DESC, cl.code LIMIT 500");
        let mut q = sqlx::query_as::<_, LigneResume>(&sql).bind(etab).bind(&fuseau);
        if !peut_planifier {
            q = q.bind(actor);
        }
        let conseils = q.fetch_all(&mut *tx).await.map_err(db)?;
        let (mut classes, mut periodes, mut salles) = (Vec::new(), Vec::new(), Vec::new());
        if peut_planifier {
            classes = sqlx::query_as(
                "SELECT c.id, c.code FROM ent_classe c JOIN ent_annee_scolaire a ON a.id = c.annee_id \
                    AND a.etablissement_id = c.etablissement_id \
                  WHERE c.etablissement_id = $1 AND a.courante AND c.archivee_le IS NULL ORDER BY c.code",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            periodes = sqlx::query_as(
                "SELECT p.id, p.libelle FROM ent_periode p JOIN ent_annee_scolaire a ON a.id = p.annee_id \
                    AND a.etablissement_id = p.etablissement_id \
                  WHERE p.etablissement_id = $1 AND a.courante ORDER BY p.date_debut, p.libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            salles = sqlx::query_as(
                "SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif ORDER BY libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        drop(tx);
        let personnel = if peut_planifier { self.cns_personnel(etab).await? } else { Vec::new() };
        let mentions = if peut_parametrer { self.cns_mentions(etab).await? } else { Vec::new() };
        Ok(AccueilConseilsDto {
            conseils: conseils.into_iter().map(Into::into).collect(),
            peut_planifier,
            peut_parametrer,
            classes: choix(classes),
            periodes: choix(periodes),
            salles: choix(salles),
            personnel,
            mentions,
        })
    }

    /// Fiche d'un conseil : participants, et élèves pour les seuls acteurs.
    pub async fn conseil_fiche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheConseilDto, EntDbError> {
        let peut_planifier = self.cns_peut(etab, actor, role, Action::ConseilsPlanifier).await?;
        let peut_deleguer = self.cns_peut(etab, actor, role, Action::ConseilsDeleguer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // `lit_les_eleves` : les acteurs, et le secrétaire de séance (il émarge et rédige) même s'il n'enseigne pas à la
        // classe ; lui ne lit ni ne dépose d'avis.
        let (acteur, preside, lit_les_eleves) = match self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, id, maintenant)
            .await
        {
            Ok((_, preside)) => (true, preside, true),
            Err(EntDbError::Forbidden) => {
                match self.exiger_seance(&mut tx, etab, actor, role, id, false, maintenant).await {
                    Ok(_) => (false, false, true),
                    Err(EntDbError::Forbidden) if peut_planifier => (false, false, false),
                    Err(e) => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let resume: LigneResume = sqlx::query_as(&format!("{SELECT_RESUME} AND c.id = $3"))
            .bind(etab)
            .bind(&fuseau)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (classe_id, periode_id, designe, serie, secretaire_id, secretaire): (
            Uuid,
            Uuid,
            Uuid,
            Option<Uuid>,
            Option<Uuid>,
            Option<String>,
        ) = sqlx::query_as(
            "SELECT c.classe_id, c.periode_id, c.president_user_id, c.serie_id, c.secretaire_user_id, u.display_name \
               FROM cns_conseil c LEFT JOIN ent_user u ON u.id = c.secretaire_user_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (rouvert_jusqu_au, rouvert_eleves): (Option<String>, Vec<Uuid>) = sqlx::query_as(
            "SELECT to_char(rouvert_jusqu_au AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY à HH24:MI'), rouvert_eleves \
               FROM cns_conseil WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let president =
            crate::conseils_b2::president_a(&mut tx, etab, id, designe, serie, maintenant).await?;
        let (president_nom,): (String,) = sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(president)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let participants: Vec<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT p.user_id, u.display_name, p.role, p.presence FROM cns_participant p \
               JOIN ent_user u ON u.id = p.user_id \
              WHERE p.etablissement_id = $1 AND p.conseil_id = $2 ORDER BY u.display_name, p.role",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut eleves: Vec<(Uuid, String)> = Vec::new();
        if lit_les_eleves {
            let jour = crate::conseils_b1::date_arret(&mut tx, etab, periode_id, classe_id)
                .await?
                .unwrap_or_else(|| resume.debut.date_naive());
            eleves = sqlx::query_as(
                "SELECT e.id, e.nom || ' ' || e.prenom FROM ent_eleve e WHERE e.etablissement_id = $1 AND EXISTS ( \
                    SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = e.id AND a.classe_id = $2 \
                       AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)) \
                  ORDER BY e.nom, e.prenom, e.id",
            )
            .bind(etab)
            .bind(classe_id)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Le conseil porte sur une période de l'année, la moyenne se calcule sur la période de notes qui la sert.
        let periode_de_notes: Option<Uuid> = sqlx::query_scalar(
            "SELECT n.id FROM ent_note_periode n WHERE n.etablissement_id = $1 \
                AND ent_periode_de_note_pour_classe($1, n.id, $2) = $3 \
              ORDER BY (n.periode_id = $3) DESC, n.date_debut LIMIT 1",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(periode_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let mut lignes = Vec::new();
        if let Some(periode_de_notes) = periode_de_notes.filter(|_| !eleves.is_empty()) {
            let calc = self.eva_calculer_classe(etab, classe_id, periode_de_notes, true).await?;
            let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
            let compteurs = self
                .eva_compteurs_vs(etab, &ids, calc.periode.date_debut, calc.periode.date_fin)
                .await?;
            for (eleve_id, nom) in eleves.drain(..) {
                let (absences, absences_non_justifiees, retards) =
                    compteurs.get(&eleve_id).copied().unwrap_or_default();
                lignes.push(EleveConseilDto {
                    eleve_id,
                    nom,
                    moyenne_generale: calc.generales.get(&eleve_id).map(|x| x.valeur()),
                    absences,
                    absences_non_justifiees,
                    retards,
                });
            }
        }
        lignes.extend(eleves.into_iter().map(|(eleve_id, nom)| EleveConseilDto {
            eleve_id,
            nom,
            moyenne_generale: None,
            absences: 0,
            absences_non_justifiees: 0,
            retards: 0,
        }));
        self.cns_assurer_mentions(etab, maintenant).await?;
        let mentions = self.cns_mentions(etab).await?;
        let personnel = if peut_planifier || peut_deleguer {
            self.cns_personnel(etab).await?
        } else {
            Vec::new()
        };
        let mut conseil: ConseilResumeDto = resume.into();
        conseil.president = president_nom;
        Ok(FicheConseilDto {
            conseil,
            classe_id,
            periode_id,
            periode_de_notes_id: periode_de_notes,
            president_user_id: president,
            secretaire,
            participants: participants
                .into_iter()
                .map(|(user_id, nom, role, presence)| ParticipantNommeDto { user_id, nom, role, presence })
                .collect(),
            eleves: lignes,
            mentions,
            personnel,
            peut_planifier,
            peut_deleguer,
            peut_preparer: acteur,
            rouvert_jusqu_au,
            rouvert_eleves,
            preside,
            secretaire_de_seance: secretaire_id == Some(actor),
            moi: actor,
        })
    }
}
