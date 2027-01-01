//! Comptes protégés (socle 24, F15) : familles du personnel (d'office, réglable) et comptes désignés par la direction.
//! Leur consultation exige un **motif**, est journalisée et signalée à ceux qui lisent le journal. Un personnel qui
//! consulte le compte de sa propre famille est signalé de la même façon.

use ent_auth::{Action, Role};
use ent_types::finances::{CompteProtegeDto, ProtectionCompteBody, ProtectionsDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{conflit, db, invalide};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};

pub(crate) const MSG_MOTIF_REQUIS: &str = "Compte protégé : indiquez le motif de la consultation.";

/// La famille de ce foyer compte-t-elle un membre du personnel de l'établissement ?
async fn famille_du_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<bool, EntDbError> {
    let membres: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT user_id, role FROM ent_membership WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
    let mut personnel: Vec<Uuid> = membres
        .into_iter()
        .filter(|(_, r)| Role::parse(r).is_some_and(Role::is_staff))
        .map(|(u, _)| u)
        .collect();
    personnel.sort_unstable();
    personnel.dedup();
    let (oui,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM unnest($3::uuid[]) u WHERE public.ent_fin_foyer_de_l_acteur($1, u, $2))",
    )
    .bind(etab)
    .bind(foyer)
    .bind(&personnel)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(oui)
}

async fn reglage(conn: &mut PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
    let r: Option<(bool,)> = sqlx::query_as(
        "SELECT familles_personnel FROM ent_fin_protection_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.is_none_or(|r| r.0))
}

impl PgEnt {
    /// À appeler avant de montrer un compte : refuse sans motif un compte protégé, trace et signale la consultation
    /// d'un compte protégé ou de sa propre famille. La trace est écrite dans la transaction de l'appelant.
    pub(crate) async fn garder_consultation_compte(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
        foyer: Uuid,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        let (designe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_compte_protege
                             WHERE etablissement_id = $1 AND compte_id = $2 AND leve_le IS NULL)",
        )
        .bind(etab)
        .bind(compte)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let (sien,): (bool,) =
            sqlx::query_as("SELECT public.ent_fin_foyer_de_l_acteur($1, $2, $3)")
                .bind(etab)
                .bind(actor)
                .bind(foyer)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        let protege = designe
            || (reglage(conn, etab).await? && famille_du_personnel(conn, etab, foyer).await?);
        if !protege && !sien {
            return Ok(());
        }
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if protege && !sien && motif.is_none() {
            return Err(conflit(MSG_MOTIF_REQUIS));
        }
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif de 300 caractères au maximum"));
        }
        let mut acte = Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Comptes,
            "compte.consulter_protege",
            "compte",
        )
        .objet(compte)
        .compte(compte)
        .detail(if sien {
            "compte de sa propre famille"
        } else {
            "compte protégé"
        });
        if let Some(m) = motif {
            acte = acte.motif(m);
        }
        journaliser_tx(conn, &acte).await?;
        let mut lecteurs = self
            .porteurs_du_droit_conn(conn, etab, Action::FacturationJournal)
            .await?;
        lecteurs.retain(|u| *u != actor);
        // Une alerte par personne, par compte et par jour.
        let (jour,): (chrono::NaiveDate,) = sqlx::query_as("SELECT public.ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        notifier_comptes(
            conn,
            &Avis {
                etablissement_id: etab,
                kind: "facturation.consultation_protegee",
                titre: "Consultation d'un compte protégé",
                corps: "Un compte protégé ou lié à la personne qui le consulte vient d'être ouvert. Voyez le journal financier.",
                eleve_id: None,
                objet_id: compte,
                cle: format!("fin-protege:{compte}:{actor}:{jour}"),
            },
            &lecteurs,
        )
        .await?;
        Ok(())
    }

    /// Les comptes désignés et le réglage des familles du personnel.
    pub async fn protections_comptes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ProtectionsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let familles_personnel = reglage(&mut tx, etab).await?;
        let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT p.compte_id, COALESCE(c.libelle_facturation, 'Compte sans nom'), p.motif
               FROM ent_fin_compte_protege p
               LEFT JOIN ent_fin_compte c ON c.etablissement_id = p.etablissement_id AND c.id = p.compte_id
              WHERE p.etablissement_id = $1 AND p.leve_le IS NULL ORDER BY 2, 1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ProtectionsDto {
            familles_personnel,
            comptes: lignes
                .into_iter()
                .map(|(compte_id, libelle, motif)| CompteProtegeDto {
                    compte_id,
                    libelle,
                    motif,
                })
                .collect(),
        })
    }

    /// Désigne, lève une protection, ou règle la protection d'office des familles du personnel.
    pub async fn regler_protection_compte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProtectionCompteBody,
    ) -> Result<ProtectionsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        if let Some(v) = b.familles_personnel {
            sqlx::query(
                "INSERT INTO ent_fin_protection_reglage (etablissement_id, familles_personnel) VALUES ($1, $2)
                 ON CONFLICT (etablissement_id) DO UPDATE SET familles_personnel = $2, maj_le = now()",
            )
            .bind(etab)
            .bind(v)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "compte.protection_reglage",
                    "reglage",
                )
                .detail(if v {
                    "familles du personnel protégées"
                } else {
                    "familles du personnel non protégées"
                }),
            )
            .await?;
        }
        if let Some(compte) = b.compte_id {
            let (existe,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_fin_compte WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(compte)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
            }
            let motif = b.motif.trim();
            if b.protege {
                if motif.is_empty() || motif.chars().count() > 300 {
                    return Err(invalide(
                        "motif de la protection obligatoire (300 caractères)",
                    ));
                }
                sqlx::query(
                    "INSERT INTO ent_fin_compte_protege (id, etablissement_id, compte_id, motif, pose_par)
                     VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (etablissement_id, compte_id) WHERE leve_le IS NULL DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(compte)
                .bind(motif)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            } else {
                sqlx::query(
                    "UPDATE ent_fin_compte_protege SET leve_par = $3, leve_le = now()
                      WHERE etablissement_id = $1 AND compte_id = $2 AND leve_le IS NULL",
                )
                .bind(etab)
                .bind(compte)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    if b.protege {
                        "compte.proteger"
                    } else {
                        "compte.deproteger"
                    },
                    "compte",
                )
                .objet(compte)
                .compte(compte),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.protections_comptes_for_actor(etab, actor, role).await
    }
}
