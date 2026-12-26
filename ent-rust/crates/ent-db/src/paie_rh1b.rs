//! Socle 49 (paie), lot RH1b (`docs/socles/49_PAIE.md` §10, §22, §25 ; RHP-110, RHP-111) : les pièces attendues par type de
//! contrat, les pièces déposées au dossier du salarié, la complétude, et « mon dossier » pour le salarié lui-même.
//!
//! * une pièce est un **document du socle 7** (domaine « rh », sujet = l'agent du salarié, ni brouillon ni annulé) : la brique
//!   garde le lien, la nature (liste fermée, **ni pièce médicale ni pièce disciplinaire**) et les dates de validité ;
//! * déposer une pièce d'une nature déjà présente **remplace** l'ancienne (qui reste tracée, retirée) ; une seule pièce active
//!   par nature ; un document ne sert qu'une fois ;
//! * droits (§22.1) : `rh.parametrer` (pièces attendues), `rh.dossier.gerer` (dépôt, retrait), `rh.dossier.lire` (dossier et
//!   complétude) ; la lecture du dossier par un gestionnaire est **journalisée** ;
//! * « mon dossier » : le salarié lit SON dossier, **sans aucun identifiant en paramètre** (§22.2) : le compte mène à la
//!   personne, à l'agent puis au salarié ; jamais celui d'un autre ;
//! * le type de contrat est **tiré du contrat** (RH2a), jamais fourni par l'appelant : « complet » ne se contourne pas.
//!
//! Dates : le jour courant est un **argument** (jamais l'horloge du serveur, garde `jour_utc_interdit`).

use crate::internat_nuit::{db, refus};
use crate::paie_rh1::{journaliser, journaliser_detail};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub const TYPES_CONTRAT: [&str; 5] = ["cdi", "cdd", "alternance", "vacation", "autre"];
pub const NATURES_PIECE: [&str; 10] = [
    "identite",
    "titre_sejour",
    "carte_vitale",
    "rib",
    "diplome",
    "casier_b3",
    "justificatif_domicile",
    "contrat_signe",
    "photo_identite",
    "attestation_formation",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn controler_type(t: &str) -> Result<(), EntDbError> {
    if TYPES_CONTRAT.contains(&t) {
        Ok(())
    } else {
        Err(refus("type de contrat inconnu"))
    }
}

fn controler_nature(n: &str) -> Result<(), EntDbError> {
    if NATURES_PIECE.contains(&n) {
        Ok(())
    } else {
        Err(refus("nature de pièce inconnue"))
    }
}

async fn attendues(
    conn: &mut PgConnection,
    etab: Uuid,
    type_contrat: &str,
) -> Result<Vec<PieceAttendueDto>, EntDbError> {
    let l: Vec<(String, bool)> = sqlx::query_as(
        "SELECT nature_piece, obligatoire FROM ent_rh_piece_attendue \
          WHERE etablissement_id = $1 AND type_contrat = $2 ORDER BY nature_piece",
    )
    .bind(etab)
    .bind(type_contrat)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(nature_piece, obligatoire)| PieceAttendueDto {
            nature_piece,
            obligatoire,
        })
        .collect())
}

/// Type du contrat qui régit le dossier à `jour` : le contrat vivant (préparé, signé, en cours) dont la période contient le
/// jour, sinon le prochain à venir (dossier d'embauche). Jamais fourni par l'appelant : « complet » ne se contourne pas.
async fn type_du_contrat(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    jour: NaiveDate,
) -> Result<String, EntDbError> {
    sqlx::query_scalar(
        "SELECT type_contrat FROM ent_rh_contrat WHERE etablissement_id = $1 AND salarie_id = $2 \
            AND etat IN ('prepare', 'signe', 'en_cours') AND (au IS NULL OR au >= $3) \
            AND (fin_le IS NULL OR fin_le >= $3) \
          ORDER BY (du > $3), du LIMIT 1",
    )
    .bind(etab)
    .bind(salarie)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(|| refus("aucun contrat en cours ou à venir : le dossier ne peut pas être évalué"))
}

async fn dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    type_contrat: &str,
    jour: NaiveDate,
) -> Result<DossierDto, EntDbError> {
    let l: Vec<(Uuid, String, Uuid, Option<NaiveDate>, Option<NaiveDate>, DateTime<Utc>)> =
        sqlx::query_as(
            "SELECT id, nature_piece, document_id, valide_du, expire_le, depose_le FROM ent_rh_dossier_piece \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND retiree_le IS NULL ORDER BY nature_piece",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let pieces: Vec<PieceDeposeeDto> = l
        .into_iter()
        .map(
            |(id, nature_piece, document_id, valide_du, expire_le, depose_le)| PieceDeposeeDto {
                id,
                nature_piece,
                document_id,
                valide_du,
                expire_le,
                depose_le,
            },
        )
        .collect();
    let mut manquantes = Vec::new();
    let mut expirees = Vec::new();
    for a in attendues(conn, etab, type_contrat)
        .await?
        .into_iter()
        .filter(|a| a.obligatoire)
    {
        match pieces.iter().find(|p| p.nature_piece == a.nature_piece) {
            None => manquantes.push(a.nature_piece),
            Some(p) if p.expire_le.is_some_and(|e| e < jour) => expirees.push(a.nature_piece),
            Some(p) if p.valide_du.is_some_and(|v| v > jour) => manquantes.push(a.nature_piece),
            Some(_) => {}
        }
    }
    let complet = manquantes.is_empty() && expirees.is_empty();
    Ok(DossierDto {
        salarie_id: salarie,
        type_contrat: type_contrat.to_string(),
        pieces,
        manquantes,
        expirees,
        complet,
    })
}

impl PgEnt {
    /// Remplace la liste des pièces attendues d'un type de contrat (`rh.parametrer`).
    pub async fn rh_parametrer_pieces_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        saisie: &ParametrerPiecesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<PieceAttendueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        controler_type(&saisie.type_contrat)?;
        let mut vues: Vec<&str> = Vec::new();
        for p in &saisie.pieces {
            controler_nature(&p.nature_piece)?;
            if vues.contains(&p.nature_piece.as_str()) {
                return Err(refus("une nature de pièce n'est listée qu'une fois"));
            }
            vues.push(&p.nature_piece);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_rh_piece_attendue WHERE etablissement_id = $1 AND type_contrat = $2",
        )
        .bind(etab)
        .bind(&saisie.type_contrat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for p in &saisie.pieces {
            sqlx::query(
                "INSERT INTO ent_rh_piece_attendue (id, etablissement_id, type_contrat, nature_piece, obligatoire, \
                        cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(&saisie.type_contrat)
            .bind(&p.nature_piece)
            .bind(p.obligatoire)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "pieces_parametrees",
            None,
            None,
            Some(&saisie.type_contrat),
            maintenant,
        )
        .await?;
        let r = attendues(&mut tx, etab, &saisie.type_contrat).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Pièces attendues d'un type de contrat (`rh.dossier.lire` ou `rh.parametrer`).
    pub async fn rh_pieces_attendues_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        type_contrat: &str,
    ) -> Result<Vec<PieceAttendueDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhParametrer)
                .await?;
        }
        controler_type(type_contrat)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = attendues(&mut tx, etab, type_contrat).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Dépose une pièce au dossier (`rh.dossier.gerer`) ; remplace la pièce active de même nature.
    pub async fn rh_deposer_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        saisie: &DeposerPieceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceDeposeeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        controler_nature(&saisie.nature_piece)?;
        if let (Some(d), Some(f)) = (saisie.valide_du, saisie.expire_le) {
            if f < d {
                return Err(refus("la pièce ne peut pas expirer avant d'être valable"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent: Uuid = sqlx::query_scalar(
            "SELECT agent_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // Le document doit être celui de CET agent, du domaine « rh », ni brouillon, ni annulé, ni éliminé, ni refusé,
        // et jamais un bulletin de paie (il n'est pas une pièce du dossier d'embauche).
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_doc_document WHERE etablissement_id = $1 AND id = $2 AND sujet_type = 'agent' \
                AND agent_id = $3 AND domaine = 'rh' AND etat IN ('emis', 'depose', 'accepte', 'verse') \
                AND nature_code <> $4",
        )
        .bind(etab)
        .bind(saisie.document_id)
        .bind(agent)
        .bind(crate::documents::PAIE_BULLETIN.code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(refus(
                "le document doit être un document RH de cet agent, déposé et non annulé",
            ));
        }
        // Remplacement : l'ancienne pièce de même nature est retirée (tracée), jamais effacée.
        let anciennes: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_rh_dossier_piece SET retiree_le = $4, retiree_par_user_id = $5 \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND nature_piece = $3 AND retiree_le IS NULL RETURNING id",
        )
        .bind(etab)
        .bind(salarie)
        .bind(&saisie.nature_piece)
        .bind(maintenant)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for a in anciennes {
            journaliser(
                &mut tx,
                etab,
                actor,
                "piece_retiree",
                Some(salarie),
                Some(a),
                maintenant,
            )
            .await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_dossier_piece (id, etablissement_id, salarie_id, nature_piece, document_id, valide_du, \
                    expire_le, depose_par_user_id, depose_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(&saisie.nature_piece)
        .bind(saisie.document_id)
        .bind(saisie.valide_du)
        .bind(saisie.expire_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d)
                if d.code().as_deref() == Some("23505")
                    && d.constraint() == Some("ent_rh_dossier_piece_active_uq") =>
            {
                crate::internat_nuit::conflit(
                    "une pièce de cette nature vient d'être déposée par une autre personne : rechargez le dossier",
                )
            }
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                crate::internat_nuit::conflit("ce document est déjà au dossier")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "piece_deposee",
            Some(salarie),
            Some(id),
            Some(&saisie.nature_piece),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PieceDeposeeDto {
            id,
            nature_piece: saisie.nature_piece.clone(),
            document_id: saisie.document_id,
            valide_du: saisie.valide_du,
            expire_le: saisie.expire_le,
            depose_le: maintenant,
        })
    }

    /// Retire une pièce du dossier (`rh.dossier.gerer`) ; elle reste tracée.
    pub async fn rh_retirer_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        piece: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_dossier_piece SET retiree_le = $4, retiree_par_user_id = $5 \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND id = $3 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(salarie)
        .bind(piece)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "piece_retiree",
            Some(salarie),
            Some(piece),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dossier et complétude d'un salarié (`rh.dossier.lire`) ; la lecture est journalisée.
    pub async fn rh_dossier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        maintenant: DateTime<Utc>,
        jour: NaiveDate,
    ) -> Result<DossierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let type_contrat = type_du_contrat(&mut tx, etab, salarie, jour).await?;
        let d = dossier(&mut tx, etab, salarie, &type_contrat, jour).await?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "dossier_lu",
            Some(salarie),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// « Mon dossier » : le salarié lit le sien (§22.2), **sans identifiant en paramètre** ; un dossier par employeur.
    pub async fn rh_mon_dossier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<DossierDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_rh_salarie s \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 AND p.user_id = $2 ORDER BY s.cree_le, s.id",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if ids.is_empty() {
            return Err(introuvable());
        }
        let mut r = Vec::new();
        for s in ids {
            let type_contrat = type_du_contrat(&mut tx, etab, s, jour).await?;
            r.push(dossier(&mut tx, etab, s, &type_contrat, jour).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}
