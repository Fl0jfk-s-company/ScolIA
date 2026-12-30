//! Socle 7, lot D9 : **exécuteur de conservation des documents**. Le moteur du socle 27 calcule les échéances et ne
//! propose un sort final que pour une règle validée, sur un lot validé (et visé quand la règle l'exige). Ici : le fait
//! générateur (l'émission), et l'effacement des fichiers d'un document d'un lot exécutable. **Éteint par défaut** : tant
//! que l'établissement ne l'a pas allumé, rien n'est effacé et les lots attendent.

use chrono::NaiveDate;
use ent_auth::Action;
use uuid::Uuid;

use crate::conservation_execution::{ExecuteurSortFinal, PortFuture, Resultat};
use crate::conservation_moteur::FaitGenerateur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;

const CATEGORIE: &str = "doc.document";
const OBJET: &str = "document";

/// Seuls les documents de scolarité (certificats, attestations, courriers). Les autres natures (paie, contrats, conventions de
/// stage, pièces et courriers financiers) ont leurs propres durées légales et ne passent pas par ici.
const CONCERNES: &str =
    "d.categorie_conservation = 'scolarite_attestation' AND d.domaine = 'scolarite'";

/// Les fichiers d'un document que nul autre document ne partage : versions, exemplaires, et ce que sa signature a produit
/// (PDF signé, dossier de preuve, scans et tracés).
const FICHIERS: &str = "SELECT DISTINCT f.cle_objet FROM (
        SELECT cle_objet FROM ent_doc_version WHERE etablissement_id = $1 AND document_id = $2
        UNION ALL
        SELECT x.cle_objet FROM ent_doc_exemplaire x
          JOIN ent_doc_version v ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
         WHERE v.etablissement_id = $1 AND v.document_id = $2
        UNION ALL
        SELECT unnest(ARRAY[c.pdf_signe_cle_objet, c.preuve_cle_objet]) FROM ent_doc_circuit c
         WHERE c.etablissement_id = $1 AND c.document_id = $2
        UNION ALL
        SELECT s.papier_cle_objet FROM ent_doc_signataire s
          JOIN ent_doc_circuit c ON c.etablissement_id = s.etablissement_id AND c.id = s.circuit_id
         WHERE c.etablissement_id = $1 AND c.document_id = $2
        UNION ALL
        SELECT unnest(ARRAY[g.trace_cle_objet, g.papier_cle_objet]) FROM ent_doc_signature g
          JOIN ent_doc_circuit c ON c.etablissement_id = g.etablissement_id AND c.id = g.circuit_id
         WHERE c.etablissement_id = $1 AND c.document_id = $2) f
    WHERE f.cle_objet IS NOT NULL
      AND NOT EXISTS (SELECT 1 FROM ent_doc_version o
                       WHERE o.etablissement_id = $1 AND o.cle_objet = f.cle_objet AND o.document_id <> $2)
      AND NOT EXISTS (SELECT 1 FROM ent_doc_exemplaire x
                        JOIN ent_doc_version o ON o.etablissement_id = x.etablissement_id AND o.id = x.version_id
                       WHERE x.etablissement_id = $1 AND x.cle_objet = f.cle_objet AND o.document_id <> $2)";

struct ExecuteurDocuments<'a>(&'a PgEnt);

impl ExecuteurDocuments<'_> {
    /// `Some(raison)` : document laissé intact. Le document reste verrouillé du contrôle à la fin : un gel ou une annulation
    /// posés entre-temps attendent.
    async fn detruire(
        &self,
        etab: Uuid,
        document: Uuid,
    ) -> Result<Option<&'static str>, EntDbError> {
        let mut tx = TenantTx::begin(self.0.pool(), etab).await?;
        let doc: Option<(String, bool, bool)> = sqlx::query_as(&format!(
            "SELECT d.etat, {CONCERNES},
                    EXISTS (SELECT 1 FROM ent_doc_circuit c
                             WHERE c.etablissement_id = d.etablissement_id AND c.document_id = d.id AND c.etat = 'ouvert')
               FROM ent_doc_document d WHERE d.etablissement_id = $1 AND d.id = $2 FOR UPDATE OF d"
        ))
        .bind(etab)
        .bind(document)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match doc
            .as_ref()
            .map(|(e, concerne, signature)| (e.as_str(), *concerne, *signature))
        {
            None => return Ok(Some("document_introuvable")),
            Some(("elimine", ..)) => return Ok(None),
            Some(("gele", ..)) => return Ok(Some("document_gele")),
            Some((_, false, _)) => return Ok(Some("nature_non_concernee")),
            Some((_, _, true)) => return Ok(Some("signature_en_cours")),
            Some(("emis" | "annule", ..)) => {}
            Some(_) => return Ok(Some("etat_non_admis")),
        }
        let cles: Vec<String> = sqlx::query_scalar(FICHIERS)
            .bind(etab)
            .bind(document)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        // La base d'abord, sans valider : une contrainte qui refuse le fait savoir avant tout effacement. Puis les fichiers : un
        // échec annule la base, le document reste entier pour la base et un lot suivant reprend.
        sqlx::query("SELECT set_config('ent.elimination_documents', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for cle in &cles {
            crate::objets::marquer_objet_supprime(&mut *tx, etab, cle).await?;
        }
        for sql in [
            "DELETE FROM ent_doc_version_donnee WHERE etablissement_id = $1 AND version_id IN
                (SELECT id FROM ent_doc_version WHERE etablissement_id = $1 AND document_id = $2)",
            "UPDATE ent_doc_mise_a_disposition SET retiree_le = now(), retrait_motif = 'document éliminé'
              WHERE etablissement_id = $1 AND retiree_le IS NULL AND document_id = $2",
            "UPDATE ent_doc_document SET etat = 'elimine', maj_le = now() WHERE etablissement_id = $1 AND id = $2",
        ] {
            sqlx::query(sql).bind(etab).bind(document).execute(&mut *tx).await.map_err(db)?;
        }
        for cle in &cles {
            if self.0.objet_existe(cle).await? {
                self.0.objet_supprimer(cle).await?;
            }
        }
        tx.commit().await?;
        Ok(None)
    }
}

impl ExecuteurSortFinal for ExecuteurDocuments<'_> {
    fn executer(
        &self,
        etab: Uuid,
        _categorie: &str,
        sort_final: &str,
        objet_type: &str,
        objet_id: Uuid,
    ) -> PortFuture<'_, Resultat> {
        let admis = objet_type == OBJET && sort_final == "destruction";
        Box::pin(async move {
            if !admis {
                return Err("sort_non_pris_en_charge".to_string());
            }
            match self.detruire(etab, objet_id).await {
                Ok(None) => Ok(Resultat::Detruit),
                Ok(Some(raison)) => Err(raison.to_string()),
                Err(e) => {
                    tracing::warn!("élimination d'un document : {e}");
                    Err("fichier_non_efface".to_string())
                }
            }
        })
    }

    fn subsiste(&self, etab: Uuid, _objet_type: &str, objet_id: Uuid) -> PortFuture<'_, bool> {
        Box::pin(async move {
            let mut tx = TenantTx::begin(self.0.pool(), etab)
                .await
                .map_err(|_| "base".to_string())?;
            let cles: Vec<String> = sqlx::query_scalar(FICHIERS)
                .bind(etab)
                .bind(objet_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(|_| "base".to_string())?;
            for cle in cles {
                if self
                    .0
                    .objet_existe(&cle)
                    .await
                    .map_err(|_| "stockage".to_string())?
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BilanElimination {
    pub faits: usize,
    pub detruits: usize,
    pub refuses: usize,
}

impl PgEnt {
    /// L'effacement des fichiers est-il allumé ? (Droit `conformite.lire`.)
    pub async fn documents_elimination_active(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        self.documents_elimination_lire(etab).await
    }

    async fn documents_elimination_lire(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let actif: Option<bool> = sqlx::query_scalar(
            "SELECT effacement_actif FROM ent_doc_elimination_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(actif.unwrap_or(false))
    }

    /// Allume ou éteint l'effacement. Même droit que la validation des règles de conservation ; écrit au journal des documents.
    pub async fn documents_elimination_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        actif: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationReglesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_doc_elimination_reglage (etablissement_id, effacement_actif, modifie_par_user_id)
             VALUES ($1, $2, $3) ON CONFLICT (etablissement_id)
             DO UPDATE SET effacement_actif = $2, modifie_par_user_id = $3, updated_at = now()",
        )
        .bind(etab)
        .bind(actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::documents_repo::journaliser(
            &mut tx,
            &crate::ref_commun::Acteur {
                etablissement_id: etab,
                user_id: acteur,
                role,
            },
            None,
            None,
            if actif {
                "elimination_allumee"
            } else {
                "elimination_eteinte"
            },
            (None, None),
            None,
            None,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Passage de la tâche de conformité : faits générateurs des documents émis (dès qu'une règle est validée), puis,
    /// **si l'effacement est allumé**, lots exécutables. Un lot en erreur est compté et n'arrête pas les suivants.
    pub async fn documents_elimination_passer(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<BilanElimination, EntDbError> {
        let mut bilan = BilanElimination::default();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Fait générateur : la dernière émission (une correction réémise fait repartir la durée tant que rien n'est calculé).
        let nouveaux: Vec<(Uuid, NaiveDate, Option<Uuid>)> = sqlx::query_as(&format!(
            "SELECT d.id, ent_aujourdhui_etab($1, COALESCE((SELECT max(v.emise_le) FROM ent_doc_version v
                                 WHERE v.etablissement_id = $1 AND v.document_id = d.id), d.cree_le)), d.eleve_id FROM ent_doc_document d
              WHERE d.etablissement_id = $1 AND d.etat IN ('emis', 'annule') AND {CONCERNES}
                AND EXISTS (SELECT 1 FROM cons_regle r WHERE r.etablissement_id = $1 AND r.categorie_code = $2
                             AND r.etat = 'validee')
                AND NOT EXISTS (SELECT 1 FROM cons_echeance e WHERE e.etablissement_id = $1 AND e.categorie_code = $2
                             AND e.objet_type = $3 AND e.objet_id = d.id)
              ORDER BY d.cree_le, d.id LIMIT 500"
        ))
        .bind(etab)
        .bind(CATEGORIE)
        .bind(OBJET)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        for (id, le, eleve_id) in nouveaux {
            let fait = FaitGenerateur {
                categorie: CATEGORIE.into(),
                objet_type: OBJET.into(),
                objet_id: id,
                le,
                eleve_id,
            };
            if self
                .conservation_enregistrer_fait(etab, fait)
                .await?
                .is_some()
            {
                bilan.faits += 1;
            }
        }
        if !self.documents_elimination_lire(etab).await? {
            return Ok(bilan);
        }
        self.conservation_passer_en_intermediaire(etab, jour)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lots: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM cons_lot WHERE etablissement_id = $1 AND categorie_code = $2
                AND (etat IN ('vise', 'en_execution') OR (etat = 'valide' AND NOT visa_exige))",
        )
        .bind(etab)
        .bind(CATEGORIE)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        for lot in lots {
            match self
                .conservation_executer_lot(etab, lot, &ExecuteurDocuments(self))
                .await
            {
                Ok(cr) => {
                    bilan.detruits += cr.detruits;
                    bilan.refuses += cr.refuses;
                }
                Err(e) => {
                    tracing::warn!("lot de documents non exécuté : {e}");
                    bilan.refuses += 1;
                }
            }
        }
        Ok(bilan)
    }
}
