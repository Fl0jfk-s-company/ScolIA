//! Socle 42, lot V15a (migration 739) : conservation et purge des données de voyage (conception §21.3, NJ-28, R-S42).
//!
//! - Les **durées de conservation** par catégorie ont un défaut dans le code (`CATEGORIES`) ; un établissement peut seulement les
//!   **raccourcir** (jamais les allonger ; les pièces comptables, soumises à l'obligation légale, ne se raccourcissent pas).
//! - Les purges réalisées ici portent sur ce qui vit dans cette base : **coordonnées de chauffeur** (rattrapage des dossiers
//!   terminés) et **courriers entrants non rattachés** (pièces comprises ; les clés d'objet à supprimer du stockage sont rendues à
//!   l'appelant). Les autres catégories sont déclarées (durée affichée) et relèvent des lots qui portent leurs données.
//! - Chaque purge laisse une trace en ajout seul : catégorie, nombre de lignes et d'objets, jour, auteur — jamais un nom.
//! - Geste de direction (`voyages.valider`). Rien n'est envoyé (R-SV3).

use chrono::{DateTime, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::interdit;
use crate::voyages_repo::tx;

/// (catégorie, durée par défaut en jours, modifiable à la baisse, purge appliquée par cette base).
pub const CATEGORIES: [(&str, i32, bool, bool); 8] = [
    ("contacts_chauffeur", 0, true, true),
    ("courrier_non_rattache", 90, true, true),
    ("copies_identite", 31, true, true),
    ("fiches_hors_ligne", 1, true, false),
    ("journal_photos", 15, true, false),
    ("autorisations_parentales", 365, true, false),
    ("dossier", 1826, true, false),
    ("pieces_comptables", 3650, false, false),
];

#[derive(Debug, Clone, Serialize)]
pub struct RegleVue {
    pub categorie: &'static str,
    pub duree_defaut_jours: i32,
    pub duree_jours: i32,
    pub personnalisee: bool,
    pub modifiable: bool,
    /// La purge de cette catégorie s'exécute depuis cette base.
    pub purge_ici: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegleSaisie {
    pub duree_jours: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EcheanceVue {
    pub categorie: &'static str,
    pub a_purger: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurgeVue {
    pub categorie: String,
    pub nb_lignes: i64,
    /// Clés d'objets à supprimer du stockage (pièces des courriers purgés).
    pub objets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PurgeTrace {
    pub categorie: String,
    pub nb_lignes: i32,
    pub nb_objets: i32,
    pub fait_le: DateTime<Utc>,
}

fn categorie_connue(c: &str) -> Option<&'static (&'static str, i32, bool, bool)> {
    CATEGORIES.iter().find(|x| x.0 == c)
}

impl PgEnt {
    async fn conservation_droit(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        if self.voyages_droits(a).await?.contains(&Action::VoyagesValider) {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    async fn durees(&self, conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<Vec<(String, i32)>, EntDbError> {
        sqlx::query_as("SELECT categorie, duree_jours FROM ent_sortie_conservation_regle WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(conn)
            .await
            .map_err(db)
    }

    /// Les durées de conservation en vigueur.
    pub async fn voyage_conservation_regles(&self, a: &Acteur<'_>) -> Result<Vec<RegleVue>, EntDbError> {
        self.conservation_droit(a).await?;
        let mut t = tx(self, a).await?;
        let propres = self.durees(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(CATEGORIES
            .iter()
            .map(|(c, d, modif, ici)| {
                let propre = propres.iter().find(|(k, _)| k == c).map(|(_, v)| *v);
                RegleVue { categorie: c, duree_defaut_jours: *d, duree_jours: propre.unwrap_or(*d), personnalisee: propre.is_some(), modifiable: *modif, purge_ici: *ici }
            })
            .collect())
    }

    /// Raccourcit la durée d'une catégorie (jamais au-delà du défaut du code).
    pub async fn voyage_conservation_regler(&self, a: &Acteur<'_>, categorie: &str, saisie: RegleSaisie) -> Result<(), EntDbError> {
        self.conservation_droit(a).await?;
        let Some((_, defaut, modifiable, _)) = categorie_connue(categorie) else { return Err(invalide()) };
        if !*modifiable || saisie.duree_jours < 0 || saisie.duree_jours > *defaut {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_sortie_conservation_regle (id, etablissement_id, categorie, duree_jours, modifiee_par_user_id)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, categorie)
             DO UPDATE SET duree_jours = EXCLUDED.duree_jours, modifiee_le = now(), modifiee_par_user_id = EXCLUDED.modifiee_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(categorie)
        .bind(saisie.duree_jours)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce qui est échu et pas encore purgé, pour les catégories purgées depuis cette base.
    pub async fn voyage_conservation_echeances(&self, a: &Acteur<'_>) -> Result<Vec<EcheanceVue>, EntDbError> {
        self.conservation_droit(a).await?;
        let mut t = tx(self, a).await?;
        let propres = self.durees(&mut t, a.etablissement_id).await?;
        let duree = |c: &str| propres.iter().find(|(k, _)| k == c).map(|(_, v)| *v).or_else(|| categorie_connue(c).map(|x| x.1)).unwrap_or(0);
        let contacts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_commande c JOIN ent_sortie s ON s.etablissement_id = c.etablissement_id AND s.id = c.sortie_id
              WHERE c.etablissement_id = $1 AND s.etat IN ('close','refusee','annulee')
                AND (c.chauffeur_nom IS NOT NULL OR c.chauffeur_tel IS NOT NULL)",
        )
        .bind(a.etablissement_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let courrier: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM ent_courrier_entrant e WHERE e.etablissement_id = $1 AND {COURRIER_ECHU}"))
            .bind(a.etablissement_id)
            .bind(duree("courrier_non_rattache"))
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        let copies: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_piece_depot d
               JOIN ent_sortie_piece_demandee pd ON pd.etablissement_id = d.etablissement_id AND pd.id = d.piece_id
               JOIN ent_sortie s ON s.etablissement_id = pd.etablissement_id AND s.id = pd.sortie_id
              WHERE d.etablissement_id = $1 AND s.fin + make_interval(days => $2) < now()",
        )
        .bind(a.etablissement_id)
        .bind(duree("copies_identite"))
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(vec![
            EcheanceVue { categorie: "contacts_chauffeur", a_purger: contacts },
            EcheanceVue { categorie: "courrier_non_rattache", a_purger: courrier },
            EcheanceVue { categorie: "copies_identite", a_purger: copies },
        ])
    }

    /// Exécute la purge d'une catégorie échue ; trace laissée. Les catégories dont `purge_ici` est vrai s'exécutent ici.
    pub async fn voyage_conservation_purger(&self, a: &Acteur<'_>, categorie: &str) -> Result<PurgeVue, EntDbError> {
        self.conservation_droit(a).await?;
        if !categorie_connue(categorie).map(|x| x.3).unwrap_or(false) {
            return Err(invalide());
        }
        self.purger_categorie(a.etablissement_id, Some(a.user_id), categorie, true).await
    }

    /// Passage quotidien : purge toutes les catégories échues d'un établissement, sans acteur (aucune trace si rien n'était échu).
    /// Retourne le nombre de lignes purgées.
    pub async fn voyages_conservation_passage(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut total = 0usize;
        for (categorie, _, _, ici) in CATEGORIES {
            if ici {
                total += self.purger_categorie(etab, None, categorie, false).await?.nb_lignes as usize;
            }
        }
        Ok(total)
    }

    /// Cœur de la purge. Une fois la transaction validée, chaque fichier est détruit du stockage puis marqué supprimé au
    /// registre. Une destruction qui échoue laisse la ligne du registre intacte : plus rien ne référence le fichier, le balayage
    /// quotidien des objets orphelins (`passages_quotidiens`, famille `fichiers_voyages`) le reprend.
    async fn purger_categorie(&self, etab: Uuid, par: Option<Uuid>, categorie: &str, toujours_tracer: bool) -> Result<PurgeVue, EntDbError> {
        let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let propres = self.durees(&mut t, etab).await?;
        let jours = propres.iter().find(|(k, _)| k == categorie).map(|(_, v)| *v).or_else(|| categorie_connue(categorie).map(|x| x.1)).unwrap_or(0);
        let (nb, objets): (i64, Vec<String>) = match categorie {
            "contacts_chauffeur" => {
                let n = sqlx::query(
                    "UPDATE ent_sortie_commande c SET chauffeur_nom = NULL, chauffeur_tel = NULL, contacts_effaces_le = now()
                      FROM ent_sortie s
                      WHERE c.etablissement_id = $1 AND s.etablissement_id = c.etablissement_id AND s.id = c.sortie_id
                        AND s.etat IN ('close','refusee','annulee') AND (c.chauffeur_nom IS NOT NULL OR c.chauffeur_tel IS NOT NULL)",
                )
                .bind(etab)
                .execute(&mut *t)
                .await
                .map_err(db)?
                .rows_affected();
                (n as i64, Vec::new())
            }
            "copies_identite" => {
                // Pièces déposées par les familles : détruites `jours` jours après la fin du séjour (jamais avant son terme). Seule la
                // date de fin compte (prolongée ou reportée, elle bouge avec le séjour) : une sortie dont personne n'a saisi le
                // retour ne garde pas des copies d'identité indéfiniment, et plus aucun dépôt n'y est possible.
                let objets: Vec<String> = sqlx::query_scalar(
                    "DELETE FROM ent_sortie_piece_depot d USING ent_sortie_piece_demandee pd, ent_sortie s
                      WHERE d.etablissement_id = $1 AND pd.etablissement_id = d.etablissement_id AND pd.id = d.piece_id
                        AND s.etablissement_id = pd.etablissement_id AND s.id = pd.sortie_id
                        AND s.fin + make_interval(days => $2) < now()
                      RETURNING d.cle_objet",
                )
                .bind(etab)
                .bind(jours)
                .fetch_all(&mut *t)
                .await
                .map_err(db)?;
                (objets.len() as i64, objets)
            }
            _ => {
                let ids: Vec<Uuid> = sqlx::query_scalar(&format!("SELECT e.id FROM ent_courrier_entrant e WHERE e.etablissement_id = $1 AND {COURRIER_ECHU} FOR UPDATE"))
                    .bind(etab)
                    .bind(jours)
                    .fetch_all(&mut *t)
                    .await
                    .map_err(db)?;
                let objets: Vec<String> = sqlx::query_scalar("DELETE FROM ent_courrier_piece WHERE etablissement_id = $1 AND courrier_id = ANY($2) RETURNING cle_objet")
                    .bind(etab)
                    .bind(&ids)
                    .fetch_all(&mut *t)
                    .await
                    .map_err(db)?;
                sqlx::query("DELETE FROM ent_courrier_entrant WHERE etablissement_id = $1 AND id = ANY($2)")
                    .bind(etab)
                    .bind(&ids)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                (ids.len() as i64, objets)
            }
        };
        // Un devis repris d'un courrier garde le même fichier au dossier de la sortie : celui-là n'est jamais détruit ici.
        let objets: Vec<String> = sqlx::query_scalar(
            "SELECT c FROM unnest($2::text[]) c
              WHERE NOT EXISTS (SELECT 1 FROM ent_sortie_document x WHERE x.etablissement_id = $1 AND x.cle_objet = c)",
        )
        .bind(etab)
        .bind(&objets)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        if nb > 0 || toujours_tracer {
            sqlx::query("INSERT INTO ent_sortie_purge (id, etablissement_id, categorie, nb_lignes, nb_objets, fait_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(categorie)
                .bind(nb as i32)
                .bind(objets.len() as i32)
                .bind(par)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        t.commit().await.map_err(db)?;
        for cle in &objets {
            if let Err(e) = self.objet_supprimer(cle).await {
                tracing::warn!(%etab, erreur = ?std::mem::discriminant(&e), "conservation : fichier non détruit du stockage, repris par le balayage quotidien");
                continue;
            }
            let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            crate::objets::marquer_objet_supprime(&mut *t, etab, cle).await?;
            t.commit().await.map_err(db)?;
        }
        Ok(PurgeVue { categorie: categorie.to_string(), nb_lignes: nb, objets })
    }

    /// Les purges déjà faites (les plus récentes d'abord).
    pub async fn voyage_conservation_purges(&self, a: &Acteur<'_>) -> Result<Vec<PurgeTrace>, EntDbError> {
        self.conservation_droit(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as(
            "SELECT categorie, nb_lignes, nb_objets, fait_le FROM ent_sortie_purge WHERE etablissement_id = $1 ORDER BY fait_le DESC, id LIMIT 200",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }
}

/// Un courrier échu : non rattaché à une sortie, reçu depuis plus de `$2` jours, sans devis qui s'y appuie.
const COURRIER_ECHU: &str = "e.statut IN ('a_trier','ignore') AND e.sortie_id IS NULL AND e.recu_le < now() - make_interval(days => $2)
     AND NOT EXISTS (SELECT 1 FROM ent_sortie_devis d WHERE d.etablissement_id = e.etablissement_id AND d.courrier_id = e.id)";
