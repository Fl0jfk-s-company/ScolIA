//! **Journal des effacements gardé hors de la base** (socle 27, R-RG22) : comptes anonymisés et établissements supprimés.
//!
//! * Un événement par objet du stockage : une nature, un identifiant, une date. Jamais un nom.
//! * L'événement est écrit **avant** la validation de l'effacement : si le stockage ne répond pas, rien n'est effacé ; rien ne
//!   s'efface donc sans être au journal.
//! * La base note ce qu'elle a appliqué (`cons_journal_effacement`). Restaurée, elle est en retard sur le journal :
//!   [`PgEnt::rejeu_verifier`] le voit au démarrage et ferme l'ENT jusqu'au rejeu.

use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Utc};
use ent_object::{ObjectStore, ObjectStoreError};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

/// Portée « toute la base » dans `cons_rejeu_etat`.
pub(crate) const TOUTE_LA_BASE: Uuid = Uuid::nil();

pub(crate) const JOURNAL_INTROUVABLE: EntDbError = EntDbError::ConflitDossier(
    "le journal des effacements est introuvable dans le stockage : vérifiez que c'est le bon stockage",
);

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NatureEffacement {
    Compte,
    Etablissement,
}

impl NatureEffacement {
    fn code(self) -> &'static str {
        match self {
            Self::Compte => "compte",
            Self::Etablissement => "etablissement",
        }
    }
}

/// Contenu d'un objet du journal.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Contenu {
    nature: NatureEffacement,
    id: Uuid,
    le: DateTime<Utc>,
}

/// Un effacement du journal que cette base n'a pas appliqué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffacementManquant {
    pub numero: i64,
    pub nature: NatureEffacement,
    pub id: Uuid,
}

fn cle(lignee: Uuid, numero: i64) -> String {
    ObjectStore::key_for(
        lignee,
        "journal_effacements",
        Uuid::from_u128(numero.max(0) as u128),
        "json",
    )
}

/// Note, dans la transaction qui efface, que la base a appliqué cet événement.
pub(crate) async fn noter_applique(
    c: &mut PgConnection,
    numero: i64,
    nature: NatureEffacement,
    id: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cons_journal_effacement (numero, nature, objet_id) VALUES ($1, $2, $3)",
    )
    .bind(numero)
    .bind(nature.code())
    .bind(id)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    async fn journal_position(&self, c: &mut PgConnection) -> Result<(Uuid, i64), EntDbError> {
        sqlx::query_as(
            "SELECT lignee, (SELECT COALESCE(max(numero), 0) FROM cons_journal_effacement) FROM cons_rejeu_etat WHERE portee = $1",
        )
        .bind(TOUTE_LA_BASE)
        .fetch_one(c)
        .await
        .map_err(db)
    }

    /// Écrit un effacement au journal, à appeler **juste avant** de valider la transaction `c` qui efface.
    pub(crate) async fn journaliser_effacement(
        &self,
        c: &mut PgConnection,
        nature: NatureEffacement,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        // Un seul numéro à la fois, jusqu'à la validation.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cons_journal_effacement', 0))")
            .execute(&mut *c)
            .await
            .map_err(db)?;
        let (lignee, dernier) = self.journal_position(c).await?;
        let contenu = serde_json::to_vec(&Contenu {
            nature,
            id,
            le: Utc::now(),
        })
        .map_err(|_| EntDbError::ConflitDossier("journal des effacements illisible"))?;
        match self.objet_put(&cle(lignee, dernier + 1), &contenu).await {
            Ok(_) => {}
            // Le numéro existe déjà : cette base est en retard sur le journal.
            Err(EntDbError::Object(ObjectStoreError::Immutable)) => {
                return Err(EntDbError::ConflitDossier(
                    "des effacements restent à rejouer (ent-api rejouer-suppressions) : rien n'est effacé",
                ))
            }
            Err(e) => return Err(e),
        }
        noter_applique(c, dernier + 1, nature, id).await
    }

    /// Événements du journal que cette base n'a pas appliqués, dans l'ordre.
    pub async fn journal_manquants(&self) -> Result<Vec<EffacementManquant>, EntDbError> {
        let mut c = self.pool().acquire().await.map_err(db)?;
        let (lignee, dernier) = self.journal_position(&mut c).await?;
        drop(c);
        if dernier > 0 && !self.objet_existe(&cle(lignee, dernier)).await? {
            return Err(JOURNAL_INTROUVABLE);
        }
        let mut v = Vec::new();
        for numero in dernier + 1.. {
            let octets = match self.objet_get(&cle(lignee, numero)).await {
                Ok(o) => o,
                Err(EntDbError::Object(ObjectStoreError::NotFound(_))) => break,
                Err(e) => return Err(e),
            };
            let e: Contenu = serde_json::from_slice(&octets)
                .map_err(|_| EntDbError::ConflitDossier("journal des effacements illisible"))?;
            v.push(EffacementManquant {
                numero,
                nature: e.nature,
                id: e.id,
            });
        }
        Ok(v)
    }

    /// Le stockage a été perdu : réécrit le journal d'après ce que la base a appliqué.
    pub async fn journal_reconstruire(&self) -> Result<usize, EntDbError> {
        let mut c = self.pool().acquire().await.map_err(db)?;
        let (lignee, _) = self.journal_position(&mut c).await?;
        let lignes: Vec<(i64, String, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT numero, nature, objet_id, fait_le FROM cons_journal_effacement ORDER BY numero",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        drop(c);
        let mut n = 0;
        for (numero, nature, id, le) in lignes {
            let cle = cle(lignee, numero);
            if self.objet_existe(&cle).await? {
                continue;
            }
            let nature = if nature == "compte" {
                NatureEffacement::Compte
            } else {
                NatureEffacement::Etablissement
            };
            let contenu = serde_json::to_vec(&Contenu { nature, id, le })
                .map_err(|_| EntDbError::ConflitDossier("journal des effacements illisible"))?;
            self.objet_put(&cle, &contenu).await?;
            n += 1;
        }
        Ok(n)
    }

    /// Ferme (`true`) ou rouvre (`false`) l'ENT, pour un établissement ou pour toute la base.
    pub(crate) async fn rejeu_marquer(
        &self,
        portee: Uuid,
        attendu: bool,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO cons_rejeu_etat (portee, attendu, lignee)
             VALUES ($1, $2, CASE WHEN $1 = $3 THEN gen_random_uuid() END)
             ON CONFLICT (portee) DO UPDATE SET attendu = $2, maj_le = now(),
                    rejeu_depuis = CASE WHEN $2 THEN cons_rejeu_etat.rejeu_depuis END",
        )
        .bind(portee)
        .bind(attendu)
        .bind(TOUTE_LA_BASE)
        .execute(self.pool())
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Un rejeu est-il attendu, pour toute la base ou pour cet établissement (`None` : n'importe lequel) ?
    pub async fn rejeu_attendu(&self, etab: Option<Uuid>) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cons_rejeu_etat WHERE attendu AND ($1::uuid IS NULL OR portee IN ($1, $2)))",
        )
        .bind(etab)
        .bind(TOUTE_LA_BASE)
        .fetch_one(self.pool())
        .await
        .map_err(db)
    }

    /// Compare la base au journal, pour toute la base puis pour cet établissement, et ferme ce qui est en retard. Ne rouvre
    /// jamais : seul un rejeu réussi le fait. Une panne du stockage est une erreur.
    pub async fn rejeu_verifier(&self, etab: Uuid) -> Result<bool, EntDbError> {
        self.rejeu_verifier_base().await?;
        self.rejeu_verifier_registre(etab).await?;
        self.rejeu_attendu(Some(etab)).await
    }

    async fn rejeu_verifier_base(&self) -> Result<(), EntDbError> {
        if !self.journal_manquants().await?.is_empty() {
            self.rejeu_marquer(TOUTE_LA_BASE, true).await?;
        }
        Ok(())
    }

    /// Au démarrage : toute la base et chaque établissement. Rend vrai si un rejeu est attendu quelque part.
    pub async fn rejeu_verifier_partout(&self) -> Result<bool, EntDbError> {
        let mut echec = self.rejeu_verifier_base().await.err();
        for (etab, _) in self.conservation_etablissements().await? {
            if let Err(e) = self.rejeu_verifier_registre(etab).await {
                echec.get_or_insert(e);
            }
        }
        let attendu = self.rejeu_attendu(None).await?;
        match echec {
            // Déjà fermé : la panne n'y change rien.
            Some(e) if !attendu => Err(e),
            _ => Ok(attendu),
        }
    }
}
