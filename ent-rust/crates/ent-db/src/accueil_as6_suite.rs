//! Socle 14, AS6 (suite) : rattacher un visiteur à une personne connue (ACS-201), dire si une ressemblance avec une
//! personne refusée est la même personne ou un homonyme (ACS-217), tenir le registre des livraisons (ACS-224).

use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::accueil::*;
use uuid::Uuid;

impl PgEnt {
    /// Personnes connues (personnel et responsables) dont le nom contient `q`, pour rattacher un visiteur.
    pub async fn personnes_connues_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<PersonneConnueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let q = q.trim();
        if q.chars().count() < 3 {
            return Err(refus("trois lettres au moins"));
        }
        let motif = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT u.id, u.display_name, bool_and(m.role = 'parent') FROM ent_membership m
               JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role <> 'eleve' AND u.display_name ILIKE $2
              GROUP BY u.id, u.display_name ORDER BY u.display_name LIMIT 10",
        )
        .bind(etab)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(user_id, nom, parent)| PersonneConnueDto {
                user_id,
                nom,
                qualite: if parent {
                    "Responsable d'élève"
                } else {
                    "Personnel"
                }
                .to_string(),
            })
            .collect())
    }

    pub async fn rattacher_visiteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        visite: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_visite SET visiteur_user_id = $3
              WHERE etablissement_id = $1 AND id = $2 AND visiteur_user_id IS NULL AND anonymise_le IS NULL
                AND EXISTS (SELECT 1 FROM ent_membership m
                             WHERE m.etablissement_id = $1 AND m.user_id = $3 AND m.role <> 'eleve')",
        )
        .bind(etab)
        .bind(visite)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "visite introuvable, déjà rattachée, ou personne inconnue de l'établissement",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ressemblances à vérifier, avec la consigne. Le motif du refus reste à la direction (liste des refus).
    pub async fn rapprochements_a_verifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RapprochementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT r.id, coalesce(v.nom, ''), coalesce(v.prenom, ''), a.consigne, r.cree_le
               FROM ent_accueil_rapprochement r
               JOIN ent_accueil_visite v ON v.id = r.visite_id AND v.etablissement_id = r.etablissement_id
               JOIN ent_accueil_acces_refuse a ON a.id = r.refus_id AND a.etablissement_id = r.etablissement_id
              WHERE r.etablissement_id = $1 AND r.statut = 'a_verifier' ORDER BY r.cree_le LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, nom, prenom, consigne, cree_le)| RapprochementDto {
                id,
                visiteur: format!("{nom} {prenom}").trim().to_string(),
                consigne,
                cree_le,
            })
            .collect())
    }

    pub async fn decider_rapprochement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        meme_personne: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_rapprochement SET statut = $3, decide_par = $4, decide_le = $5
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'a_verifier'",
        )
        .bind(etab)
        .bind(id)
        .bind(if meme_personne {
            "meme_personne"
        } else {
            "homonyme"
        })
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("rapprochement introuvable ou déjà tranché"));
        }
        if meme_personne {
            let comptes = self
                .porteurs_du_droit_conn(&mut tx, etab, Action::AccueilSecuriteValider)
                .await?;
            crate::accueil_as10::remettre(
                &mut tx,
                etab,
                &comptes,
                "accueil.danger",
                "Accueil : personne refusée confirmée",
                "L'accueil confirme qu'un visiteur est une personne à qui l'accès est refusé. Ouvrez ScolIA.",
                id,
                &format!("accueil.acces_refuse_confirme:{id}"),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Livraisons non retirées, puis retirées des sept derniers jours.
    pub async fn livraisons_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<LivraisonDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            String,
            String,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT l.id, l.transporteur, l.description, u.display_name, l.service, l.recue_le, l.retiree_le, l.retrait_nom
               FROM ent_accueil_livraison l LEFT JOIN ent_user u ON u.id = l.destinataire_user_id
              WHERE l.etablissement_id = $1 AND (l.retiree_le IS NULL OR l.retiree_le > $2 - interval '7 days')
              ORDER BY (l.retiree_le IS NOT NULL), l.recue_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    transporteur,
                    description,
                    destinataire,
                    service,
                    recue_le,
                    retiree_le,
                    retrait_nom,
                )| LivraisonDto {
                    id,
                    transporteur,
                    description,
                    destinataire: destinataire.or(service).unwrap_or_default(),
                    recue_le,
                    retiree_le,
                    retrait_nom,
                },
            )
            .collect())
    }

    /// Note l'arrivée d'un colis ; la personne destinataire est prévenue (sans le contenu).
    pub async fn recevoir_livraison_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &LivraisonSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let transporteur = b.transporteur.trim();
        let description = b.description.trim();
        let service = b
            .service
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if transporteur.is_empty() || transporteur.chars().count() > 80 {
            return Err(refus("transporteur : 1 à 80 caractères"));
        }
        if description.is_empty() || description.chars().count() > 200 {
            return Err(refus("description : 1 à 200 caractères"));
        }
        if b.destinataire_user_id.is_none() && service.is_none() {
            return Err(refus("indiquer la personne ou le service destinataire"));
        }
        if service.is_some_and(|s| s.chars().count() > 80) {
            return Err(refus("service : 80 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(u) = b.destinataire_user_id {
            let personnel: Option<(Uuid,)> = sqlx::query_as(
                "SELECT user_id FROM ent_membership
                  WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve')",
            )
            .bind(etab)
            .bind(u)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if personnel.is_none() {
                return Err(refus(
                    "le destinataire n'est pas du personnel de l'établissement",
                ));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_livraison
                (id, etablissement_id, transporteur, description, destinataire_user_id, service, recue_le, recue_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(transporteur)
        .bind(description)
        .bind(b.destinataire_user_id)
        .bind(service)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(u) = b.destinataire_user_id {
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "accueil.livraison",
                    titre: "Un colis vous attend à l'accueil",
                    corps: "Une livraison est arrivée pour vous. Passez à l'accueil.",
                    eleve_id: None,
                    objet_id: id,
                    cle: format!("accueil.livraison:{id}"),
                },
                &[u],
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn retirer_livraison_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        nom: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let nom = Some(nom.trim()).filter(|n| !n.is_empty());
        if nom.is_some_and(|n| n.chars().count() > 80) {
            return Err(refus("nom : 80 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_livraison SET retiree_le = $3, retiree_par = $4, retrait_nom = $5
              WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .bind(nom)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("livraison introuvable ou déjà retirée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
