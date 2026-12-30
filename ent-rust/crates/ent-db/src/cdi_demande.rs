//! Socle 45 (CDI), lot BIB9 : l'élève demande à emprunter ce qu'il a en main, le responsable valide (CCD-17). La
//! validation passe par le prêt ordinaire : mêmes règles qu'au comptoir. Une demande ne vit que le jour même.

use ent_auth::Action;
use ent_types::cdi_demande::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi_pret::{conflit, invalide, OuvrirPret};
use crate::cdi_reservation::{exiger_module_actif, personne_de};
use crate::ref_commun::db;
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

async fn actif(c: &mut PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
    let v: Option<bool> = sqlx::query_scalar(
        "SELECT pret_mobile FROM ent_cdi_demande_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(v.unwrap_or(false))
}

/// Les demandes des jours passés tombent, sans garder qui les avait faites.
async fn expirer(c: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_cdi_demande SET etat = CASE WHEN etat = 'en_attente' THEN 'expiree' ELSE etat END, personne_id = NULL,
                decidee_le = COALESCE(decidee_le, now())
          WHERE etablissement_id = $1 AND personne_id IS NOT NULL AND (demandee_le AT TIME ZONE 'Europe/Paris')::date < $2",
    )
    .bind(etab)
    .bind(domain_eleve::horloge::jour_paris())
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

const SELECTION: &str = "SELECT d.id, COALESCE(n.titre, 'Document'), e.code_barres, d.demandee_le, d.etat, d.motif_refus,
       trim(concat_ws(' ', p.prenom, p.nom))
  FROM ent_cdi_demande d
  JOIN ent_exemplaire e ON e.etablissement_id = d.etablissement_id AND e.id = d.exemplaire_id
  LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
  LEFT JOIN ent_personne p ON p.etablissement_id = d.etablissement_id AND p.id = d.personne_id";

fn lire(r: &sqlx::postgres::PgRow, nommer: bool) -> DemandePretDto {
    DemandePretDto {
        id: r.get(0),
        titre: r.get(1),
        code_barres: r.get(2),
        demandee_le: r.get(3),
        etat: r.get(4),
        motif_refus: r.get(5),
        emprunteur: if nommer {
            r.get::<Option<String>, _>(6).filter(|s| !s.is_empty())
        } else {
            None
        },
    }
}

impl PgEnt {
    pub async fn cdi_pret_mobile_reglage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglagePretMobileDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let pret_mobile = actif(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(ReglagePretMobileDto { pret_mobile })
    }

    pub async fn cdi_pret_mobile_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglagePretMobileDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_demande_reglage (etablissement_id, pret_mobile, modifie_par) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET pret_mobile = $2, modifie_par = $3, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.pret_mobile)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// CDI-161 : « je l'ai en main ». Rien n'est prêté tant que le comptoir n'a pas validé.
    pub async fn cdi_demander_pret_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DemanderPretDto,
    ) -> Result<DemandePretDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiLire)
            .await?;
        let code = d.code_barres.trim();
        if code.is_empty() || code.chars().count() > 40 {
            return Err(invalide("code-barres illisible"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if !actif(&mut tx, etab).await? {
            return Err(conflit(
                "le prêt depuis le téléphone n'est pas activé dans cet établissement",
            ));
        }
        expirer(&mut tx, etab).await?;
        let moi = personne_de(&mut tx, etab, acteur).await?;
        let carte: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_pret_carte WHERE etablissement_id = $1 AND personne_id = $2 AND revoquee_le IS NULL)")
            .bind(etab)
            .bind(moi)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !carte {
            return Err(conflit(
                "vous n'avez pas encore de carte de CDI : passez au comptoir",
            ));
        }
        let exemplaire: Uuid = sqlx::query_scalar("SELECT id FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2 AND statut = 'disponible' FOR UPDATE")
            .bind(etab)
            .bind(code)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| conflit("ce document n'est pas disponible au prêt"))?;
        let attente: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cdi_demande WHERE etablissement_id = $1 AND personne_id = $2 AND etat = 'en_attente'")
            .bind(etab)
            .bind(moi)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if attente >= 5 {
            return Err(conflit("vous avez déjà cinq demandes en attente"));
        }
        let id = Uuid::new_v4();
        let pose = sqlx::query(
            "INSERT INTO ent_cdi_demande (id, etablissement_id, exemplaire_id, personne_id) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, exemplaire_id) WHERE etat = 'en_attente' DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(exemplaire)
        .bind(moi)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if pose == 0 {
            return Err(conflit("une demande est déjà en attente sur ce document"));
        }
        let r = sqlx::query(&format!(
            "{SELECTION} WHERE d.etablissement_id = $1 AND d.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lire(&r, false))
    }

    /// Mes demandes en attente ou refusées du jour.
    pub async fn cdi_mes_demandes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandePretDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        expirer(&mut tx, etab).await?;
        let moi = personne_de(&mut tx, etab, acteur).await?;
        let l = sqlx::query(&format!(
            "{SELECTION} WHERE d.etablissement_id = $1 AND d.personne_id = $2 AND d.etat IN ('en_attente', 'refusee') ORDER BY d.demandee_le DESC LIMIT 20"
        ))
        .bind(etab)
        .bind(moi)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| lire(r, false)).collect())
    }

    /// Au comptoir : ce qui attend une validation.
    pub async fn cdi_demandes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandePretDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        expirer(&mut tx, etab).await?;
        let l = sqlx::query(&format!("{SELECTION} WHERE d.etablissement_id = $1 AND d.etat = 'en_attente' ORDER BY d.demandee_le LIMIT 100"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| lire(r, true)).collect())
    }

    /// CDI-162 : le prêt s'ouvre comme au comptoir ; s'il est refusé (retard, plafond), la demande reste en attente.
    pub async fn cdi_demande_valider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (personne, code): (Uuid, String) = sqlx::query_as(
            "SELECT d.personne_id, e.code_barres FROM ent_cdi_demande d JOIN ent_exemplaire e ON e.etablissement_id = d.etablissement_id AND e.id = d.exemplaire_id
              WHERE d.etablissement_id = $1 AND d.id = $2 AND d.etat = 'en_attente'",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        let o = OuvrirPret {
            jeton: String::new(),
            personne_id: Some(personne),
            code_barres: code,
            derogation_motif: None,
        };
        self.cdi_pret_ouvrir_for_actor(etab, acteur, role, o)
            .await?;
        self.cdi_demande_clore(etab, acteur, id, "validee", None)
            .await
    }

    pub async fn cdi_demande_refuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let motif = motif.trim();
        if motif.is_empty() || motif.chars().count() > 200 {
            return Err(invalide(
                "un motif est obligatoire (200 caractères au plus)",
            ));
        }
        self.cdi_demande_clore(etab, acteur, id, "refusee", Some(motif))
            .await
    }

    /// Validée : plus de lien nominatif (le prêt le porte). Refusée : l'élève doit pouvoir lire le motif jusqu'au soir.
    async fn cdi_demande_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        etat: &str,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cdi_demande SET etat = $3, motif_refus = $4, decidee_le = now(), decidee_par = $5,
                    personne_id = CASE WHEN $3 = 'validee' THEN NULL ELSE personne_id END
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_attente'",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }
}
