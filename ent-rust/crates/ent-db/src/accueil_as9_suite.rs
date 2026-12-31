//! Socle 14, AS9 (suite) : fichiers de plans, versions datées du PPMS avec accusés de lecture, avis aux familles.

use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::upload::UsageFichier;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use ent_types::accueil::*;
use uuid::Uuid;

fn personnel(role: &str) -> Result<(), EntDbError> {
    if Role::parse(role).is_some_and(|r| r.is_staff()) {
        Ok(())
    } else {
        Err(EntDbError::Refus(
            RefusMetier::Interdit,
            "réservé aux personnels",
        ))
    }
}

impl PgEnt {
    pub async fn ppms_fichiers_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PpmsFichierDto>, EntDbError> {
        personnel(role)?;
        let gere = self
            .fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, i32)> = sqlx::query_as(
            "SELECT f.id, f.element_id, f.nom, f.mime, f.taille FROM ent_accueil_ppms_fichier f
               JOIN ent_accueil_ppms p ON p.etablissement_id = f.etablissement_id AND p.id = f.element_id
              WHERE f.etablissement_id = $1 AND ($2 OR p.rubrique <> 'evacuation') ORDER BY f.nom LIMIT 500",
        )
        .bind(etab)
        .bind(gere)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, element_id, nom, mime, taille)| PpmsFichierDto {
                id,
                element_id,
                nom,
                mime,
                taille,
            })
            .collect())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn ppms_joindre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        element: Uuid,
        nom: &str,
        content_type: &str,
        octets: Vec<u8>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let nom = nom.trim();
        if nom.is_empty() || nom.chars().count() > 120 || nom.chars().any(char::is_control) {
            return Err(refus("nom du fichier : 1 à 120 caractères"));
        }
        let valide = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, Some(content_type), &octets)
            .map_err(EntDbError::Fichier)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_accueil_ppms WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(element)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        let id = Uuid::new_v4();
        let cle = format!("{etab}/ppms/{id}");
        self.stocker_objet(etab, &cle, Some(valide.mime), &octets)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_accueil_ppms_fichier
                (id, etablissement_id, element_id, nom, mime, taille, object_key, ajoute_par, ajoute_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(element)
        .bind(nom)
        .bind(valide.mime)
        .bind(i32::try_from(octets.len()).unwrap_or(i32::MAX))
        .bind(&cle)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Octets et type d'un fichier, pour un personnel (la rubrique « évacuation » reste réservée).
    pub async fn ppms_fichier_contenu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(String, String, Vec<u8>), EntDbError> {
        personnel(role)?;
        let gere = self
            .fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, String, String)> = sqlx::query_as(
            "SELECT f.nom, f.mime, f.object_key FROM ent_accueil_ppms_fichier f
               JOIN ent_accueil_ppms p ON p.etablissement_id = f.etablissement_id AND p.id = f.element_id
              WHERE f.etablissement_id = $1 AND f.id = $2 AND ($3 OR p.rubrique <> 'evacuation')",
        )
        .bind(etab)
        .bind(id)
        .bind(gere)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (nom, mime, cle) = l.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        Ok((nom, mime, self.lire_objet(etab, &cle).await?))
    }

    pub async fn ppms_retirer_fichier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cle: Option<String> = sqlx::query_scalar(
            "DELETE FROM ent_accueil_ppms_fichier WHERE etablissement_id = $1 AND id = $2 RETURNING object_key",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let cle = cle.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
        tx.commit().await.map_err(db)?;
        if let Err(e) = self.objet_supprimer(&cle).await {
            tracing::warn!(erreur = %e, "plan PPMS non retiré du stockage");
        }
        Ok(())
    }

    /// Fige une version datée du référentiel : chaque personnel est invité à dire qu'il l'a lue.
    pub async fn ppms_publier_version_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        note: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<i32, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let note = note.trim();
        if note.chars().count() > 500 {
            return Err(refus("note : 500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("ppms_version:{etab}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let numero: i32 = sqlx::query_scalar(
            "SELECT coalesce(max(numero), 0) + 1 FROM ent_accueil_ppms_publication WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_ppms_publication (id, etablissement_id, numero, note, publiee_par, publiee_le)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(note)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role NOT IN ('parent', 'eleve')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "accueil.ppms",
                titre: "Nouvelle version du PPMS",
                corps: "Une nouvelle version des consignes de mise en sûreté est à lire.",
                eleve_id: None,
                objet_id: id,
                cle: format!("accueil.ppms:{id}"),
            },
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(numero)
    }

    /// La version en vigueur, avec l'accusé de l'acteur ; les gestionnaires voient aussi le suivi des lectures.
    pub async fn ppms_version_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Option<PpmsVersionDto>, EntDbError> {
        personnel(role)?;
        let gere = self
            .fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (Uuid, i32, String, DateTime<Utc>, bool, i64, i64);
        let l: Option<L> = sqlx::query_as(
            "SELECT p.id, p.numero, p.note, p.publiee_le,
                    EXISTS (SELECT 1 FROM ent_accueil_ppms_lecture l WHERE l.etablissement_id = $1
                             AND l.publication_id = p.id AND l.user_id = $2),
                    (SELECT count(*) FROM ent_accueil_ppms_lecture l WHERE l.etablissement_id = $1 AND l.publication_id = p.id),
                    (SELECT count(DISTINCT user_id) FROM ent_membership m WHERE m.etablissement_id = $1
                       AND m.role NOT IN ('parent', 'eleve'))
               FROM ent_accueil_ppms_publication p WHERE p.etablissement_id = $1 ORDER BY p.numero DESC LIMIT 1",
        )
        .bind(etab)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.map(
            |(id, numero, note, publiee_le, lue, lectures, personnels)| PpmsVersionDto {
                id,
                numero,
                note,
                publiee_le,
                lue,
                suivi: gere.then_some((lectures, personnels)),
            },
        ))
    }

    pub async fn ppms_accuser_lecture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        publication: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        personnel(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_accueil_ppms_lecture (id, etablissement_id, publication_id, user_id, lu_le)
             SELECT $1, $2, id, $4, $5 FROM ent_accueil_ppms_publication WHERE etablissement_id = $2 AND id = $3
             ON CONFLICT (etablissement_id, publication_id, user_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(publication)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            // Déjà lue (sans effet) ou version inconnue : on distingue.
            let connue: Option<(Uuid,)> =
                sqlx::query_as("SELECT id FROM ent_accueil_ppms_publication WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(publication)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            if connue.is_none() {
                return Err(DomainError::NotFound.into());
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Envoie aux familles un élément de la rubrique « communication ». Geste confirmé par une personne.
    pub async fn ppms_avertir_familles_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        element: Uuid,
    ) -> Result<usize, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT rubrique, titre, contenu, modifie_le FROM ent_accueil_ppms WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(element)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (rubrique, titre, contenu, modifie) =
            l.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if rubrique != "communication" || contenu.trim().is_empty() {
            return Err(conflit(
                "seul un message rédigé de la rubrique « communication » part aux familles",
            ));
        }
        let comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'parent'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let corps: String = contenu.chars().take(1000).collect();
        let n = notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "accueil.ppms_familles",
                titre: &titre,
                corps: &corps,
                eleve_id: None,
                objet_id: element,
                cle: format!("accueil.ppms_familles:{element}:{}", modifie.timestamp()),
            },
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
