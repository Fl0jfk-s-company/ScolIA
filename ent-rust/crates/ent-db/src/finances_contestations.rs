//! Détail d'une pièce pour la famille qui paie, et contestation d'une ligne (socle 24, F7). Seuls les foyers dont
//! la personne est payeur : un accès partagé en lecture ne détaille ni ne conteste.

use ent_auth::Action;
use ent_types::finances::{
    ContestationBody, ContestationDto, FactureDetailDto, ReponseContestationBody,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};

/// La pièce émise d'un foyer que la personne paie ; sinon « introuvable », sans dire si la pièce existe.
async fn piece_du_payeur(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    facture: Uuid,
) -> Result<Uuid, EntDbError> {
    let mut foyers: Vec<Uuid> = sqlx::query_scalar(
        "SELECT foyer_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND user_id = $2
         UNION SELECT foyer_id FROM ent_eleve_lien_finances
                WHERE etablissement_id = $1 AND user_id = $2 AND payeur",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    foyers.extend(crate::facturation_comptes::foyers_eleve_majeur_payeur(conn, etab, user).await?);
    let foyer: Option<Uuid> = sqlx::query_scalar(
        "SELECT foyer_id FROM ent_fac_facture
          WHERE etablissement_id = $1 AND id = $2 AND statut NOT IN ('brouillon', 'annulee') AND foyer_id = ANY($3)",
    )
    .bind(etab)
    .bind(facture)
    .bind(&foyers)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    foyer.ok_or_else(introuvable)
}

const SELECT: &str =
    "SELECT c.id, c.facture_id, COALESCE(f.numero, '') AS numero, COALESCE(y.libelle, '') AS foyer,
        c.ligne_libelle, c.message, c.statut, c.reponse, c.cree_le
   FROM ent_fin_contestation c
   LEFT JOIN ent_fac_facture f ON f.etablissement_id = c.etablissement_id AND f.id = c.facture_id
   LEFT JOIN ent_foyer y ON y.etablissement_id = c.etablissement_id AND y.id = c.foyer_id";

type Ligne = (
    Uuid,
    Uuid,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    chrono::DateTime<chrono::Utc>,
);

fn dto(l: Ligne) -> ContestationDto {
    ContestationDto {
        id: l.0,
        facture_id: l.1,
        numero: l.2,
        foyer: l.3,
        ligne: l.4,
        message: l.5,
        statut: l.6,
        reponse: l.7,
        cree_le: l.8,
    }
}

impl PgEnt {
    pub async fn facture_famille(
        &self,
        etab: Uuid,
        user: Uuid,
        facture: Uuid,
    ) -> Result<FactureDetailDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        piece_du_payeur(&mut tx, etab, user, facture).await?;
        let mut d = crate::finances::detail_tx(&mut tx, etab, facture).await?;
        // Le lettrage comptable ne regarde pas la famille.
        d.lettrages.clear();
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn contester_for_famille(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        facture: Uuid,
        b: &ContestationBody,
    ) -> Result<(), EntDbError> {
        let message = b.message.trim();
        if !(3..=1000).contains(&message.chars().count()) {
            return Err(invalide("expliquez votre question (3 à 1000 caractères)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let foyer = piece_du_payeur(&mut tx, etab, user, facture).await?;
        let ligne: Option<(String, Option<Uuid>)> = match b.ligne_id {
            Some(l) => Some(
                sqlx::query_as(
                    "SELECT libelle, eleve_id FROM ent_fac_ligne
                      WHERE etablissement_id = $1 AND id = $2 AND facture_id = $3",
                )
                .bind(etab)
                .bind(l)
                .bind(facture)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?,
            ),
            None => None,
        };
        let ouvertes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_fin_contestation
              WHERE etablissement_id = $1 AND auteur = $2 AND statut = 'ouverte'",
        )
        .bind(etab)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvertes >= 10 {
            return Err(invalide(
                "vous avez déjà dix questions en attente : la comptabilité va y répondre",
            ));
        }
        let (libelle, eleve) = ligne.unwrap_or_default();
        sqlx::query(
            "INSERT INTO ent_fin_contestation (id, etablissement_id, facture_id, foyer_id, eleve_id, ligne_libelle,
                    auteur, message) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(foyer)
        .bind(eleve)
        .bind(libelle)
        .bind(user)
        .bind(message)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(user),
                role,
                Chemin::Finances,
                "contestation.deposer",
                "facture",
            )
            .detail("question d'une famille sur une pièce"),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Les questions posées par la personne elle-même.
    pub async fn mes_contestations(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<ContestationDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT} WHERE c.etablissement_id = $1 AND c.auteur = $2 ORDER BY c.cree_le DESC LIMIT 100"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus.into_iter().map(dto).collect())
    }

    /// File de la comptabilité : les ouvertes d'abord.
    pub async fn contestations_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ContestationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT} WHERE c.etablissement_id = $1 ORDER BY (c.statut = 'ouverte') DESC, c.cree_le DESC LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus.into_iter().map(dto).collect())
    }

    pub async fn repondre_contestation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ReponseContestationBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let reponse = b.reponse.trim();
        if !(3..=1000).contains(&reponse.chars().count()) {
            return Err(invalide("réponse obligatoire (3 à 1000 caractères)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let n = sqlx::query(
            "UPDATE ent_fin_contestation SET statut = 'traitee', reponse = $3, traitee_le = now(), traitee_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'ouverte'",
        )
        .bind(etab)
        .bind(id)
        .bind(reponse)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "contestation.repondre",
                "facture",
            )
            .detail("réponse à la question d'une famille"),
        )
        .await?;
        tx.commit().await.map_err(db)
    }
}
