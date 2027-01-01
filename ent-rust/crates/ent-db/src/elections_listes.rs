//! Socle 46, DEM2 : journal des accès aux listes électorales (IVD-259), modèle d'affichage minimisé (IVD-264) et reprise du
//! calendrier d'une élection précédente (IVD-262).

use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use uuid::Uuid;

use crate::elections_ca::{ElectionVue, OuvrirElection};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, PartialEq, serde::Serialize, sqlx::FromRow)]
pub struct AccesListe {
    pub auteur: String,
    pub cree_le: DateTime<Utc>,
}

impl PgEnt {
    pub(crate) async fn election_liste_tracer(&self, etab: Uuid, acteur: Uuid, election: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_election_liste_acces (id, etablissement_id, election_id, user_id) VALUES ($1,$2,$3,$4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(election)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn election_acces_purger_systeme(&self, etab: Uuid, jour: chrono::NaiveDate) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("DELETE FROM ent_election_liste_acces WHERE etablissement_id = $1 AND cree_le < $2::date - INTERVAL '12 months'")
            .bind(etab)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Qui a ouvert la liste, les plus récents d'abord. Droit `elections.organiser`.
    pub async fn election_acces_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<Vec<AccesListe>, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT COALESCE((SELECT NULLIF(btrim(concat_ws(' ', p.prenom, p.nom)), '') FROM ent_personne p \
                      WHERE p.etablissement_id = a.etablissement_id AND p.user_id = a.user_id LIMIT 1), 'Agent') AS auteur, a.cree_le \
               FROM ent_election_liste_acces a WHERE a.etablissement_id = $1 AND a.election_id = $2 ORDER BY a.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Feuille à afficher : noms seuls, sans motif, ni adresse, ni date de naissance (R-IVD8). L'accès est tracé.
    pub async fn election_affichage_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<String, EntDbError> {
        let electeurs = self.election_electeurs_for_actor(etab, acteur, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (libelle, date): (String, chrono::NaiveDate) = sqlx::query_as("SELECT libelle, date_scrutin FROM ent_election WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let noms: Vec<String> = electeurs.into_iter().filter(|e| !e.retire).map(|e| e.nom).collect();
        Ok(format!(
            "LISTE ÉLECTORALE\n{libelle}\nScrutin du {}\n\n{}\n\n{} électeur(s). Toute réclamation s'adresse au chef d'établissement avant le scrutin.\n",
            date.format("%d/%m/%Y"),
            noms.join("\n"),
            noms.len()
        ))
    }

    /// Rouvre la même élection pour l'année en cours : mêmes réglages, mêmes jours de semaine 52 semaines plus tard, sur l'instance
    /// du même type. Le corps électoral se recalcule ; les classes (propres à une année) sont à choisir de nouveau.
    pub async fn election_reprendre_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<ElectionVue, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        let avant = self.election_detail_for_actor(etab, acteur, role, id).await?.election;
        let an = |d: chrono::NaiveDate| d + Duration::days(364);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let instance: Option<Uuid> = sqlx::query_scalar(
            "SELECT n.id FROM ent_instance o JOIN ent_instance n ON n.etablissement_id = o.etablissement_id \
                AND n.annee_id <> o.annee_id AND (n.type_id = o.type_id OR (o.type_id IS NULL AND n.libelle = o.libelle)) \
               JOIN ent_annee_scolaire a ON a.etablissement_id = n.etablissement_id AND a.id = n.annee_id \
              WHERE o.etablissement_id = $1 AND o.id = $2 AND $3 BETWEEN a.date_debut AND a.date_fin LIMIT 1",
        )
        .bind(etab)
        .bind(avant.instance_id)
        .bind(an(avant.date_scrutin))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let instance_id = instance.ok_or_else(|| refus("créez d'abord l'instance de la nouvelle année, puis reprenez l'élection"))?;
        let source_instance_id: Option<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_scalar("SELECT source_instance_id FROM ent_election WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
        };
        if source_instance_id.is_some() {
            return Err(refus("cette élection part d'une autre instance : ouvrez-la à la main"));
        }
        self.election_ouvrir_for_actor(
            etab,
            acteur,
            role,
            OuvrirElection {
                instance_id,
                categorie: avant.categorie,
                libelle: avant.libelle,
                college_code: avant.college_code,
                mode_code: Some(avant.mode_code),
                sieges_titulaires: avant.sieges_titulaires as u32,
                suppleants: Some(avant.suppleants),
                source_instance_id: None,
                source_college_code: None,
                classes: Vec::new(),
                date_scrutin: an(avant.date_scrutin),
                liste_le: Some(an(avant.liste_le)),
                candidatures_le: Some(an(avant.candidatures_le)),
                correspondance: Some(avant.correspondance),
                urne: Some(avant.urne),
            },
        )
        .await
    }
}
