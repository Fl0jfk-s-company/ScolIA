//! **Suppression réelle d'un établissement** en fin de contrat (RGP-291, RGP-292) : l'implémentation du port
//! [`SuppresseurEtablissement`]. Aucune route web : seul l'outil d'exploitation l'appelle, avec une connexion
//! d'**administration**, car les gardes « ajout seul » sont suspendues pour cette seule transaction ([`crate::gardes_base`]).
//!
//! * Tout se fait dans **une** transaction : si une table résiste, rien n'est supprimé.
//! * Chaque requête filtre `etablissement_id` ; les autres établissements ne perdent aucune ligne et continuent
//!   de travailler pendant la suppression, sauf si l'exploitant a accepté de bloquer les écritures.
//! * Les tables viennent du registre (`registre_donnees::REGISTRE`). La preuve reste (`cons_fin_contrat` et ses
//!   approbations), comme les comptes `ent_user` (ils peuvent servir ailleurs), leurs passkeys, les tables de la
//!   plateforme (contrat, factures d'abonnement) et la ligne `ent_etablissement`, désactivée.
//! * Stockage : il n'y a pas de liste par préfixe. Les clés sont relevées dans les lignes avant leur suppression,
//!   puis les objets `{établissement}/…` sont effacés **après** la validation.

use crate::conservation_fin::{PortFuture, SuppresseurEtablissement};
use crate::gardes_base::{ident, motif, retablir, sql, suspendre};
use crate::journal_effacements::{noter_applique, NatureEffacement};
use crate::registre_donnees::{Portee, REGISTRE};
use crate::service::PgEnt;
use serde::Serialize;
use sqlx::PgConnection;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use uuid::Uuid;

/// Preuve de la fin de contrat : jamais supprimée.
pub const TABLES_PREUVE: [&str; 2] = ["cons_fin_contrat", "cons_fin_contrat_approbation"];

/// Tables de compte dont les lignes d'un établissement sont des états de connexion : supprimées avec lui.
const TABLES_EPHEMERES: [&str; 6] = [
    "ent_session",
    "ent_passkey_challenge",
    "ent_oidc_state",
    "ent_acces_secours",
    "ent_email_change",
    "ent_recuperation_passkey",
];

#[derive(Clone, Debug, Default, Serialize)]
pub struct BilanSuppression {
    /// Lignes de l'établissement par table, relevées avant la suppression.
    pub lignes: BTreeMap<String, i64>,
    pub objets_supprimes: usize,
    pub objets_en_echec: usize,
}

pub struct SuppresseurEnt<'a> {
    ent: &'a PgEnt,
    verrou_permis: bool,
    bilan: Mutex<BilanSuppression>,
    erreur: Mutex<Option<String>>,
}

/// Tables dont les lignes d'un établissement partent avec lui.
fn tables_visees() -> BTreeSet<&'static str> {
    REGISTRE
        .iter()
        .filter(|c| c.portee == Portee::Etablissement && c.colonne_etablissement)
        .map(|c| c.nom)
        .filter(|n| !TABLES_PREUVE.contains(n))
        .chain(TABLES_EPHEMERES)
        .collect()
}

async fn contexte(c: &mut PgConnection, etab: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "SELECT set_config('app.etablissement_id', $1, true), set_config('app.rls_strict', 'on', true),
                set_config('statement_timeout', '0', true), set_config('lock_timeout', '60s', true)",
    )
    .bind(etab.to_string())
    .execute(c)
    .await?;
    Ok(())
}

async fn compter(c: &mut PgConnection, etab: Uuid) -> Result<BTreeMap<String, i64>, String> {
    let mut v = BTreeMap::new();
    for t in tables_visees() {
        let n: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {} WHERE etablissement_id = $1",
            ident(t)
        ))
        .bind(etab)
        .fetch_one(&mut *c)
        .await
        .map_err(|e| motif(t, &e))?;
        if n > 0 {
            v.insert(t.to_string(), n);
        }
    }
    Ok(v)
}

/// Clés d'objets portées par les lignes à supprimer (seules celles du préfixe de l'établissement).
async fn cles_objets(
    c: &mut PgConnection,
    etab: Uuid,
    tables: &BTreeMap<String, i64>,
) -> Result<BTreeSet<String>, String> {
    let colonnes: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns
          WHERE table_schema = 'public' AND data_type = 'text'
            AND (column_name LIKE '%cle_objet%' OR column_name IN ('storage_key', 'object_key'))",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(|e| motif("information_schema", &e))?;
    let prefixe = format!("{etab}/");
    let mut cles = BTreeSet::new();
    for (table, colonne) in colonnes {
        if !tables.contains_key(&table) {
            continue;
        }
        let v: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT {col} FROM {t} WHERE etablissement_id = $1 AND {col} IS NOT NULL",
            col = ident(&colonne),
            t = ident(&table)
        ))
        .bind(etab)
        .fetch_all(&mut *c)
        .await
        .map_err(|e| motif(&table, &e))?;
        cles.extend(
            v.into_iter()
                .filter(|k| k.starts_with(&prefixe) && !k.contains("..")),
        );
    }
    Ok(cles)
}

/// Les clés étrangères sont suspendues pendant la suppression : les lignes **d'ailleurs** qui désignent une ligne supprimée se
/// traitent donc avant, gardes actives, comme la base l'aurait fait (cascade, mise à vide), et tout autre renvoi interdit la
/// suppression. Les lignes de l'établissement partent toutes ensemble : leurs renvois entre elles ne comptent pas.
async fn traiter_renvois(
    c: &mut PgConnection,
    etab: Uuid,
    tables: &BTreeMap<String, i64>,
) -> Result<(), String> {
    let noms: Vec<String> = tables.keys().cloned().collect();
    // Une ligne par clé étrangère : fille, mère, colonnes des deux côtés, règle, fille avec colonne d'établissement, clé qui la contient.
    let cles: Vec<(String, String, Vec<String>, Vec<String>, String, bool, bool)> = sqlx::query_as(
        "SELECT f.relname::text, p.relname::text,
                ARRAY(SELECT a.attname::text FROM unnest(k.conkey) WITH ORDINALITY x (n, i)
                        JOIN pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = x.n ORDER BY x.i),
                ARRAY(SELECT a.attname::text FROM unnest(k.confkey) WITH ORDINALITY x (n, i)
                        JOIN pg_attribute a ON a.attrelid = k.confrelid AND a.attnum = x.n ORDER BY x.i),
                k.confdeltype::text,
                EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = f.oid AND a.attname = 'etablissement_id' AND NOT a.attisdropped),
                EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = f.oid AND a.attname = 'etablissement_id' AND a.attnum = ANY (k.conkey))
           FROM pg_constraint k
           JOIN pg_class f ON f.oid = k.conrelid
           JOIN pg_class p ON p.oid = k.confrelid
           JOIN pg_namespace n ON n.oid = f.relnamespace
          WHERE k.contype = 'f' AND n.nspname = 'public' AND p.relname::text = ANY ($1) AND k.conparentid = 0
          ORDER BY 1, 2, k.conname",
    )
    .bind(&noms)
    .fetch_all(&mut *c)
    .await
    .map_err(|e| motif("pg_constraint", &e))?;
    // Les lignes des autres établissements doivent se voir ici ; le contexte de l'établissement revient ensuite.
    sql(
        &mut *c,
        "SELECT set_config('app.etablissement_id', '', true), set_config('app.rls_strict', 'off', true)",
    )
    .await?;
    let visees = tables_visees();
    for (fille, mere, col_f, col_m, regle, avec_etab, cle_avec_etab) in &cles {
        let videe = visees.contains(fille.as_str());
        if videe && *cle_avec_etab {
            continue;
        }
        let jointure: String = col_f
            .iter()
            .zip(col_m)
            .map(|(f, m)| format!("f.{} = p.{}", ident(f), ident(m)))
            .collect::<Vec<_>>()
            .join(" AND ");
        let ailleurs = if videe && *avec_etab {
            " AND f.etablissement_id IS DISTINCT FROM $1"
        } else {
            ""
        };
        let (f, p) = (ident(fille), ident(mere));
        let condition = format!("p.etablissement_id = $1 AND {jointure}{ailleurs}");
        let ordre = match regle.as_str() {
            "c" => format!("DELETE FROM {f} f USING {p} p WHERE {condition}"),
            "n" => format!(
                "UPDATE {f} f SET {} FROM {p} p WHERE {condition}",
                col_f
                    .iter()
                    .filter(|x| *x != "etablissement_id")
                    .map(|x| format!("{} = NULL", ident(x)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            _ => {
                let n: i64 = sqlx::query_scalar(&format!(
                    "SELECT count(*) FROM {f} f JOIN {p} p ON {condition}"
                ))
                .bind(etab)
                .fetch_one(&mut *c)
                .await
                .map_err(|e| motif(fille, &e))?;
                if n > 0 {
                    return Err(format!(
                        "{n} ligne(s) gardée(s) de {fille} désignent {mere}"
                    ));
                }
                continue;
            }
        };
        sqlx::query(&ordre)
            .bind(etab)
            .execute(&mut *c)
            .await
            .map_err(|e| motif(fille, &e))?;
    }
    contexte(&mut *c, etab)
        .await
        .map_err(|e| motif("contexte", &e))
}

/// Cycle de clés étrangères : vide les colonnes facultatives entre les tables restantes. Vrai s'il a avancé.
async fn delier(c: &mut PgConnection, etab: Uuid, restantes: &[String]) -> Result<bool, String> {
    let colonnes: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT f.relname::text, a.attname::text
           FROM pg_constraint k
           JOIN pg_class f ON f.oid = k.conrelid
           JOIN pg_class p ON p.oid = k.confrelid
           JOIN pg_namespace n ON n.oid = f.relnamespace
           JOIN pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = ANY(k.conkey)
          WHERE k.contype = 'f' AND n.nspname = 'public' AND f.relname::text = ANY($1) AND p.relname::text = ANY($1)
            AND NOT a.attnotnull AND a.attname <> 'etablissement_id'",
    )
    .bind(restantes)
    .fetch_all(&mut *c)
    .await
    .map_err(|e| motif("pg_constraint", &e))?;
    let mut avance = false;
    for (table, colonne) in colonnes {
        sql(&mut *c, "SAVEPOINT sup_delier").await?;
        let fait = sqlx::query(&format!(
            "UPDATE {t} SET {col} = NULL WHERE etablissement_id = $1 AND {col} IS NOT NULL",
            t = ident(&table),
            col = ident(&colonne)
        ))
        .bind(etab)
        .execute(&mut *c)
        .await;
        match fait {
            Ok(r) => {
                avance |= r.rows_affected() > 0;
                sql(&mut *c, "RELEASE SAVEPOINT sup_delier").await?;
            }
            Err(_) => sql(&mut *c, "ROLLBACK TO SAVEPOINT sup_delier").await?,
        }
    }
    Ok(avance)
}

/// Vide les tables de l'établissement. Gardes suspendues sans verrou : les clés étrangères le sont aussi, une passe suffit.
async fn vider(
    c: &mut PgConnection,
    etab: Uuid,
    lignes: &BTreeMap<String, i64>,
) -> Result<(), String> {
    // Par passes : une table retenue par une clé étrangère attend que ses filles soient vidées.
    let mut restantes: Vec<String> = lignes.keys().cloned().collect();
    while !restantes.is_empty() {
        let mut encore = Vec::new();
        let mut dernier = String::new();
        let avant = restantes.len();
        for table in restantes {
            sql(&mut *c, "SAVEPOINT sup_table").await?;
            let fait = sqlx::query(&format!(
                "DELETE FROM {} WHERE etablissement_id = $1",
                ident(&table)
            ))
            .bind(etab)
            .execute(&mut *c)
            .await;
            match fait {
                Ok(_) => sql(&mut *c, "RELEASE SAVEPOINT sup_table").await?,
                Err(e) => {
                    sql(&mut *c, "ROLLBACK TO SAVEPOINT sup_table").await?;
                    dernier = motif(&table, &e);
                    encore.push(table);
                }
            }
        }
        if encore.len() == avant && !delier(&mut *c, etab, &encore).await? {
            return Err(format!(
                "{} table(s) impossibles à vider ; dernière : {dernier}",
                encore.len()
            ));
        }
        restantes = encore;
    }
    Ok(())
}

impl<'a> SuppresseurEnt<'a> {
    /// `ent` doit être connecté avec le rôle d'administration.
    pub fn new(ent: &'a PgEnt) -> Self {
        Self {
            ent,
            verrou_permis: false,
            bilan: Mutex::new(BilanSuppression::default()),
            erreur: Mutex::new(None),
        }
    }

    /// Accepte, si le rôle ne peut pas faire autrement, de bloquer les écritures de tous pendant la suppression (maintenance).
    pub fn bloquer_les_ecritures(mut self, permis: bool) -> Self {
        self.verrou_permis = permis;
        self
    }

    pub fn bilan(&self) -> BilanSuppression {
        self.bilan.lock().map(|b| b.clone()).unwrap_or_default()
    }

    /// Pourquoi la dernière suppression a échoué (sans donnée de personne).
    pub fn derniere_erreur(&self) -> Option<String> {
        self.erreur.lock().ok().and_then(|e| e.clone())
    }

    /// Nom affiché de l'établissement (à retaper pour confirmer). `None` : inconnu.
    pub async fn nom_etablissement(&self, etab: Uuid) -> Result<Option<String>, String> {
        sqlx::query_scalar("SELECT nom FROM ent_etablissement WHERE id = $1")
            .bind(etab)
            .fetch_optional(self.ent.pool())
            .await
            .map_err(|e| motif("ent_etablissement", &e))
    }

    /// Essai à blanc : nombre de lignes de l'établissement par table. N'écrit rien.
    pub async fn essai_a_blanc(&self, etab: Uuid) -> Result<BTreeMap<String, i64>, String> {
        let mut tx = self
            .ent
            .pool()
            .begin()
            .await
            .map_err(|e| motif("transaction", &e))?;
        contexte(&mut tx, etab)
            .await
            .map_err(|e| motif("contexte", &e))?;
        let v = compter(&mut tx, etab).await?;
        tx.rollback().await.map_err(|e| motif("transaction", &e))?;
        Ok(v)
    }

    /// `rejeu` : numéro du journal que cette suppression refait après une restauration.
    async fn executer(&self, etab: Uuid, rejeu: Option<i64>) -> Result<BilanSuppression, String> {
        let mut tx = self
            .ent
            .pool()
            .begin()
            .await
            .map_err(|e| motif("transaction", &e))?;
        contexte(&mut tx, etab)
            .await
            .map_err(|e| motif("contexte", &e))?;
        // En cas d'interblocage avec l'activité des autres établissements, c'est à cette suppression de céder (elle recommence).
        // Réglage réservé à certains rôles : sans lui, la reprise suffit.
        sql(&mut tx, "SAVEPOINT sup_delai").await?;
        if sql(&mut tx, "SET LOCAL deadlock_timeout = '100ms'")
            .await
            .is_err()
        {
            sql(&mut tx, "ROLLBACK TO SAVEPOINT sup_delai").await?;
        }
        let lignes = compter(&mut tx, etab).await?;
        let cles = cles_objets(&mut tx, etab, &lignes).await?;
        traiter_renvois(&mut tx, etab, &lignes).await?;
        let noms: Vec<String> = lignes.keys().cloned().collect();
        let gardes = suspendre(&mut tx, &noms, rejeu.is_some() || self.verrou_permis).await?;
        vider(&mut tx, etab, &lignes).await?;
        // Les gardes reviennent avant toute autre écriture.
        retablir(&mut tx, gardes).await?;
        let reste = compter(&mut tx, etab).await?;
        if !reste.is_empty() {
            let noms: Vec<&str> = reste.keys().map(String::as_str).collect();
            return Err(format!("des lignes subsistent : {}", noms.join(", ")));
        }
        sqlx::query("UPDATE ent_etablissement SET actif = false WHERE id = $1")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(|e| motif("ent_etablissement", &e))?;
        // Au journal gardé hors de la base avant de valider : une sauvegarde restaurée ne ramènera pas l'établissement.
        let nature = NatureEffacement::Etablissement;
        match rejeu {
            Some(numero) => noter_applique(&mut tx, numero, nature, etab).await,
            None => self.ent.journaliser_effacement(&mut tx, nature, etab).await,
        }
        .map_err(|e| format!("journal des effacements : {e}"))?;
        tx.commit().await.map_err(|e| motif("validation", &e))?;
        self.ent.journal_confirmer().await;

        // Les lignes ont disparu : un objet qui résiste est compté, jamais une raison d'annuler.
        let mut bilan = BilanSuppression {
            lignes,
            ..BilanSuppression::default()
        };
        for cle in &cles {
            match self.ent.objet_supprimer(cle).await {
                Ok(()) => bilan.objets_supprimes += 1,
                Err(_) => bilan.objets_en_echec += 1,
            }
        }
        Ok(bilan)
    }
}

impl SuppresseurEnt<'_> {
    async fn supprimer_tout(&self, etab: Uuid, rejeu: Option<i64>) -> Result<(), String> {
        // Interblocage ou sérialisation : tout a été annulé, on recommence.
        let mut essai = 1;
        let fait = loop {
            match self.executer(etab, rejeu).await {
                Err(e) if essai < 6 && (e.contains("40P01") || e.contains("40001")) => {
                    tokio::time::sleep(std::time::Duration::from_millis(400 * essai)).await;
                    essai += 1;
                }
                autre => break autre,
            }
        };
        match fait {
            Ok(b) => {
                if let Ok(mut g) = self.bilan.lock() {
                    *g = b;
                }
                Ok(())
            }
            Err(e) => {
                if let Ok(mut g) = self.erreur.lock() {
                    *g = Some(e.clone());
                }
                Err(e)
            }
        }
    }

    /// Après une restauration : refait la suppression `numero` du journal, déjà approuvée et exécutée une première fois, et
    /// remet sa preuve à jour.
    pub(crate) async fn rejouer(&self, numero: i64, etab: Uuid) -> Result<(), String> {
        self.supprimer_tout(etab, Some(numero)).await?;
        let mut tx = self
            .ent
            .pool()
            .begin()
            .await
            .map_err(|e| motif("transaction", &e))?;
        contexte(&mut tx, etab)
            .await
            .map_err(|e| motif("contexte", &e))?;
        // La fin de contrat restaurée peut être à une étape antérieure : sa garde refuserait de la dire supprimée.
        let gardes = suspendre(&mut tx, &["cons_fin_contrat".to_string()], true).await?;
        sqlx::query(
            "UPDATE cons_fin_contrat SET etat = 'supprimee', supprimee_le = now()
              WHERE etablissement_id = $1 AND etat NOT IN ('supprimee', 'annulee')",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(|e| motif("cons_fin_contrat", &e))?;
        retablir(&mut tx, gardes).await?;
        tx.commit().await.map_err(|e| motif("validation", &e))
    }
}

impl SuppresseurEtablissement for SuppresseurEnt<'_> {
    fn supprimer(&self, etab: Uuid) -> PortFuture<'_> {
        Box::pin(self.supprimer_tout(etab, None))
    }
}
