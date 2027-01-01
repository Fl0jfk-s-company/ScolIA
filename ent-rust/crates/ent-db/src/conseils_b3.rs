//! Socle 23, lot B3 « la séance » (`docs/socles/23_BULLETINS.md` §7.4, §7.5, §17.3, BUL-135 à BUL-149).
//!
//! * **BUL-135** ouverture de la séance (`prepare` → `en_seance`) et émargement des participants ;
//! * **BUL-139 à BUL-145** l'examen de chaque élève : appréciation, avis pour l'examen, proposition de passage, de
//!   redoublement (motif pédagogique obligatoire) ou d'orientation, mentions 0 à n ; **proposition du conseil, jamais
//!   décision** (R-B7) ; chaque arrêt est une version, l'historique est en ajout seul ; modifier un examen déjà arrêté
//!   exige un motif ;
//! * **BUL-137** « délégués sortis » : tracé (CE-87), ajout seul ;
//! * **BUL-147** arrêt en lot des élèves sans remarque ; **BUL-149** clôture : refusée tant qu'un élève n'est pas examiné,
//!   puis `tenu` (le verrou de B1 prend le relais) ;
//! * les droits : `conseils.tenir` **et** être le président effectif (délégation comprise) ; le secrétaire de séance
//!   n'ouvre et n'émarge que ; la lecture des examens revient aux mêmes (président effectif et secrétaire) ;
//! * les événements ne portent que des identifiants et des codes, jamais une appréciation ni une mention (R-V17).
//!
//! Hors de ce lot : avis sur les vœux et les spécialités (B4), mentions proposées par les règles (socle 21 : moyennes),
//! bilans de fin de cycle (socle 22), procès-verbal et synthèse des délégués (B4), réouverture motivée.

use crate::conseils_b2::{president_a, Contexte};
use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::conseils::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

const PRESENCES: [&str; 4] = ["present", "distance", "excuse", "absent"];
const AVIS_EXAMEN: [&str; 3] = ["tres_favorable", "favorable", "doit_faire_ses_preuves"];
const PROPOSITIONS: [&str; 4] = ["passage", "redoublement", "orientation", "aucune"];

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn texte_optionnel(
    v: &Option<String>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v {
        None => Ok(None),
        Some(t) => {
            let normalise = t.replace("\r\n", "\n");
            let t = normalise.trim();
            if t.is_empty()
                || t.chars().count() > max
                || t.chars().any(|c| c.is_control() && c != '\n')
            {
                return Err(refus(msg));
            }
            Ok(Some(t.to_string()))
        }
    }
}

pub(crate) struct Seance {
    pub(crate) ctx: Contexte,
}

impl PgEnt {
    /// `conseils.tenir` puis rôle dans la séance : le président effectif, ou le secrétaire quand `president_seul` est faux.
    /// Verrouille le conseil en partage ; l'état lu ne bouge plus jusqu'à la fin de la transaction.
    pub(crate) async fn exiger_seance(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        president_seul: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<Seance, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsTenir)
            .await?;
        let (classe_id, periode_id, debut, etat, designe, serie, secretaire): (
            Uuid,
            Uuid,
            DateTime<Utc>,
            String,
            Uuid,
            Option<Uuid>,
            Option<Uuid>,
        ) = sqlx::query_as(
            "SELECT classe_id, periode_id, debut, etat, president_user_id, serie_id, secretaire_user_id \
               FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let president = president_a(&mut *tx, etab, conseil, designe, serie, maintenant).await?;
        if !(president == actor || (!president_seul && secretaire == Some(actor))) {
            return Err(EntDbError::Forbidden);
        }
        Ok(Seance {
            ctx: Contexte {
                classe_id,
                periode_id,
                debut,
                etat,
            },
        })
    }

    fn exiger_en_seance(s: &Seance) -> Result<(), EntDbError> {
        if matches!(s.ctx.etat.as_str(), "en_seance" | "reouvert") {
            Ok(())
        } else {
            Err(conflit("le conseil n'est pas en séance"))
        }
    }

    // ───────────────────────── Ouverture et émargement (BUL-135) ─────────────────────────

    /// Ouvre la séance : `prepare` → `en_seance`. Président effectif ou secrétaire de séance.
    pub async fn ouvrir_seance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsTenir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le verrou en écriture : l'état lu est celui qu'on change.
        sqlx::query("SELECT 1 FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(conseil)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        if s.ctx.etat != "prepare" {
            return Err(conflit(
                "la séance ne s'ouvre que pour un conseil dont la préparation est ouverte",
            ));
        }
        sqlx::query(
            "UPDATE cns_conseil SET etat = 'en_seance', motif_etat_texte = NULL, version = version + 1, \
                    modifie_par = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_SEANCE_OUVERTE,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Émarge un participant (`present`, `distance`, `excuse`, `absent`). Président effectif ou secrétaire.
    pub async fn emarger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &EmargementDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !PRESENCES.contains(&b.presence.as_str()) {
            return Err(refus("présence inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        Self::exiger_en_seance(&s)?;
        let emarge = matches!(b.presence.as_str(), "present" | "distance").then_some(maintenant);
        let n = sqlx::query(
            "UPDATE cns_participant SET presence = $4, emarge_le = $5, modifie_le = $6 \
              WHERE etablissement_id = $1 AND conseil_id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(conseil)
        .bind(b.user_id)
        .bind(&b.presence)
        .bind(emarge)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        if b.confidentialite {
            sqlx::query(
                "UPDATE cns_participant SET confidentialite_le = COALESCE(confidentialite_le, $4) \
                  WHERE etablissement_id = $1 AND conseil_id = $2 AND user_id = $3 \
                    AND role IN ('delegue_parents', 'delegue_eleves')",
            )
            .bind(etab)
            .bind(conseil)
            .bind(b.user_id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Examens (BUL-139 à BUL-145) ─────────────────────────

    /// Arrête (ou modifie) l'examen d'un élève. Une nouvelle version à chaque arrêt, avec son historique ; une
    /// modification d'un examen déjà arrêté porte son motif. Président effectif seulement.
    pub async fn arreter_examen_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &ArretExamenDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ExamenDto, EntDbError> {
        let appreciation = texte_optionnel(
            &b.appreciation_conseil,
            800,
            "appréciation : 800 caractères au plus, sans caractère de contrôle",
        )?;
        let motif_prop = texte_optionnel(
            &b.proposition_motif,
            500,
            "motif de la proposition : 500 caractères au plus",
        )?;
        let motif_modif = texte_optionnel(
            &b.motif_modification,
            500,
            "motif de modification : 500 caractères au plus",
        )?;
        if let Some(a) = &b.avis_examen {
            if !AVIS_EXAMEN.contains(&a.as_str()) {
                return Err(refus("avis pour l'examen : trois libellés fixes (R-B12)"));
            }
        }
        if let Some(p) = &b.proposition_nature {
            if !PROPOSITIONS.contains(&p.as_str()) {
                return Err(refus("proposition inconnue"));
            }
        }
        if (b.proposition_nature.as_deref() == Some("redoublement")) != motif_prop.is_some() {
            return Err(refus(
                "un redoublement proposé porte son motif pédagogique ; les autres propositions n'en portent pas (BUL-145)",
            ));
        }
        let mut mentions = b.mention_type_ids.clone();
        mentions.sort();
        mentions.dedup();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        Self::exiger_en_seance(&s)?;
        if s.ctx.etat == "reouvert" {
            // Réouverture : seuls les élèves désignés, et seulement pendant le délai.
            let (ouvert,): (bool,) = sqlx::query_as(
                "SELECT COALESCE(rouvert_jusqu_au > $3 AND $4 = ANY(rouvert_eleves), false) FROM cns_conseil \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(conseil)
            .bind(maintenant)
            .bind(b.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ouvert {
                return Err(conflit(
                    "la réouverture est échue ou ne porte pas sur cet élève",
                ));
            }
        }
        Self::exiger_eleve_de_la_classe(&mut tx, etab, &s.ctx, b.eleve_id).await?;
        let actives: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cns_mention_type WHERE etablissement_id = $1 AND id = ANY($2) AND archive_le IS NULL",
        )
        .bind(etab)
        .bind(&mentions)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actives != mentions.len() as i64 {
            return Err(refus("mention inconnue ou archivée"));
        }
        let existant: Option<(Uuid, String, i32)> = sqlx::query_as(
            "SELECT id, etat, version FROM cns_examen WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(conseil)
        .bind(b.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if matches!(&existant, Some((_, etat, _)) if etat == "arrete") && motif_modif.is_none() {
            return Err(refus("modifier un examen déjà arrêté exige un motif"));
        }
        let (examen, version) = match existant {
            Some((id, _, v)) => {
                sqlx::query(
                    "UPDATE cns_examen SET etat = 'arrete', appreciation_conseil = $3, avis_examen = $4, \
                            proposition_nature = $5, proposition_motif = $6, version = $7, arrete_par = $8, arrete_le = $9, \
                            modifie_le = $9 WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&appreciation)
                .bind(&b.avis_examen)
                .bind(&b.proposition_nature)
                .bind(&motif_prop)
                .bind(v + 1)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (id, v + 1)
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO cns_examen (id, etablissement_id, conseil_id, eleve_id, etat, appreciation_conseil, avis_examen, \
                            proposition_nature, proposition_motif, version, arrete_par, arrete_le, cree_le, modifie_le) \
                     VALUES ($1,$2,$3,$4,'arrete',$5,$6,$7,$8,1,$9,$10,$10,$10)",
                )
                .bind(id)
                .bind(etab)
                .bind(conseil)
                .bind(b.eleve_id)
                .bind(&appreciation)
                .bind(&b.avis_examen)
                .bind(&b.proposition_nature)
                .bind(&motif_prop)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(|e| match &e {
                    sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                        conflit("cet élève est déjà en cours d'examen : réessayez")
                    }
                    _ => db(e),
                })?;
                (id, 1)
            }
        };
        sqlx::query(
            "DELETE FROM cns_examen_mention WHERE etablissement_id = $1 AND examen_id = $2",
        )
        .bind(etab)
        .bind(examen)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let hist = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO cns_examen_historique (id, etablissement_id, examen_id, version, appreciation_conseil, avis_examen, \
                    proposition_nature, proposition_motif, par_user_id, le, motif) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(hist)
        .bind(etab)
        .bind(examen)
        .bind(version)
        .bind(&appreciation)
        .bind(&b.avis_examen)
        .bind(&b.proposition_nature)
        .bind(&motif_prop)
        .bind(actor)
        .bind(maintenant)
        .bind(&motif_modif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for m in &mentions {
            sqlx::query(
                "INSERT INTO cns_examen_mention (id, etablissement_id, examen_id, mention_type_id, proposee_par_regle) \
                 VALUES ($1,$2,$3,$4,false)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(examen)
            .bind(m)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO cns_examen_historique_mention (id, etablissement_id, historique_id, mention_type_id) \
                 VALUES ($1,$2,$3,$4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(hist)
            .bind(m)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        publier(
            &mut tx,
            etab,
            types::CONSEILS_EXAMEN_ARRETE,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil, "eleve_id": b.eleve_id, "version": version }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let dto = examen_de(&mut tx, etab, conseil, b.eleve_id).await?;
        tx.commit().await.map_err(db)?;
        dto.ok_or_else(introuvable)
    }

    /// Arrête en lot des élèves « sans remarque » : aucune appréciation, mention ni proposition. Les élèves déjà
    /// examinés sont laissés tels quels. Renvoie le nombre d'élèves arrêtés.
    pub async fn arreter_en_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &ArretEnLotDto,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        if b.eleve_ids.len() > 500 {
            return Err(refus("arrêt en lot : 500 élèves au plus"));
        }
        let a_arreter = self
            .lister_non_examines_a(etab, actor, role, conseil, maintenant)
            .await?;
        let mut n = 0;
        for e in &b.eleve_ids {
            if !a_arreter.contains(e) {
                continue;
            }
            self.arreter_examen_a(
                etab,
                actor,
                role,
                conseil,
                &ArretExamenDto {
                    eleve_id: *e,
                    appreciation_conseil: None,
                    avis_examen: None,
                    proposition_nature: None,
                    proposition_motif: None,
                    mention_type_ids: Vec::new(),
                    motif_modification: None,
                },
                maintenant,
            )
            .await?;
            n += 1;
        }
        Ok(n)
    }

    /// Les élèves de la classe (à la date d'arrêt) dont l'examen n'est pas arrêté (BUL-149, aperçu du lot).
    pub async fn lister_non_examines_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        non_examines(&mut tx, etab, conseil, &s.ctx).await
    }

    // ───────────────────────── Délégués sortis (BUL-137) ─────────────────────────

    /// Les délégués sortent ou reviennent pour un élève : tracé en ajout seul (CE-87). Président effectif seulement.
    pub async fn delegues_sortis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &DeleguesSortisDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        Self::exiger_en_seance(&s)?;
        Self::exiger_eleve_de_la_classe(&mut tx, etab, &s.ctx, b.eleve_id).await?;
        sqlx::query(
            "INSERT INTO cns_delegues_sortie (id, etablissement_id, conseil_id, eleve_id, sortis, par_user_id, le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(conseil)
        .bind(b.eleve_id)
        .bind(b.sortis)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // L'état courant vit sur l'examen (brouillon créé au besoin).
        sqlx::query(
            "INSERT INTO cns_examen (id, etablissement_id, conseil_id, eleve_id, delegues_sortis, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$6) \
             ON CONFLICT (etablissement_id, conseil_id, eleve_id) DO UPDATE SET delegues_sortis = EXCLUDED.delegues_sortis, \
                    modifie_le = EXCLUDED.modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(conseil)
        .bind(b.eleve_id)
        .bind(b.sortis)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_DELEGUES_SORTIS,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil, "eleve_id": b.eleve_id, "sortis": b.sortis }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Clôture (BUL-149) ─────────────────────────

    /// Clôture la séance : refusée tant qu'un élève n'est pas examiné (arrêtez-les en lot s'ils n'ont aucune
    /// remarque), puis `en_seance` → `tenu`. Le verrou de B1 prend le relais. Président effectif seulement.
    pub async fn cloturer_seance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsTenir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT 1 FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(conseil)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        if s.ctx.etat != "en_seance" {
            return Err(conflit("seule une séance en cours se clôture"));
        }
        let restants = non_examines(&mut tx, etab, conseil, &s.ctx).await?;
        if !restants.is_empty() {
            return Err(conflit(
                "des élèves ne sont pas examinés : arrêtez-les avant de clôturer la séance",
            ));
        }
        sqlx::query(
            "UPDATE cns_conseil SET etat = 'tenu', tenu_le = $4, motif_etat_texte = NULL, version = version + 1, \
                    modifie_par = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Des bulletins déjà générés ne portent pas ce que le conseil vient d'arrêter : la direction en est avertie.
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_bulletin b WHERE b.etablissement_id = $1 \
                AND ent_periode_de_note_pour_classe($1, b.periode_id, $3) = $2 AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = b.etablissement_id \
                      AND a.eleve_id = b.eleve_id AND a.classe_id = $3))",
        )
        .bind(etab)
        .bind(s.ctx.periode_id)
        .bind(s.ctx.classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            crate::evaluations_bulletin::signaler_bulletins_a_refaire_tx(
                &mut tx,
                etab,
                s.ctx.classe_id,
                s.ctx.periode_id,
                Some(actor),
                maintenant,
            )
            .await?;
        }
        publier(
            &mut tx,
            etab,
            types::CONSEILS_TENU,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Lecture ─────────────────────────

    /// Les examens du conseil, lisibles du président effectif et du secrétaire (acteurs de la séance).
    pub async fn lister_examens_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ExamenDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM cns_examen WHERE etablissement_id = $1 AND conseil_id = $2 ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for e in eleves {
            if let Some(d) = examen_de(&mut tx, etab, conseil, e).await? {
                v.push(d);
            }
        }
        Ok(v)
    }
}

async fn examen_de(
    conn: &mut PgConnection,
    etab: Uuid,
    conseil: Uuid,
    eleve: Uuid,
) -> Result<Option<ExamenDto>, EntDbError> {
    let l: Option<(Uuid, String, Option<String>, Option<String>, Option<String>, Option<String>, bool, i32)> =
        sqlx::query_as(
            "SELECT id, etat, appreciation_conseil, avis_examen, proposition_nature, proposition_motif, delegues_sortis, version \
               FROM cns_examen WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(conseil)
        .bind(eleve)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    let Some((id, etat, appreciation, avis, nature, motif, sortis, version)) = l else {
        return Ok(None);
    };
    let mentions: Vec<Uuid> = sqlx::query_scalar(
        "SELECT mention_type_id FROM cns_examen_mention WHERE etablissement_id = $1 AND examen_id = $2 ORDER BY mention_type_id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(Some(ExamenDto {
        eleve_id: eleve,
        etat,
        appreciation_conseil: appreciation,
        avis_examen: avis,
        proposition_nature: nature,
        proposition_motif: motif,
        mention_type_ids: mentions,
        delegues_sortis: sortis,
        version,
    }))
}

async fn non_examines(
    conn: &mut PgConnection,
    etab: Uuid,
    conseil: Uuid,
    c: &Contexte,
) -> Result<Vec<Uuid>, EntDbError> {
    let jour = crate::conseils_b1::date_arret(&mut *conn, etab, c.periode_id, c.classe_id)
        .await?
        .unwrap_or_else(|| c.debut.date_naive());
    sqlx::query_scalar(
        "SELECT DISTINCT a.eleve_id FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.classe_id = $2 \
            AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) \
            AND NOT EXISTS (SELECT 1 FROM cns_examen x WHERE x.etablissement_id = a.etablissement_id AND x.conseil_id = $4 \
                  AND x.eleve_id = a.eleve_id AND x.etat = 'arrete') \
          ORDER BY 1",
    )
    .bind(etab)
    .bind(c.classe_id)
    .bind(jour)
    .bind(conseil)
    .fetch_all(conn)
    .await
    .map_err(db)
}
