//! Visio (socle 33), lot VI1b « dépôt des salles et des sessions » : création d'une salle depuis un contexte, ouverture
//! et fermeture d'une session, entrées, sorties, exclusions, journal de sécurité.
//!
//! Ce dépôt applique les règles **de stockage** : une salle par contexte (R-VI1), une session ouverte à la fois, une
//! exclusion interdit le retour dans la session (R-VI3), journal en ajout seul. Les règles de **décision** (qui peut
//! entrer, composition, fermeture) sont dans la crate pure `ent-visio` et sont appliquées par l'appelant, avec le droit
//! de l'acteur (les routes viendront au lot suivant) : les fonctions ci-dessous supposent l'acteur déjà autorisé.
//! Chaque fonction `*_a` reçoit l'instant : aucun test ne dépend de l'heure réelle.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_visio::vocab::CauseFermeture;
use ent_visio::{cadre, Contexte, RoleSalle};
use sqlx::PgConnection;
use uuid::Uuid;

/// Une salle : jamais de titre ni de nom, seulement le contexte et la clé opaque du serveur média (R-VI31).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalleVisio {
    pub id: Uuid,
    pub contexte: Contexte,
    pub contexte_id: Uuid,
    pub cle_media: Uuid,
    pub salle_attente: bool,
    pub e2ee: bool,
    pub chat_ouvert: bool,
    pub etat: String,
}

#[derive(sqlx::FromRow)]
struct LigneSalle {
    id: Uuid,
    contexte: String,
    contexte_id: Uuid,
    cle_media: Uuid,
    salle_attente: bool,
    e2ee: bool,
    chat_ouvert: bool,
    etat: String,
}

impl LigneSalle {
    fn vers(self) -> Result<SalleVisio, EntDbError> {
        Ok(SalleVisio {
            id: self.id,
            contexte: Contexte::depuis_code(&self.contexte)
                .ok_or(EntDbError::Domain(DomainError::NotFound))?,
            contexte_id: self.contexte_id,
            cle_media: self.cle_media,
            salle_attente: self.salle_attente,
            e2ee: self.e2ee,
            chat_ouvert: self.chat_ouvert,
            etat: self.etat,
        })
    }
}

const COLONNES_SALLE: &str =
    "id, contexte, contexte_id, cle_media, salle_attente, e2ee, chat_ouvert, etat";

pub(crate) async fn journaliser(
    c: &mut PgConnection,
    etab: Uuid,
    salle: Option<Uuid>,
    session: Option<Uuid>,
    acteur: Option<Uuid>,
    action: &str,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_visio_journal (id, etablissement_id, salle_id, session_id, acteur_personne_id, action_code, le) \
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(salle)
    .bind(session)
    .bind(acteur)
    .bind(action)
    .bind(le)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

fn est_unique(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

impl PgEnt {
    /// La salle d'un contexte, créée au premier appel (idempotent, R-VI1). Les options viennent du cadre du contexte.
    pub async fn visio_salle_pour_a(
        &self,
        etab: Uuid,
        contexte: Contexte,
        contexte_id: Uuid,
        acteur: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<SalleVisio, EntDbError> {
        let k = cadre(contexte);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existante: Option<LigneSalle> = sqlx::query_as(&format!(
            "SELECT {COLONNES_SALLE} FROM ent_visio_salle WHERE etablissement_id = $1 AND contexte = $2 AND contexte_id = $3"
        ))
        .bind(etab)
        .bind(contexte.code())
        .bind(contexte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(l) = existante {
            tx.commit().await.map_err(db)?;
            return l.vers();
        }
        let ligne: LigneSalle = sqlx::query_as(&format!(
            "INSERT INTO ent_visio_salle (id, etablissement_id, contexte, contexte_id, salle_attente, e2ee, chat_ouvert, \
               chat_conserve) VALUES ($1,$2,$3,$4,$5,$6,$7,false) RETURNING {COLONNES_SALLE}"
        ))
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(contexte.code())
        .bind(contexte_id)
        .bind(k.attente_pour_tous)
        .bind(k.e2ee)
        .bind(k.chat_ouvert)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(ligne.id),
            None,
            acteur,
            "salle_creee",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        ligne.vers()
    }

    /// Ouvre une session de la salle (hôte et horaire prévus). Une seule session ouverte à la fois : conflit sinon.
    pub async fn visio_ouvrir_session_a(
        &self,
        etab: Uuid,
        salle_id: Uuid,
        hote: Uuid,
        debut_prevu: DateTime<Utc>,
        fin_prevue: DateTime<Utc>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if fin_prevue <= debut_prevu {
            return Err(refus("la fin prévue doit suivre le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_visio_salle WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salle_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        existe.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_visio_session (id, etablissement_id, salle_id, debut_prevu, fin_prevue, ouverte_le, \
               hote_personne_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(salle_id)
        .bind(debut_prevu)
        .bind(fin_prevue)
        .bind(maintenant)
        .bind(hote)
        .execute(&mut *tx)
        .await;
        match r {
            Err(e) if est_unique(&e) => {
                return Err(conflit("une session est déjà ouverte dans cette salle"))
            }
            Err(e) => return Err(db(e)),
            Ok(_) => {}
        }
        sqlx::query("UPDATE ent_visio_salle SET etat = 'ouverte', updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(salle_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(salle_id),
            Some(id),
            Some(hote),
            "session_ouverte",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Une personne entre dans une session ouverte. Refusée si elle en a été exclue (R-VI3) ou si elle est déjà dedans.
    pub async fn visio_entrer_a(
        &self,
        etab: Uuid,
        session_id: Uuid,
        personne: Uuid,
        role: RoleSalle,
        admis_par: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let session: Option<(Uuid, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT salle_id, ouverte_le, fermee_le FROM ent_visio_session WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (salle_id, ouverte, fermee) =
            session.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if ouverte.is_none() || fermee.is_some() {
            return Err(conflit("la session n'est pas ouverte"));
        }
        let anterieures: Vec<(bool, bool)> = sqlx::query_as(
            "SELECT exclu_par IS NOT NULL, sortie_le IS NULL FROM ent_visio_participation \
              WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3",
        )
        .bind(etab)
        .bind(session_id)
        .bind(personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if anterieures.iter().any(|(exclu, _)| *exclu) {
            journaliser(
                &mut tx,
                etab,
                Some(salle_id),
                Some(session_id),
                Some(personne),
                "jeton_refuse",
                maintenant,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Err(conflit("vous ne pouvez plus rejoindre cette session"));
        }
        if anterieures.iter().any(|(_, dedans)| *dedans) {
            return Err(conflit("déjà présent dans la session"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_visio_participation (id, etablissement_id, session_id, personne_id, role, entree_le, admis_par, \
               deconnexions) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(session_id)
        .bind(personne)
        .bind(role.code())
        .bind(maintenant)
        .bind(admis_par)
        // Une entrée après une sortie dans la même session compte comme reconnexion.
        .bind(anterieures.len() as i32)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(salle_id),
            Some(session_id),
            Some(personne),
            "entree",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Sortie d'une personne : enregistrée une fois par participation ouverte.
    pub async fn visio_sortir_a(
        &self,
        etab: Uuid,
        session_id: Uuid,
        personne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_visio_participation SET sortie_le = GREATEST($4, entree_le), updated_at = now() \
              WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3 AND sortie_le IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .bind(personne)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        journaliser(
            &mut tx,
            etab,
            None,
            Some(session_id),
            Some(personne),
            "sortie",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Exclusion par l'hôte : la personne sort et ne revient pas dans cette session (R-VI3). Motif codé.
    pub async fn visio_exclure_a(
        &self,
        etab: Uuid,
        session_id: Uuid,
        personne: Uuid,
        par: Uuid,
        motif_code: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !["comportement", "intrus", "signalement", "autre"].contains(&motif_code) {
            return Err(refus("motif d'exclusion inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_visio_participation SET exclu_par = $4, exclu_motif_code = $5, \
                    sortie_le = COALESCE(sortie_le, GREATEST($6, entree_le)), updated_at = now() \
              WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3 AND exclu_par IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .bind(personne)
        .bind(par)
        .bind(motif_code)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        journaliser(
            &mut tx,
            etab,
            None,
            Some(session_id),
            Some(par),
            "exclusion",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ferme la session (cause codée) : sorties de tous ceux qui restent, salle de nouveau « prête ».
    pub async fn visio_fermer_session_a(
        &self,
        etab: Uuid,
        session_id: Uuid,
        cause: CauseFermeture,
        acteur: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let session: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT salle_id, fermee_le FROM ent_visio_session WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (salle_id, fermee) = session.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if fermee.is_some() {
            return Err(conflit("la session est déjà fermée"));
        }
        sqlx::query(
            "UPDATE ent_visio_participation SET sortie_le = GREATEST($3, entree_le), updated_at = now() \
              WHERE etablissement_id = $1 AND session_id = $2 AND sortie_le IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_visio_session SET fermee_le = GREATEST($3, COALESCE(ouverte_le, $3)), motif_fermeture_code = $4, \
                    updated_at = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(session_id)
        .bind(maintenant)
        .bind(cause.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_visio_salle SET etat = 'prete', updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(salle_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // R-VI17 : le chat s'efface avec la session, sauf compte rendu de réunion annoncé.
        sqlx::query(
            "DELETE FROM ent_visio_message m WHERE m.etablissement_id = $1 AND m.session_id = $2 \
               AND NOT EXISTS (SELECT 1 FROM ent_visio_salle s WHERE s.etablissement_id = $1 AND s.id = $3 AND s.chat_conserve)",
        )
        .bind(etab)
        .bind(session_id)
        .bind(salle_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_visio_sous_groupe SET fin = GREATEST($3, debut) WHERE etablissement_id = $1 AND session_id = $2 AND fin IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(salle_id),
            Some(session_id),
            acteur,
            "session_fermee",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
