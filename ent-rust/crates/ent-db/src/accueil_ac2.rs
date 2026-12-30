//! Accueil, sorties et sûreté (socle 14), lot AC2 « remise d'un élève à une personne » : qui peut prendre l'élève
//! aujourd'hui, remise enregistrée, remise refusée tracée.
//!
//! * **R-AC9** la vérification est celle du socle 4, **une seule règle** (`ent_internat_remise` : titulaire avec autorité
//!   parentale, personne autorisée à récupérer, tiers autorisé ; une interdiction l'emporte toujours, sur toute la chaîne
//!   de fusions ; une interdiction sans personne identifiée bloque) ; ce module ne la réécrit pas ;
//! * **R-AC10** la pièce d'identité de la personne doit avoir été vue (oui / non, jamais de numéro) : sinon rien n'est
//!   enregistré et la remise est refusée (422) ;
//! * **R-AC11** une remise refusée est un fait de sûreté : elle est enregistrée (ajout seul) et publiée
//!   (`accueil.remise_refusee`) ; la réponse ne dit jamais pourquoi au-delà d'un verdict, **jamais le motif ni le
//!   fondement** d'une interdiction ;
//! * **R-AC13** une remise hors fin de journée crée une situation « sortie anticipée » (assiduité, socle 12) : l'appel du
//!   jour la voit, ce n'est jamais une absence ; les responsables sont prévenus (consommateur `ac3.accueil_sortie`) ;
//! * **R-AC12** un élève protégé n'est pas listé à un tiers ; événements : identifiants et codes seulement.

use crate::finances::publier;
use crate::internat_nuit::{db, refus};
use crate::internat_sorties::remise_sql_tx;
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::accueil::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

pub const MOTIFS_REMISE: [&str; 5] = [
    "fin_de_journee",
    "sortie_anticipee",
    "rendez_vous",
    "maladie_famille",
    "autre",
];

/// Message d'un refus selon le verdict : jamais le motif de l'interdiction.
pub fn message_refus(verdict: &str) -> &'static str {
    match verdict {
        "interdite" => "remise refusée : ne pas remettre l'élève à cette personne, prévenir la direction",
        "sans_cible" => {
            "remise refusée : une interdiction est en vigueur sans personne identifiée, prévenir la direction"
        }
        _ => "remise refusée : cette personne n'est pas autorisée à prendre l'élève",
    }
}

async fn jour_etab(
    conn: &mut PgConnection,
    etab: Uuid,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE ent_internat_fuseau($2))::date")
        .bind(instant)
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

impl PgEnt {
    /// Qui peut prendre l'élève aujourd'hui (R-AC9). Un élève protégé caché au demandeur est introuvable.
    pub async fn personnes_autorisees_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PersonnesAutoriseesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRemise)
            .await?;
        self.personnes_autorisees_sans_droit(etab, actor, role, eleve, maintenant)
            .await
    }

    /// La liste elle-même : l'appelant a déjà vérifié son propre droit (accueil, ou appel d'une sortie).
    pub(crate) async fn personnes_autorisees_sans_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PersonnesAutoriseesDto, EntDbError> {
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &[eleve], "accueil.remise")
            .await?;
        if caches.contains(&eleve) {
            return Err(DomainError::NotFound.into());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(DomainError::NotFound.into());
        }
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let candidats: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT p.id, p.nom, COALESCE(p.prenom, '') FROM ent_personne p WHERE p.etablissement_id = $1 AND p.id IN ( \
                SELECT l.personne_id FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.eleve_id = $2 \
                   AND l.personne_id IS NOT NULL AND l.suspendu_le IS NULL \
                UNION SELECT c.personne_id FROM ent_eleve_contact_urgence c \
                 WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.peut_recuperer AND c.statut = 'valide' \
                UNION SELECT t.personne_id FROM ent_internat_tiers_autorise t \
                 WHERE t.etablissement_id = $1 AND t.eleve_id = $2 AND t.statut = 'actif' \
                UNION SELECT pr.personne_id FROM ent_procuration pr \
                 WHERE pr.etablissement_id = $1 AND pr.eleve_id = $2 AND pr.statut = 'active') \
              ORDER BY p.nom, p.prenom, p.id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut autorisees = Vec::new();
        for (pid, nom, prenom) in candidats {
            let (code, relation) = remise_sql_tx(&mut tx, etab, eleve, pid, jour, false).await?;
            if code == "autorisee" {
                autorisees.push(PersonneRemiseDto {
                    personne_id: pid,
                    nom,
                    prenom,
                    relation,
                });
            }
        }
        let interdites: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT DISTINCT p.id, p.nom, COALESCE(p.prenom, '') AS prenom FROM ent_eleve_interdiction i \
               JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id \
              WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL \
                AND i.objet && ARRAY['remise', 'visite', 'contact_eleve']::text[] \
                AND (i.au IS NULL OR i.au >= $3) ORDER BY p.nom, prenom, p.id",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sans_cible: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_interdiction i WHERE i.etablissement_id = $1 AND i.eleve_id = $2 \
              AND i.levee_le IS NULL AND i.objet && ARRAY['remise', 'visite', 'contact_eleve']::text[] \
              AND (i.au IS NULL OR i.au >= $3) AND i.personne_id IS NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids_interdits: Vec<Uuid> = interdites.iter().map(|i| i.0).collect();
        Ok(PersonnesAutoriseesDto {
            eleve_id: eleve,
            jour,
            autorisees: autorisees
                .into_iter()
                .filter(|a| !ids_interdits.contains(&a.personne_id))
                .collect(),
            interdites: interdites
                .into_iter()
                .map(|(personne_id, nom, prenom)| PersonneRemiseDto {
                    personne_id,
                    nom,
                    prenom,
                    relation: None,
                })
                .collect(),
            interdiction_sans_cible: sans_cible,
        })
    }

    /// Remet l'élève à la personne (R-AC9 à R-AC11). Un refus est enregistré puis renvoyé en erreur métier.
    pub async fn remettre_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RemiseSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<RemiseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRemise)
            .await?;
        if !MOTIFS_REMISE.contains(&b.motif.as_str()) {
            return Err(refus("motif de remise inconnu"));
        }
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &[b.eleve_id], "accueil.remise")
            .await?;
        if caches.contains(&b.eleve_id) {
            return Err(DomainError::NotFound.into());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT e.id FROM ent_eleve e JOIN ent_personne p ON p.etablissement_id = e.etablissement_id \
              WHERE e.etablissement_id = $1 AND e.id = $2 AND p.id = $3",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(DomainError::NotFound.into());
        }
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let (verdict, relation) =
            remise_sql_tx(&mut tx, etab, b.eleve_id, b.personne_id, jour, false).await?;
        if verdict == "autorisee" && !b.piece_verifiee {
            return Err(refus(
                "vérifier la pièce d'identité de la personne avant la remise",
            ));
        }
        let issue = if verdict == "autorisee" {
            "remis"
        } else {
            "refuse"
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_remise (id, etablissement_id, eleve_id, personne_id, issue, verdict, relation, \
               motif, piece_verifiee, jour, a, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.personne_id)
        .bind(issue)
        .bind(&verdict)
        .bind(relation.as_deref().map(|r| r.chars().take(80).collect::<String>()))
        .bind(&b.motif)
        .bind(b.piece_verifiee)
        .bind(jour)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            if issue == "remis" {
                types::ACCUEIL_ELEVE_REMIS
            } else {
                types::ACCUEIL_REMISE_REFUSEE
            },
            AggregateKind::Accueil,
            id,
            Some(b.eleve_id),
            json!({ "personne_id": b.personne_id, "verdict": verdict, "motif": b.motif }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        // R-AC13 : une remise « hors fin de journée » est une sortie anticipée : l'appel la sait (situation connue,
        // jamais une absence) ; idempotent sur l'origine (la remise).
        let sortie_anticipee = issue == "remis" && b.motif != "fin_de_journee";
        // AS4 (ACS-186 à 188) : toute remise refusée prévient la direction, sans nom dans la notification.
        if issue == "refuse" {
            let comptes = self
                .porteurs_du_droit_conn(&mut tx, etab, Action::AccueilAlerte)
                .await?;
            crate::accueil_as10::remettre(
                &mut tx,
                etab,
                &comptes,
                "accueil.danger",
                "Remise refusée à l'accueil",
                "Quelqu'un s'est présenté pour un élève et la remise a été refusée : ouvrez ScolIA.",
                id,
                &format!("accueil.remise_refusee:{id}"),
                maintenant,
            )
            .await?;
        }
        if sortie_anticipee {
            let situation = Uuid::new_v4();
            let ins = sqlx::query(
                "INSERT INTO ent_asd_situation (id, etablissement_id, eleve_id, nature, debut_jour, debut_heure, fin_jour, \
                   source, origine_ref_type, origine_ref_id, canal, cree_par) \
                 VALUES ($1,$2,$3,'sortie_anticipee',$4, \
                   (($5::timestamptz) AT TIME ZONE COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p \
                      WHERE p.etablissement_id = $2), 'Europe/Paris'))::time, \
                   $4,'accueil','accueil_remise',$6,'visite',$7) ON CONFLICT DO NOTHING",
            )
            .bind(situation)
            .bind(etab)
            .bind(b.eleve_id)
            .bind(jour)
            .bind(maintenant)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if ins.rows_affected() == 1 {
                sqlx::query(
                    "INSERT INTO ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres, \
                       auteur_user_id) VALUES ($1,$2,$3,NULL,'active',$4)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(situation)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        if sortie_anticipee {
            if let Err(e) = self
                .rafraichir_appels_ouverts_eleve(etab, b.eleve_id, jour)
                .await
            {
                tracing::warn!(error = %e, "appels ouverts non rafraîchis après une sortie anticipée");
            }
        }
        if issue == "refuse" {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                message_refus(&verdict),
            ));
        }
        Ok(RemiseDto {
            id,
            eleve_id: b.eleve_id,
            personne_id: b.personne_id,
            issue: issue.into(),
            verdict,
            relation,
            motif: b.motif.clone(),
            a: maintenant,
            eleve_nom: None,
            personne_nom: None,
        })
    }

    /// Remises et refus d'une période (droit `accueil.registre`, 31 jours, 1000 lignes, lecture journalisée).
    pub async fn lister_remises_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RemiseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRegistre)
            .await?;
        if au < du {
            return Err(refus("la fin de période précède le début"));
        }
        if (au - du).num_days() >= crate::accueil_ac0::REGISTRE_PERIODE_MAX_JOURS {
            return Err(refus("période trop longue (31 jours au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, Uuid, Uuid, String, String, Option<String>, String, DateTime<Utc>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT r.id, r.eleve_id, r.personne_id, r.issue, r.verdict, r.relation, r.motif, r.a, \
                    e.prenom || ' ' || e.nom, p.prenom || ' ' || p.nom \
               FROM ent_accueil_remise r \
               LEFT JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id \
               LEFT JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id \
              WHERE r.etablissement_id = $1 AND r.jour BETWEEN $2 AND $3 ORDER BY r.a DESC LIMIT 1000",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO ent_accueil_lecture (id, etablissement_id, user_id, objet, a) VALUES ($1,$2,$3,'registre',$4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    personne_id,
                    issue,
                    verdict,
                    relation,
                    motif,
                    a,
                    eleve_nom,
                    personne_nom,
                )| RemiseDto {
                    eleve_nom,
                    personne_nom,
                    id,
                    eleve_id,
                    personne_id,
                    issue,
                    verdict,
                    relation,
                    motif,
                    a,
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refus_sans_motif_d_interdiction() {
        for v in ["interdite", "sans_cible", "non_autorisee"] {
            let m = message_refus(v);
            assert!(m.starts_with("remise refusée"));
            assert!(!m.contains("justice") && !m.contains("ordonnance"));
        }
    }
}
