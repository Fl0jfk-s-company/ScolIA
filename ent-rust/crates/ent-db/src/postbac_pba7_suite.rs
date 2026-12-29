//! Socle 51, lot PBA7 (suite) : signature des titulaires d'un apprenti mineur (PBA-192), accompagnement d'un apprenti en
//! rupture (PBA-197) et avis de fin d'essai au coordinateur (PBA-195).

use crate::acces_controle::comptes_avec_action;
use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::postbac_pba7::ETATS_OUVERTS;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Délai donné au coordinateur pour prendre en charge un apprenti en rupture (jours).
const DELAI_ACCOMPAGNEMENT_JOURS: i64 = 15;

/// Contrat qu'un titulaire doit encore signer pour son enfant mineur.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ContratASigner {
    pub contrat_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SignatureTitulaire {
    pub personne_id: Uuid,
    pub nom: String,
    /// `compte` | `papier` ; `None` : pas encore signé.
    pub mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Accompagnement {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub ouvert_le: NaiveDate,
    pub echeance: NaiveDate,
    pub suivi: Option<String>,
    pub clos_le: Option<NaiveDate>,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Contrats ouverts d'enfants mineurs dont `$2` est titulaire et pas encore signataire.
const A_SIGNER: &str = "FROM ent_apprentissage_contrat c
   JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
   JOIN ent_eleve_lien_sollicitable l ON l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id
        AND l.user_id = $2 AND l.autorite_parentale AND l.personne_id IS NOT NULL
  WHERE c.etablissement_id = $1 AND c.etat = ANY($3)
    AND NOT COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut,
                                          ent_aujourdhui_etab($1, now())), false)
    AND NOT EXISTS (SELECT 1 FROM ent_apprentissage_signature_titulaire s
                     WHERE s.etablissement_id = $1 AND s.contrat_id = c.id AND s.personne_id = l.personne_id)";

fn ouverts() -> Vec<String> {
    ETATS_OUVERTS.iter().map(|s| s.to_string()).collect()
}

/// PBA-197 : ouvre l'accompagnement à la rupture et le signale aux coordinateurs.
pub(crate) async fn ouvrir_accompagnement(
    ent: &PgEnt,
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    contrat: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let id = Uuid::new_v4();
    let n = sqlx::query(
        "INSERT INTO ent_apprentissage_accompagnement (id, etablissement_id, contrat_id, ouvert_le, echeance, modifie_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, contrat_id) DO NOTHING",
    )
    .bind(id)
    .bind(etab)
    .bind(contrat)
    .bind(jour)
    .bind(jour + Duration::days(DELAI_ACCOMPAGNEMENT_JOURS))
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected();
    if n == 0 {
        return Ok(());
    }
    let comptes = comptes_avec_action(ent, conn, etab, jour, Action::ApprentissageContrats).await?;
    let avis = Avis {
        etablissement_id: etab,
        kind: "apprentissage.accompagnement_rupture",
        titre: "Apprenti en rupture de contrat : accompagnement à mener",
        corps: "Un contrat d'apprentissage vient d'être rompu. Ouvrez les contrats pour suivre l'accompagnement de l'apprenti.",
        eleve_id: Some(eleve),
        objet_id: id,
        cle: format!("cfa-rupture:{contrat}"),
    };
    notifier_comptes(conn, &avis, &comptes).await?;
    Ok(())
}

impl PgEnt {
    /// PBA-192 : ce que le titulaire connecté doit signer (vide pour toute autre personne).
    pub async fn apprentissage_a_signer(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<ContratASigner>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!(
            "SELECT DISTINCT c.id AS contrat_id, e.prenom, e.nom, c.diplome_code, c.debut, c.fin {A_SIGNER} ORDER BY c.debut, c.id"
        ))
        .bind(etab)
        .bind(user)
        .bind(ouverts())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// PBA-192 : le titulaire signe depuis son compte.
    pub async fn apprentissage_signer(
        &self,
        etab: Uuid,
        user: Uuid,
        contrat: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(&format!(
            "INSERT INTO ent_apprentissage_signature_titulaire (id, etablissement_id, contrat_id, personne_id, mode, enregistre_par_user_id)
             SELECT gen_random_uuid(), $1, x.contrat_id, x.personne_id, 'compte', $2
               FROM (SELECT DISTINCT c.id AS contrat_id, l.personne_id {A_SIGNER} AND c.id = $4) x
             ON CONFLICT (etablissement_id, contrat_id, personne_id) DO NOTHING"
        ))
        .bind(etab)
        .bind(user)
        .bind(ouverts())
        .bind(contrat)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn pba7_suite_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageContrats)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// État des signatures des titulaires d'un contrat (vide si l'apprenti est majeur).
    pub async fn apprentissage_signatures(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<SignatureTitulaire>, EntDbError> {
        self.pba7_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT DISTINCT p.id AS personne_id, p.prenom || ' ' || p.nom AS nom, s.mode
               FROM ent_apprentissage_contrat c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
               JOIN ent_eleve_lien_famille l ON l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id
                    AND l.autorite_parentale
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
          LEFT JOIN ent_apprentissage_signature_titulaire s ON s.etablissement_id = c.etablissement_id AND s.contrat_id = c.id
                    AND s.personne_id = p.id
              WHERE c.etablissement_id = $1 AND c.id = $2
                AND NOT COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut,
                                                      ent_aujourdhui_etab($1, now())), false)
              ORDER BY nom, personne_id",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Constate une signature recueillie sur papier.
    pub async fn apprentissage_signature_papier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        personne: Uuid,
    ) -> Result<(), EntDbError> {
        self.pba7_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_apprentissage_signature_titulaire (id, etablissement_id, contrat_id, personne_id, mode, enregistre_par_user_id)
             SELECT gen_random_uuid(), $1, c.id, $3, 'papier', $4 FROM ent_apprentissage_contrat c
              WHERE c.etablissement_id = $1 AND c.id = $2 AND EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                    WHERE l.etablissement_id = $1 AND l.eleve_id = c.eleve_id AND l.personne_id = $3 AND l.autorite_parentale)
             ON CONFLICT (etablissement_id, contrat_id, personne_id) DO NOTHING",
        )
        .bind(etab)
        .bind(contrat)
        .bind(personne)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "signature déjà enregistrée, ou personne sans autorité parentale sur cet apprenti",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-197 : accompagnements en cours d'abord.
    pub async fn apprentissage_accompagnements(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Accompagnement>, EntDbError> {
        self.pba7_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT a.id, a.contrat_id, e.prenom, e.nom, a.ouvert_le, a.echeance, a.suivi, a.clos_le
               FROM ent_apprentissage_accompagnement a
               JOIN ent_apprentissage_contrat c ON c.etablissement_id = a.etablissement_id AND c.id = a.contrat_id
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE a.etablissement_id = $1
              ORDER BY (a.clos_le IS NULL) DESC, a.echeance, a.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Note le suivi mené ; `clore` termine l'accompagnement.
    pub async fn apprentissage_accompagnement_suivre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        accompagnement: Uuid,
        suivi: &str,
        clore: bool,
    ) -> Result<(), EntDbError> {
        self.pba7_suite_exiger(etab, acteur, role).await?;
        let suivi = suivi.trim();
        if suivi.is_empty() || suivi.chars().count() > 2000 {
            return Err(refus("décrivez le suivi mené (2000 caractères au plus)"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_apprentissage_accompagnement SET suivi = $3, clos_le = CASE WHEN $4 THEN $5 ELSE NULL END,
                    modifie_par_user_id = $6, modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL",
        )
        .bind(etab)
        .bind(accompagnement)
        .bind(suivi)
        .bind(clore)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("accompagnement introuvable ou déjà clos"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
