//! Socle 45 (CDI), lot BIB11 : projets avec élèves inscrits (CDI-230, 231), paniers de commande et réception (CDI-234,
//! 237). **Aucun lien comptable** : ni engagement, ni visa, ni facture (le visa du socle 48 reste à brancher).
//!
//! * Un projet se crée par le documentaliste ; les élèves s'inscrivent par lui, par son créateur ou, si le réglage
//!   `inscriptions_projets_personnels` le permet, par tout le personnel. Un élève ne voit que ses projets.
//! * La réception crée les exemplaires (mêmes codes-barres que la saisie au catalogue) dans la même transaction.

use domain_eleve::{code_barres_depuis_numero, isbn13_depuis, DomaineExemplaire, NatureNotice};
use ent_auth::Action;
use ent_types::cdi_projets::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::cdi_portail::{reglages_tx, Lecteur};
use crate::cdi_reservation::exiger_module_actif;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

fn invalide(m: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, m)
}

/// Les projets de l'établissement (`eleve` : les seuls projets où il est inscrit, sans effectif ni gestion).
async fn projets_tx(
    c: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    gere_tous: bool,
    eleve: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<ProjetDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT p.id, p.titre, p.nature, p.description, p.debut, p.fin, p.clos_le IS NOT NULL,
                (SELECT count(*) FROM ent_cdi_projet_inscrit i WHERE i.etablissement_id = p.etablissement_id AND i.projet_id = p.id AND i.retire_le IS NULL),
                ($3 OR p.cree_par = $2)
           FROM ent_cdi_projet p
          WHERE p.etablissement_id = $1 AND ($5::uuid IS NULL OR p.id = $5)
            AND ($4::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_cdi_projet_inscrit i
                    WHERE i.etablissement_id = p.etablissement_id AND i.projet_id = p.id AND i.eleve_id = $4 AND i.retire_le IS NULL))
          ORDER BY (p.clos_le IS NOT NULL), p.cree_le DESC LIMIT 200",
    )
    .bind(etab)
    .bind(user)
    .bind(gere_tous)
    .bind(eleve)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| ProjetDto {
            id: r.get(0),
            titre: r.get(1),
            nature: r.get(2),
            description: r.get(3),
            debut: r.get(4),
            fin: r.get(5),
            clos: r.get(6),
            inscrits: if eleve.is_some() { 0 } else { r.get(7) },
            gere_inscrits: eleve.is_none() && r.get::<bool, _>(8),
        })
        .collect())
}

async fn commandes_tx(
    c: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<CommandeDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT k.id, k.fournisseur, k.libelle,
                CASE WHEN k.statut <> 'commandee' THEN k.statut
                     WHEN COALESCE(sum(l.quantite_recue), 0) = 0 THEN 'commandee'
                     WHEN bool_and(l.quantite_recue = l.quantite) THEN 'recue'
                     ELSE 'recue_partiellement' END,
                count(l.id), COALESCE(sum(l.quantite * l.prix_unitaire_centimes), 0)::bigint
           FROM ent_cdi_commande k
           LEFT JOIN ent_cdi_commande_ligne l ON l.etablissement_id = k.etablissement_id AND l.commande_id = k.id
          WHERE k.etablissement_id = $1 AND ($2::uuid IS NULL OR k.id = $2)
          GROUP BY k.id, k.etablissement_id, k.fournisseur, k.libelle, k.statut, k.cree_le
          ORDER BY k.cree_le DESC LIMIT 200",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| CommandeDto {
            id: r.get(0),
            fournisseur: r.get(1),
            libelle: r.get(2),
            statut: r.get(3),
            lignes: r.get(4),
            total_centimes: r.get(5),
        })
        .collect())
}

/// Verrouille la commande et retourne son statut enregistré.
async fn statut_commande(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<String, EntDbError> {
    sqlx::query_scalar(
        "SELECT statut FROM ent_cdi_commande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    // ── Projets ──

    async fn cdi_projet_lecteur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Lecteur, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        if l.personnel {
            Ok(l)
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn cdi_projets_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<ProjetDto>, EntDbError> {
        let l = self.cdi_projet_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let tous = l.moderateur
            || reglages_tx(&mut tx, etab)
                .await?
                .inscriptions_projets_personnels;
        let v = projets_tx(&mut tx, etab, user, tous, None, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// L'élève : ses seuls projets.
    pub async fn cdi_mes_projets_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<ProjetDto>, EntDbError> {
        let l = self.cdi_lecteur(etab, user, role).await?;
        let Some(eleve) = l.eleve else {
            return Ok(Vec::new());
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let v = projets_tx(&mut tx, etab, user, false, Some(eleve), None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_projet_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouveauProjetDto,
    ) -> Result<ProjetDto, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        if !texte_ligne(&n.titre, 1, 200) || n.description.chars().count() > 1000 {
            return Err(invalide(
                "un titre (200 caractères) et une description (1000) au plus",
            ));
        }
        if !NATURES_PROJET.iter().any(|(c, _)| *c == n.nature) {
            return Err(invalide("nature de projet inconnue"));
        }
        if matches!((n.debut, n.fin), (Some(d), Some(f)) if f < d) {
            return Err(invalide("la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_projet (id, etablissement_id, titre, nature, description, debut, fin, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(id)
            .bind(etab)
            .bind(n.titre.trim())
            .bind(&n.nature)
            .bind(n.description.trim())
            .bind(n.debut)
            .bind(n.fin)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = projets_tx(&mut tx, etab, user, true, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Le projet, si la session en gère les inscrits.
    async fn cdi_projet_gere(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
        l: &Lecteur,
        id: Uuid,
    ) -> Result<ProjetDto, EntDbError> {
        let tous = l.moderateur || reglages_tx(c, etab).await?.inscriptions_projets_personnels;
        let p = projets_tx(c, etab, user, tous, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        if p.gere_inscrits {
            Ok(p)
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn cdi_projet_detail_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DetailProjetDto, EntDbError> {
        let l = self.cdi_projet_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let projet = self.cdi_projet_gere(&mut tx, etab, user, &l, id).await?;
        // Un élève à la confidentialité renforcée n'est pas nommé dans une liste (CCD-09).
        let inscrits = sqlx::query(
            "SELECT i.eleve_id, CASE WHEN ent_eleve_confidentiel(i.etablissement_id, i.eleve_id) THEN 'Élève (identité réservée)'
                    ELSE trim(concat_ws(' ', e.prenom, e.nom)) END
               FROM ent_cdi_projet_inscrit i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.projet_id = $2 AND i.retire_le IS NULL ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| InscritDto { eleve_id: r.get(0), eleve: r.get(1) })
        .collect();
        tx.commit().await.map_err(db)?;
        Ok(DetailProjetDto { projet, inscrits })
    }

    pub async fn cdi_projet_inscrire_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        d: InscrireElevesDto,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_projet_lecteur(etab, user, role).await?;
        let mut eleves = d.eleve_ids;
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() || eleves.len() > 100 {
            return Err(invalide("choisissez de un à cent élèves"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if self
            .cdi_projet_gere(&mut tx, etab, user, &l, id)
            .await?
            .clos
        {
            return Err(conflit("ce projet est clos"));
        }
        let connus: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if connus != eleves.len() as i64 {
            return Err(introuvable());
        }
        for e in &eleves {
            sqlx::query("INSERT INTO ent_cdi_projet_inscrit (id, etablissement_id, projet_id, eleve_id, inscrit_par) VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(e)
                .bind(user)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_projet_desinscrire_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_projet_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        self.cdi_projet_gere(&mut tx, etab, user, &l, id).await?;
        let n = sqlx::query("UPDATE ent_cdi_projet_inscrit SET retire_le = now() WHERE etablissement_id = $1 AND projet_id = $2 AND eleve_id = $3 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Clôture : par le documentaliste ou le créateur du projet.
    pub async fn cdi_projet_clore_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let l = self.cdi_projet_lecteur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let n = sqlx::query("UPDATE ent_cdi_projet SET clos_le = now() WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL AND ($3 OR cree_par = $4)")
            .bind(etab)
            .bind(id)
            .bind(l.moderateur)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit(
                "projet déjà clos, ou vous n'en êtes pas responsable",
            ));
        }
        Ok(())
    }

    // ── Commandes et réception ──

    pub async fn cdi_commandes_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<CommandeDto>, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let v = commandes_tx(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_commande_detail_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DetailCommandeDto, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let commande = commandes_tx(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let lignes = sqlx::query(
            "SELECT id, notice_id, titre, isbn, quantite, quantite_recue, prix_unitaire_centimes
               FROM ent_cdi_commande_ligne WHERE etablissement_id = $1 AND commande_id = $2 ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| LigneCommandeDto {
            id: r.get(0),
            notice_id: r.get(1),
            titre: r.get(2),
            isbn: r.get(3),
            quantite: r.get(4),
            quantite_recue: r.get(5),
            prix_unitaire_centimes: r.get(6),
        })
        .collect();
        tx.commit().await.map_err(db)?;
        Ok(DetailCommandeDto { commande, lignes })
    }

    pub async fn cdi_commande_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouvelleCommandeDto,
    ) -> Result<CommandeDto, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        if !texte_ligne(&n.fournisseur, 1, 200) || !texte_ligne(&n.libelle, 1, 200) {
            return Err(invalide("fournisseur et libellé : 1 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_commande (id, etablissement_id, fournisseur, libelle, cree_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(n.fournisseur.trim())
            .bind(n.libelle.trim())
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = commandes_tx(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_commande_ligne_ajouter_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        commande: Uuid,
        n: NouvelleLigneDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        if !texte_ligne(&n.titre, 1, 500) || !(1..=200).contains(&n.quantite) {
            return Err(invalide("un titre et une quantité de 1 à 200"));
        }
        if matches!(n.prix_unitaire_centimes, Some(p) if !(0..=100_000_000).contains(&p)) {
            return Err(invalide("prix invalide"));
        }
        let isbn = match n.isbn.trim() {
            "" => None,
            t => Some(isbn13_depuis(t).ok_or_else(|| invalide("ISBN invalide"))?),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if statut_commande(&mut tx, etab, commande).await? != "panier" {
            return Err(conflit(
                "la commande est déjà partie : on ne l'allonge plus",
            ));
        }
        // La notice : celle donnée, sinon celle de l'ISBN s'il est déjà au catalogue (CDI-237).
        let notice: Option<Uuid> = match n.notice_id {
            Some(x) => Some(
                sqlx::query_scalar("SELECT id FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 AND etat = 'active'")
                    .bind(etab)
                    .bind(x)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
                    .ok_or_else(introuvable)?,
            ),
            None => sqlx::query_scalar("SELECT id FROM ent_cdi_notice WHERE etablissement_id = $1 AND isbn13 = $2 AND etat = 'active' LIMIT 1")
                .bind(etab)
                .bind(&isbn)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
        };
        if let Some(s) = n.suggestion_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_suggestion WHERE etablissement_id = $1 AND id = $2 AND statut = 'retenue')")
                .bind(etab)
                .bind(s)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !ok {
                return Err(conflit(
                    "seule une suggestion retenue s'ajoute à une commande",
                ));
            }
        }
        sqlx::query(
            "INSERT INTO ent_cdi_commande_ligne (id, etablissement_id, commande_id, notice_id, titre, isbn, quantite, prix_unitaire_centimes, suggestion_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(commande)
        .bind(notice)
        .bind(n.titre.trim())
        .bind(isbn)
        .bind(n.quantite)
        .bind(n.prix_unitaire_centimes)
        .bind(n.suggestion_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_commande_ligne_retirer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        commande: Uuid,
        ligne: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if statut_commande(&mut tx, etab, commande).await? != "panier" {
            return Err(conflit("la commande est déjà partie"));
        }
        let n = sqlx::query("DELETE FROM ent_cdi_commande_ligne WHERE etablissement_id = $1 AND commande_id = $2 AND id = $3")
            .bind(etab)
            .bind(commande)
            .bind(ligne)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Le documentaliste note la commande comme passée ; les suggestions servies passent « commandées ».
    pub async fn cdi_commande_envoyer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if statut_commande(&mut tx, etab, id).await? != "panier" {
            return Err(conflit("la commande n'est plus un panier"));
        }
        let lignes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cdi_commande_ligne WHERE etablissement_id = $1 AND commande_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if lignes == 0 {
            return Err(conflit("le panier est vide"));
        }
        sqlx::query("UPDATE ent_cdi_commande SET statut = 'commandee', commandee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cdi_suggestion s SET statut = 'commandee' FROM ent_cdi_commande_ligne l
              WHERE s.etablissement_id = $1 AND l.etablissement_id = $1 AND l.commande_id = $2 AND l.suggestion_id = s.id AND s.statut = 'retenue'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Annulation tant que rien n'est reçu ; les suggestions redeviennent « retenues ».
    pub async fn cdi_commande_annuler_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        if statut_commande(&mut tx, etab, id).await? == "annulee" {
            return Err(conflit("la commande est déjà annulée"));
        }
        let recu: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_commande_ligne WHERE etablissement_id = $1 AND commande_id = $2 AND quantite_recue > 0)")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if recu {
            return Err(conflit(
                "des documents sont déjà reçus : la commande ne s'annule plus",
            ));
        }
        sqlx::query("UPDATE ent_cdi_commande SET statut = 'annulee', annulee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cdi_suggestion s SET statut = 'retenue' FROM ent_cdi_commande_ligne l
              WHERE s.etablissement_id = $1 AND l.etablissement_id = $1 AND l.commande_id = $2 AND l.suggestion_id = s.id AND s.statut = 'commandee'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// CDI-237 : réception (partielle ou totale) d'une ligne ; les exemplaires sont créés avec leurs codes-barres.
    pub async fn cdi_commande_receptionner_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        ligne: Uuid,
        r: ReceptionnerDto,
    ) -> Result<ReceptionDto, EntDbError> {
        self.pret_exiger(etab, user, role, Action::CdiCataloguer)
            .await?;
        self.pret_exiger(etab, user, role, Action::CdiExemplaires)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let commande: Uuid = sqlx::query_scalar("SELECT commande_id FROM ent_cdi_commande_ligne WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(ligne)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut_commande(&mut tx, etab, commande).await? != "commandee" {
            return Err(conflit("seule une commande passée se réceptionne"));
        }
        let l = sqlx::query("SELECT notice_id, quantite, quantite_recue, prix_unitaire_centimes FROM ent_cdi_commande_ligne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(ligne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let liee: Option<Uuid> = l.get(0);
        let reste: i32 = l.get::<i32, _>(1) - l.get::<i32, _>(2);
        let prix: Option<i64> = l.get(3);
        if r.quantite < 1 || r.quantite > reste {
            return Err(conflit("la quantité dépasse ce qui reste à recevoir"));
        }
        let notice = match (liee, r.notice_id) {
            (Some(a), Some(b)) if a != b => {
                return Err(conflit("cette ligne est déjà liée à une autre notice"))
            }
            (Some(a), _) => a,
            (None, Some(b)) => b,
            (None, None) => {
                return Err(conflit(
                    "cataloguez d'abord le document, puis choisissez sa notice",
                ))
            }
        };
        let n = sqlx::query("SELECT nature_code, cote FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 AND etat = 'active'")
            .bind(etab)
            .bind(notice)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if matches!(NatureNotice::parse(&n.get::<String, _>(0)), Some(x) if !x.physique()) {
            return Err(conflit(
                "cette nature de notice n'a pas d'exemplaire physique",
            ));
        }
        let cote: Option<String> = n.get(1);
        let actif: Option<bool> = sqlx::query_scalar(
            "SELECT actif FROM ent_cdi_localisation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(r.localisation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actif != Some(true) {
            return Err(conflit("choisissez une localisation active"));
        }
        let mut codes = Vec::new();
        for _ in 0..r.quantite {
            let numero: i64 = sqlx::query_scalar(
                "INSERT INTO ent_cdi_compteur (etablissement_id, dernier_numero) VALUES ($1, 1)
                 ON CONFLICT (etablissement_id) DO UPDATE SET dernier_numero = ent_cdi_compteur.dernier_numero + 1, modifie_le = now()
                 RETURNING dernier_numero",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let code = code_barres_depuis_numero(numero as u64)
                .ok_or_else(|| conflit("le compteur de codes-barres est épuisé"))?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_exemplaire (id, etablissement_id, domaine, notice_id, code_barres, cote, localisation_id, etat,
                        acquisition_mode, acquis_le, prix_centimes, cree_par, modifie_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,'neuf','achat',ent_aujourdhui_etab($2),$8,$9,$9)",
            )
            .bind(id)
            .bind(etab)
            .bind(DomaineExemplaire::Cdi.code())
            .bind(notice)
            .bind(&code)
            .bind(&cote)
            .bind(r.localisation_id)
            .bind(prix)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_exemplaire(
                &mut tx,
                etab,
                id,
                "creation",
                None,
                Some("disponible/neuf"),
                user,
                None,
            )
            .await?;
            codes.push(code);
        }
        sqlx::query("UPDATE ent_cdi_commande_ligne SET quantite_recue = quantite_recue + $3, notice_id = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(ligne)
            .bind(r.quantite)
            .bind(notice)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_cdi_reception (id, etablissement_id, ligne_id, quantite, localisation_id, recu_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(ligne)
            .bind(r.quantite)
            .bind(r.localisation_id)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ReceptionDto {
            codes_barres: codes,
        })
    }
}
