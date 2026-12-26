//! Socle 49 (paie), lot RH1c (`docs/socles/49_PAIE.md` §10, §22) : les **documents RH** d'un agent, côté gestionnaire.
//!
//! * la liste des documents du dossier RH d'un agent (`rh.dossier.lire`, lecture journalisée), pour que l'écran propose un
//!   choix au lieu d'une référence à saisir ;
//! * le **téléversement** d'un fichier comme document du socle 7 (domaine « rh », sujet = l'agent, sensibilité C3,
//!   `rh.dossier.gerer`) : type du fichier contrôlé par signature binaire, taille plafonnée, objet immuable au registre,
//!   version 1 portée par le document. Aucun nom de fichier n'est conservé ;
//! * les **bulletins de paie** (aussi de domaine « rh » avec l'agent pour sujet) n'en font pas partie : ni listés, ni
//!   comptés dans le plafond, ni rattachables comme pièce ;
//! * le rattachement à une nature de pièce reste `rh_deposer_piece_a` (RH1b) : un document ne sert qu'une fois.
//!
//! Aucun octet en base : le fichier part dans `ent-object`, la version pointe l'objet.

use crate::documents::PAIE_BULLETIN;
use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Plafond de documents RH par agent : au-delà, la saisie est sans doute une erreur (ou un abus).
pub const MAX_DOCUMENTS_RH_PAR_AGENT: i64 = 300;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Intitulé : 1 à 200 caractères, sans caractère de contrôle, jamais vide après rognage.
fn controler_titre(titre: &str) -> Result<String, EntDbError> {
    let t = titre.trim();
    if t.is_empty() || t.chars().count() > 200 || t.chars().any(char::is_control) {
        return Err(refus(
            "l'intitulé du document doit faire 1 à 200 caractères",
        ));
    }
    Ok(t.to_string())
}

/// L'agent du salarié (verrou léger : la ligne existe dans l'établissement).
async fn agent_du_salarie(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar(
        "SELECT agent_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

type LigneDocument = (Uuid, String, String, DateTime<Utc>, Option<String>);

fn dto(l: LigneDocument) -> DocumentRhDto {
    DocumentRhDto {
        id: l.0,
        titre: l.1,
        etat: l.2,
        depose_le: l.3,
        nature_piece: l.4,
    }
}

impl PgEnt {
    /// Documents RH d'un agent (`rh.dossier.lire`) : ni brouillon, ni annulé, ni éliminé, ni refusé ; les plus récents
    /// d'abord (300 au plus). Sans contenu ni nom de fichier. La lecture est journalisée.
    pub async fn rh_documents_agent_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<DocumentRhDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent = agent_du_salarie(&mut tx, etab, salarie).await?;
        let l: Vec<LigneDocument> = sqlx::query_as(
            "SELECT d.id, d.titre, d.etat, d.cree_le, p.nature_piece \
               FROM ent_doc_document d \
               LEFT JOIN ent_rh_dossier_piece p ON p.etablissement_id = d.etablissement_id \
                    AND p.document_id = d.id AND p.retiree_le IS NULL \
              WHERE d.etablissement_id = $1 AND d.sujet_type = 'agent' AND d.agent_id = $2 AND d.domaine = 'rh' \
                AND d.etat IN ('emis', 'depose', 'accepte', 'verse') AND d.nature_code <> $3 \
              ORDER BY d.cree_le DESC, d.id LIMIT 300",
        )
        .bind(etab)
        .bind(agent)
        .bind(PAIE_BULLETIN.code)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "dossier_lu",
            Some(salarie),
            None,
            Some("documents"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(dto).collect())
    }

    /// Téléverse un fichier comme document RH de l'agent (`rh.dossier.gerer`). Le document est déposé (état « depose »,
    /// version 1) ; il n'entre au dossier qu'une fois rattaché à une nature de pièce.
    #[allow(clippy::too_many_arguments)]
    pub async fn rh_televerser_document_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        titre: &str,
        fichier: crate::cahier::FichierDepot,
        maintenant: DateTime<Utc>,
    ) -> Result<DocumentRhDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let titre = controler_titre(titre)?;
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::Document,
                &fichier.nom,
                Some(&fichier.mime_type),
                &fichier.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent = agent_du_salarie(&mut tx, etab, salarie).await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_doc_document WHERE etablissement_id = $1 AND sujet_type = 'agent' \
                AND agent_id = $2 AND domaine = 'rh' AND nature_code <> $3",
        )
        .bind(etab)
        .bind(agent)
        .bind(PAIE_BULLETIN.code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= MAX_DOCUMENTS_RH_PAR_AGENT {
            return Err(conflit(
                "nombre maximal de documents RH atteint pour cet agent",
            ));
        }
        let entite = crate::documents_repo::assurer_entite_etablissement(&mut tx, etab).await?;
        let document = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "document_rh", document, valide.extension);
        sqlx::query(
            "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, agent_id, \
                    origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, version_courante, \
                    categorie_conservation, cree_le, cree_par, maj_le) \
             VALUES ($1, $2, 'rh.piece', $3, 'agent', $4, $4, 'depose', 'C3', 'rh', $5, 'Document au dossier', 'depose', \
                    'aucune', 1, 'dossier_rh', $6, $7, $6)",
        )
        .bind(document)
        .bind(etab)
        .bind(entite)
        .bind(agent)
        .bind(&titre)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Objet d'abord au registre (la version en vérifie l'empreinte), puis la version 1.
        let info = self.objet_put(&cle, &fichier.contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_doc_version (id, etablissement_id, document_id, numero_version, cle_objet, empreinte_sha256, \
                    nb_pages, type_version, emise_par, emise_le) \
             VALUES ($1, $2, $3, 1, $4, $5, 1, 'importee', $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(document)
        .bind(&cle)
        .bind(&info.sha256)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "document_televerse",
            Some(salarie),
            Some(document),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DocumentRhDto {
            id: document,
            titre,
            etat: "depose".into(),
            depose_le: maintenant,
            nature_piece: None,
        })
    }
}
