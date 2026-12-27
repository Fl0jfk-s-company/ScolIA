//! **Journal des effacements gardé hors de la base** (socle 27, R-RG22) : comptes anonymisés et établissements supprimés.
//!
//! * Un événement par objet du stockage : une nature, un identifiant, une date. Jamais un nom.
//! * L'événement est écrit **avant** la validation de l'effacement : si le stockage ne répond pas, rien n'est effacé ; rien ne
//!   s'efface donc sans être au journal.
//! * Une fois l'effacement validé, un second objet le **confirme**. Un événement sans confirmation n'a jamais été validé : il ne se
//!   rejoue pas (dans le doute, on n'efface pas) et ne ferme pas l'ENT.
//! * Un **témoin** est posé dans le stockage : s'il n'y est plus, c'est un autre stockage, pas un journal vide.
//! * La base note ce qu'elle a appliqué (`cons_journal_effacement`). Restaurée, elle est en retard sur le journal :
//!   [`PgEnt::rejeu_verifier`] le voit au démarrage et ferme l'ENT jusqu'au rejeu.

use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Utc};
use ent_object::{ObjectStore, ObjectStoreError};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};
use uuid::Uuid;

/// Portée « toute la base » dans `cons_rejeu_etat`.
pub(crate) const TOUTE_LA_BASE: Uuid = Uuid::nil();

pub(crate) const JOURNAL_INTROUVABLE: EntDbError = EntDbError::ConflitDossier(
    "le journal des effacements est introuvable dans le stockage : vérifiez que c'est le bon stockage",
);

const JOURNAL_ILLISIBLE: EntDbError =
    EntDbError::ConflitDossier("journal des effacements illisible");

/// Portées que ce processus n'a pas pu comparer au journal à son démarrage : fermées jusqu'à une vérification réussie.
static A_VERIFIER: LazyLock<Mutex<HashSet<Uuid>>> = LazyLock::new(Mutex::default);

fn a_verifier() -> std::sync::MutexGuard<'static, HashSet<Uuid>> {
    A_VERIFIER.lock().unwrap_or_else(|e| e.into_inner())
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NatureEffacement {
    Compte,
    Etablissement,
    /// Événement écrit au journal mais jamais validé : le numéro est pris, rien n'a été effacé.
    Annule,
}

impl NatureEffacement {
    fn code(self) -> &'static str {
        match self {
            Self::Compte => "compte",
            Self::Etablissement => "etablissement",
            Self::Annule => "annule",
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

/// Un événement du journal que cette base ne connaît pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EvenementManquant {
    pub numero: i64,
    /// [`NatureEffacement::Annule`] : jamais validé, rien à refaire.
    pub nature: NatureEffacement,
    pub id: Uuid,
}

fn cle_de(lignee: Uuid, espace: &str, numero: i64) -> String {
    ObjectStore::key_for(
        lignee,
        espace,
        Uuid::from_u128(numero.max(0) as u128),
        "json",
    )
}

fn cle(lignee: Uuid, numero: i64) -> String {
    cle_de(lignee, "journal_effacements", numero)
}

fn cle_confirmation(lignee: Uuid, numero: i64) -> String {
    cle_de(lignee, "journal_effacements_valides", numero)
}

/// Le numéro 0 n'est jamais un événement.
fn cle_temoin(lignee: Uuid) -> String {
    cle(lignee, 0)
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
    /// Un seul lecteur ou écrivain du journal à la fois, jusqu'à la fin de la transaction : un effacement en cours de validation est
    /// attendu, jamais pris pour un retard. Rend la lignée et le dernier numéro connu de la base.
    async fn journal_verrouiller(&self, c: &mut PgConnection) -> Result<(Uuid, i64), EntDbError> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cons_journal_effacement', 0))")
            .execute(&mut *c)
            .await
            .map_err(db)?;
        sqlx::query_as(
            "SELECT lignee, (SELECT COALESCE(max(numero), 0) FROM cons_journal_effacement) FROM cons_rejeu_etat WHERE portee = $1",
        )
        .bind(TOUTE_LA_BASE)
        .fetch_one(c)
        .await
        .map_err(db)
    }

    /// Le stockage est-il celui que cette base connaît ? `poser` : y dépose le témoin s'il ne l'a jamais été. La mémoire (essais) ne
    /// survit pas au processus : rien à y comparer.
    async fn journal_controler_stockage(
        &self,
        c: &mut PgConnection,
        lignee: Uuid,
        poser: bool,
    ) -> Result<(), EntDbError> {
        if self.objects().is_memory() {
            return Ok(());
        }
        let r = sqlx::query(
            "SELECT temoin_le IS NOT NULL AS pose,
                    (SELECT COALESCE(max(numero), 0) FROM cons_journal_effacement WHERE nature <> 'annule') AS dernier
               FROM cons_rejeu_etat WHERE portee = $1",
        )
        .bind(TOUTE_LA_BASE)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        let dernier: i64 = r.try_get("dernier").map_err(db)?;
        if dernier > 0 && !self.objet_existe(&cle(lignee, dernier)).await? {
            return Err(JOURNAL_INTROUVABLE);
        }
        if r.try_get("pose").map_err(db)? {
            return match self.objet_existe(&cle_temoin(lignee)).await? {
                true => Ok(()),
                false => Err(JOURNAL_INTROUVABLE),
            };
        }
        if poser {
            self.journal_poser_temoin(c, lignee).await?;
        }
        Ok(())
    }

    async fn journal_poser_temoin(
        &self,
        c: &mut PgConnection,
        lignee: Uuid,
    ) -> Result<(), EntDbError> {
        // Toujours le même contenu : le reposer est sans effet.
        self.objet_put(&cle_temoin(lignee), b"{}").await?;
        sqlx::query(
            "UPDATE cons_rejeu_etat SET temoin_le = COALESCE(temoin_le, now()) WHERE portee = $1",
        )
        .bind(TOUTE_LA_BASE)
        .execute(c)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Événements du journal après `dernier`, dans l'ordre. Sans confirmation : [`NatureEffacement::Annule`].
    async fn journal_suite(
        &self,
        lignee: Uuid,
        dernier: i64,
    ) -> Result<Vec<EvenementManquant>, EntDbError> {
        let mut v = Vec::new();
        for numero in dernier + 1.. {
            let octets = match self.objet_get(&cle(lignee, numero)).await {
                Ok(o) => o,
                Err(EntDbError::Object(ObjectStoreError::NotFound(_))) => break,
                Err(e) => return Err(e),
            };
            let e: Contenu = serde_json::from_slice(&octets).map_err(|_| JOURNAL_ILLISIBLE)?;
            let valide = self.objet_existe(&cle_confirmation(lignee, numero)).await?;
            v.push(EvenementManquant {
                numero,
                nature: if valide {
                    e.nature
                } else {
                    NatureEffacement::Annule
                },
                id: e.id,
            });
        }
        Ok(v)
    }

    /// Prend acte des événements jamais validés, si rien d'autre ne manque : leurs numéros sont pris. Faux si un rejeu est dû.
    async fn journal_solder(
        &self,
        c: &mut PgConnection,
        suite: &[EvenementManquant],
    ) -> Result<bool, EntDbError> {
        if suite.iter().any(|e| e.nature != NatureEffacement::Annule) {
            return Ok(false);
        }
        for e in suite {
            tracing::warn!(numero = e.numero, objet = %e.id, "effacement noté au journal mais jamais validé : rien n'a été effacé");
            noter_applique(&mut *c, e.numero, e.nature, e.id).await?;
        }
        Ok(true)
    }

    /// Écrit un effacement au journal, à appeler **juste avant** de valider la transaction `c` qui efface, puis
    /// [`PgEnt::journal_confirmer`] juste après.
    pub(crate) async fn journaliser_effacement(
        &self,
        c: &mut PgConnection,
        nature: NatureEffacement,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        const EN_RETARD: EntDbError = EntDbError::ConflitDossier(
            "des effacements restent à rejouer (ent-api rejouer-suppressions) : rien n'est effacé",
        );
        let (lignee, dernier) = self.journal_verrouiller(c).await?;
        self.journal_controler_stockage(c, lignee, true).await?;
        let suite = self.journal_suite(lignee, dernier).await?;
        if !self.journal_solder(c, &suite).await? {
            return Err(EN_RETARD);
        }
        let numero = suite.last().map_or(dernier, |e| e.numero) + 1;
        let contenu = serde_json::to_vec(&Contenu {
            nature,
            id,
            le: Utc::now(),
        })
        .map_err(|_| JOURNAL_ILLISIBLE)?;
        match self.objet_put(&cle(lignee, numero), &contenu).await {
            Ok(_) => noter_applique(c, numero, nature, id).await,
            Err(EntDbError::Object(ObjectStoreError::Immutable)) => Err(EN_RETARD),
            Err(e) => Err(e),
        }
    }

    /// Écrit au journal que les effacements validés l'ont été. Une panne n'annule rien : la vérification suivante recommence.
    pub(crate) async fn journal_confirmer(&self) {
        let fait = async {
            let mut c = self.pool().acquire().await.map_err(db)?;
            self.journal_confirmer_conn(&mut c).await
        };
        if let Err(e) = fait.await {
            tracing::error!(erreur = %e, "effacement validé, confirmation non écrite au journal : reprise à la prochaine vérification");
        }
    }

    async fn journal_confirmer_conn(&self, c: &mut PgConnection) -> Result<(), EntDbError> {
        let lignes: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT r.lignee, j.numero FROM cons_journal_effacement j JOIN cons_rejeu_etat r ON r.portee = $1
              WHERE j.confirme_le IS NULL AND j.nature <> 'annule' ORDER BY j.numero",
        )
        .bind(TOUTE_LA_BASE)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for (lignee, numero) in lignes {
            self.objet_put(&cle_confirmation(lignee, numero), b"{}")
                .await?;
            sqlx::query("UPDATE cons_journal_effacement SET confirme_le = now() WHERE numero = $1")
                .bind(numero)
                .execute(&mut *c)
                .await
                .map_err(db)?;
        }
        Ok(())
    }

    /// Événements du journal que cette base ne connaît pas, dans l'ordre, jamais validés compris. N'écrit rien.
    pub(crate) async fn journal_manquants(&self) -> Result<Vec<EvenementManquant>, EntDbError> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        let (lignee, dernier) = self.journal_verrouiller(&mut tx).await?;
        self.journal_controler_stockage(&mut tx, lignee, false)
            .await?;
        self.journal_suite(lignee, dernier).await
    }

    /// Le stockage a été perdu : réécrit le journal d'après ce que la base a appliqué.
    pub async fn journal_reconstruire(&self) -> Result<usize, EntDbError> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        let (lignee, _) = self.journal_verrouiller(&mut tx).await?;
        let lignes: Vec<(i64, String, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT numero, nature, objet_id, fait_le FROM cons_journal_effacement ORDER BY numero",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (numero, nature, id, le) in lignes {
            let nature = match nature.as_str() {
                "compte" => NatureEffacement::Compte,
                "etablissement" => NatureEffacement::Etablissement,
                _ => NatureEffacement::Annule,
            };
            let cle = cle(lignee, numero);
            if !self.objet_existe(&cle).await? {
                let contenu = serde_json::to_vec(&Contenu { nature, id, le })
                    .map_err(|_| JOURNAL_ILLISIBLE)?;
                self.objet_put(&cle, &contenu).await?;
                n += 1;
            }
            if nature != NatureEffacement::Annule {
                self.objet_put(&cle_confirmation(lignee, numero), b"{}")
                    .await?;
            }
        }
        // En dernier : interrompu avant, le stockage reste reconnu comme incomplet.
        self.journal_poser_temoin(&mut tx, lignee).await?;
        tx.commit().await.map_err(db)?;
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
        let mut tx = self.pool().begin().await.map_err(db)?;
        let (lignee, dernier) = self.journal_verrouiller(&mut tx).await?;
        self.journal_controler_stockage(&mut tx, lignee, true)
            .await?;
        self.journal_confirmer_conn(&mut tx).await?;
        let suite = self.journal_suite(lignee, dernier).await?;
        let a_jour = self.journal_solder(&mut tx, &suite).await?;
        tx.commit().await.map_err(db)?;
        if !a_jour {
            self.rejeu_marquer(TOUTE_LA_BASE, true).await?;
        }
        Ok(())
    }

    /// Toute la base et chaque établissement. Rend vrai si un rejeu est attendu quelque part.
    pub async fn rejeu_verifier_partout(&self) -> Result<bool, EntDbError> {
        self.rejeu_verifier_chacun(false).await
    }

    /// Avant de servir la première requête. Le journal ne se lit pas : ce qui a été vérifié il y a moins de deux heures ouvre quand
    /// même (une panne passagère ne ferme pas les écoles), le reste, qui peut sortir d'une sauvegarde, attend une vérification
    /// réussie. Un stockage qui n'est pas le bon ferme toujours.
    pub async fn rejeu_verifier_au_demarrage(&self) -> Result<bool, EntDbError> {
        self.rejeu_verifier_chacun(true).await
    }

    async fn rejeu_verifier_chacun(&self, demarrage: bool) -> Result<bool, EntDbError> {
        let base = self.rejeu_verifier_base().await;
        let mut echec = self
            .rejeu_noter_verification(TOUTE_LA_BASE, base, demarrage)
            .await
            .err();
        for (etab, _) in self.conservation_etablissements().await? {
            let registre = self.rejeu_verifier_registre(etab).await;
            if let Err(e) = self
                .rejeu_noter_verification(etab, registre, demarrage)
                .await
            {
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

    async fn rejeu_noter_verification(
        &self,
        portee: Uuid,
        resultat: Result<(), EntDbError>,
        demarrage: bool,
    ) -> Result<(), EntDbError> {
        let Err(e) = resultat else {
            sqlx::query(
                "INSERT INTO cons_rejeu_etat (portee, verifie_le, lignee)
                 VALUES ($1, now(), CASE WHEN $1 = $2 THEN gen_random_uuid() END)
                 ON CONFLICT (portee) DO UPDATE SET verifie_le = now()",
            )
            .bind(portee)
            .bind(TOUTE_LA_BASE)
            .execute(self.pool())
            .await
            .map_err(db)?;
            a_verifier().remove(&portee);
            return Ok(());
        };
        if demarrage {
            let introuvable = e.to_string() == JOURNAL_INTROUVABLE.to_string();
            let recent = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM cons_rejeu_etat WHERE portee = $1 AND verifie_le > now() - interval '2 hours')",
            )
            .bind(portee)
            .fetch_one(self.pool())
            .await
            .unwrap_or(false);
            if introuvable || !recent {
                a_verifier().insert(portee);
            }
        }
        Err(e)
    }

    /// Ce processus a démarré sans pouvoir comparer cet établissement, ou toute la base, au journal : fermé en attendant.
    pub(crate) fn rejeu_non_verifie(&self, etab: Uuid) -> bool {
        let s = a_verifier();
        s.contains(&etab) || s.contains(&TOUTE_LA_BASE)
    }
}
