//! **Après une restauration** (socle 27, L26 ; R-RG22, RGP-283) : une sauvegarde ancienne ramène des données déjà supprimées.
//!
//! Ce qui a été supprimé (des identifiants, jamais un nom) est aussi gardé **hors de la base**, dans le stockage d'objets :
//! * une copie numérotée du registre de chaque établissement après chaque suppression (ce fichier) ;
//! * un journal des comptes anonymisés et des établissements supprimés (`journal_effacements`).
//!
//! La base sait ce qu'elle a appliqué. Restaurée, il lui manque des suppressions : l'ENT le voit et reste fermé, porte « Données
//! réelles » comprise, jusqu'à ce que l'outil `ent-api rejouer-suppressions` les ait refaites.

use crate::conservation_effacement::ExecuteurEffacement;
use crate::conservation_effacement_ent::ExecuteurEffacementEnt;
use crate::conservation_socles::ExecuteurSocles;
use crate::conservation_suppression_ent::SuppresseurEnt;
use crate::journal_effacements::{
    noter_applique, NatureEffacement, JOURNAL_INTROUVABLE, TOUTE_LA_BASE,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_object::ObjectStore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Un objet du stockage ne se réécrit pas : chaque copie a son numéro, la dernière fait foi.
fn cle(etab: Uuid, numero: i64) -> String {
    ObjectStore::key_for(
        etab,
        "conservation_registre",
        Uuid::from_u128(numero.max(0) as u128),
        "json",
    )
}

/// Contenu du fichier : lignes brutes des lots exécutés et effacements exécutés.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Registre {
    lots: Value,
    objets: Value,
    effacements: Vec<Effacement>,
    /// Destructions du suivi social (SOC-243) : sans contenu ni compte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    suivi: Vec<Value>,
}

impl Registre {
    fn est_vide(&self) -> bool {
        self.effacements.is_empty() && liste(&self.objets).is_empty() && self.suivi.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Effacement {
    id: Uuid,
    categorie: String,
    objet_type: String,
    objet_id: Uuid,
    execute_le: DateTime<Utc>,
}

/// Ce qui serait, ou a été, refait pour un établissement.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BilanRejeu {
    pub lots: usize,
    pub dossiers: usize,
    pub effacements: usize,
}

/// Rejeu de toute une base restaurée.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BilanRejeuBase {
    pub comptes: usize,
    pub etablissements: usize,
    /// Par établissement : nom, identifiant, suppressions refaites.
    pub registres: Vec<(String, Uuid, BilanRejeu)>,
}

fn liste(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn id_de(v: &Value, champ: &str) -> Option<Uuid> {
    v[champ].as_str().and_then(|t| Uuid::parse_str(t).ok())
}

const REGISTRE_ILLISIBLE: EntDbError =
    EntDbError::ConflitDossier("registre des suppressions illisible");

/// Vide, dans des lignes à remettre, les renvois facultatifs vers un compte que cette base ne connaît pas.
async fn sans_comptes_absents(
    c: &mut sqlx::PgConnection,
    mut lignes: Vec<Value>,
) -> Result<Vec<Value>, EntDbError> {
    let champs = |l: &Value| -> Vec<(String, Uuid)> {
        l.as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.ends_with("_compte_id"))
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.parse().ok()?)))
            .collect()
    };
    let cites: Vec<Uuid> = lignes.iter().flat_map(champs).map(|(_, id)| id).collect();
    let connus: std::collections::HashSet<Uuid> =
        sqlx::query_scalar("SELECT id FROM ent_user WHERE id = ANY($1)")
            .bind(&cites)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?
            .into_iter()
            .collect();
    for l in &mut lignes {
        for (k, id) in champs(l) {
            if !connus.contains(&id) {
                l[k.as_str()] = Value::Null;
            }
        }
    }
    Ok(lignes)
}

impl PgEnt {
    /// Dernière copie du registre et son numéro (0 : aucune), cherchée à partir de celle que la base connaît. Une panne du
    /// stockage est une erreur, jamais une absence ; une copie connue qui a disparu aussi.
    async fn conservation_derniere_copie(
        &self,
        etab: Uuid,
    ) -> Result<(i64, i64, Registre), EntDbError> {
        let connue: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT copie FROM cons_rejeu_etat WHERE portee = $1), 0)",
        )
        .bind(etab)
        .fetch_one(self.pool())
        .await
        .map_err(db)?;
        let (mut n, mut derniere) = (connue.max(1) - 1, None);
        loop {
            match self.objet_get(&cle(etab, n + 1)).await {
                Ok(o) => (n, derniere) = (n + 1, Some(o)),
                Err(EntDbError::Object(ent_object::ObjectStoreError::NotFound(_))) => break,
                Err(e) => return Err(e),
            }
        }
        if n < connue {
            return Err(JOURNAL_INTROUVABLE);
        }
        let r = match derniere {
            Some(o) => serde_json::from_slice(&o).map_err(|_| REGISTRE_ILLISIBLE)?,
            None => Registre::default(),
        };
        Ok((connue, n, r))
    }

    async fn conservation_noter_copie(&self, etab: Uuid, n: i64) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO cons_rejeu_etat (portee, copie) VALUES ($1, $2)
             ON CONFLICT (portee) DO UPDATE SET copie = $2, maj_le = now()",
        )
        .bind(etab)
        .bind(n)
        .execute(self.pool())
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Ce que le registre contient et que cette base n'a pas appliqué.
    async fn conservation_manquants(
        &self,
        etab: Uuid,
        r: &Registre,
    ) -> Result<Registre, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let objets: HashSet<Uuid> = sqlx::query_scalar(
            "SELECT id FROM cons_lot_objet WHERE etablissement_id = $1 AND resultat IN ('detruit', 'anonymise', 'verse')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let effaces: HashSet<Uuid> = sqlx::query_scalar(
            "SELECT id FROM cons_effacement WHERE etablissement_id = $1 AND etat = 'execute'
             UNION SELECT effacement_id FROM cons_effacement_rejoue WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let suivi: HashSet<Uuid> =
            sqlx::query_scalar("SELECT id FROM ent_sui_destruction WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
        tx.commit().await?;
        let objets: Vec<Value> = liste(&r.objets)
            .into_iter()
            .filter(|o| id_de(o, "id").is_none_or(|i| !objets.contains(&i)))
            .collect();
        let lots = liste(&r.lots)
            .into_iter()
            .filter(|l| objets.iter().any(|o| o["lot_id"] == l["id"]))
            .collect();
        Ok(Registre {
            lots: Value::Array(lots),
            objets: Value::Array(objets),
            effacements: r
                .effacements
                .iter()
                .filter(|e| !effaces.contains(&e.id))
                .cloned()
                .collect(),
            suivi: r
                .suivi
                .iter()
                .filter(|d| id_de(d, "id").is_none_or(|i| !suivi.contains(&i)))
                .cloned()
                .collect(),
        })
    }

    /// L'établissement est-il supprimé ? Son registre a disparu avec lui, il n'y a plus rien à comparer.
    async fn conservation_etab_supprime(&self, etab: Uuid) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cons_journal_effacement WHERE nature = 'etablissement' AND objet_id = $1)",
        )
        .bind(etab)
        .fetch_one(self.pool())
        .await
        .map_err(db)
    }

    /// Compare la base au registre de l'établissement et ferme l'ENT s'il lui manque des suppressions.
    pub(crate) async fn rejeu_verifier_registre(&self, etab: Uuid) -> Result<(), EntDbError> {
        if self.conservation_etab_supprime(etab).await? {
            return Ok(());
        }
        let (connue, n, r) = self.conservation_derniere_copie(etab).await?;
        if n == connue {
            return Ok(());
        }
        if self.conservation_manquants(etab, &r).await?.est_vide() {
            return self.conservation_noter_copie(etab, n).await;
        }
        self.rejeu_marquer(etab, true).await
    }

    /// Écrit une nouvelle copie du registre dans le stockage. À appeler après toute suppression. Rien ne sort jamais du registre :
    /// un effacement refait après une restauration y reste, même si la demande qui le portait a disparu.
    pub async fn conservation_copier_registre(&self, etab: Uuid) -> Result<(), EntDbError> {
        if self.conservation_etab_supprime(etab).await? {
            return Ok(());
        }
        let (_, n, derniere) = self.conservation_derniere_copie(etab).await?;
        if !self
            .conservation_manquants(etab, &derniere)
            .await?
            .est_vide()
        {
            self.rejeu_marquer(etab, true).await?;
            return Err(EntDbError::ConflitDossier(
                "des suppressions restent à rejouer (ent-api rejouer-suppressions)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Ni texte libre, ni compte, ni pièce : la base restaurée peut ne pas les connaître, et le registre ne porte aucun nom.
        let lots: Value = sqlx::query_scalar(
            "SELECT COALESCE(jsonb_agg(to_jsonb(l) - ARRAY['propose_par_compte_id', 'annule_par_compte_id',
                                                           'certificat_document_id', 'bordereau_document_id',
                                                           'critere_tri', 'annule_motif'] ORDER BY l.id), '[]'::jsonb)
               FROM cons_lot l WHERE l.etablissement_id = $1 AND l.etat IN ('en_execution', 'execute')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let objets: Value = sqlx::query_scalar(
            "SELECT COALESCE(jsonb_agg(to_jsonb(o) - ARRAY['retire_par_compte_id', 'retire_motif'] ORDER BY o.id), '[]'::jsonb)
               FROM cons_lot_objet o JOIN cons_lot l ON l.etablissement_id = $1 AND l.id = o.lot_id
              WHERE o.etablissement_id = $1 AND l.etat IN ('en_execution', 'execute')
                AND o.resultat IN ('detruit', 'anonymise', 'verse')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut effacements: Vec<Effacement> = sqlx::query_as::<_, (Uuid, String, String, Uuid, DateTime<Utc>)>(
            "SELECT id, categorie_code, objet_type, objet_id, execute_le FROM cons_effacement
              WHERE etablissement_id = $1 AND etat = 'execute' AND execute_le IS NOT NULL ORDER BY execute_le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(id, categorie, objet_type, objet_id, execute_le)| Effacement { id, categorie, objet_type, objet_id, execute_le })
        .collect();
        let mut suivi: Vec<Value> = sqlx::query_scalar(
            "SELECT to_jsonb(d) - 'par_user_id' FROM ent_sui_destruction d
              WHERE d.etablissement_id = $1 ORDER BY d.le, d.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        for d in &derniere.suivi {
            if !suivi.iter().any(|x| x["id"] == d["id"]) {
                suivi.push(d.clone());
            }
        }
        for e in &derniere.effacements {
            if !effacements.iter().any(|x| x.id == e.id) {
                effacements.push(e.clone());
            }
        }
        let nouveau = Registre {
            lots,
            objets,
            effacements,
            suivi,
        };
        let json = serde_json::to_vec(&nouveau).map_err(|_| REGISTRE_ILLISIBLE)?;
        if serde_json::to_vec(&derniere).map_err(|_| REGISTRE_ILLISIBLE)? == json
            || (n == 0 && nouveau.est_vide())
        {
            return self.conservation_noter_copie(etab, n).await;
        }
        self.objet_put(&cle(etab, n + 1), &json).await?;
        self.conservation_noter_copie(etab, n + 1).await
    }

    /// Copie le registre si une suppression a eu lieu depuis la dernière copie (filet de la tâche de fond). L'heure de marge couvre
    /// une suppression commencée avant la copie et validée après.
    pub(crate) async fn conservation_copier_registre_si_change(
        &self,
        etab: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let change: bool = sqlx::query_scalar(
            "WITH d AS (SELECT COALESCE(max(maj_le) - interval '1 hour', '-infinity'::timestamptz) AS le
                          FROM cons_rejeu_etat WHERE portee = $1 AND copie > 0)
             SELECT EXISTS (SELECT 1 FROM cons_lot_objet, d WHERE etablissement_id = $1 AND traite_le > d.le)
                 OR EXISTS (SELECT 1 FROM cons_effacement, d WHERE etablissement_id = $1 AND execute_le > d.le)
                 OR EXISTS (SELECT 1 FROM ent_sui_destruction, d WHERE etablissement_id = $1 AND ent_sui_destruction.le > d.le)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        if change {
            self.conservation_copier_registre(etab).await?;
        }
        Ok(())
    }

    /// Refait, dans une base restaurée, les suppressions du registre qu'elle n'a pas appliquées. `executer = false` : compte
    /// seulement. Exige une connexion d'administration (elle remet des lignes que les gardes de la base protègent). Un échec est
    /// renvoyé et l'ENT reste fermé ; relancer reprend où le rejeu s'est arrêté.
    pub async fn conservation_rejouer_registre(
        &self,
        etab: Uuid,
        executer: bool,
    ) -> Result<BilanRejeu, EntDbError> {
        let (_, n, registre) = self.conservation_derniere_copie(etab).await?;
        let r = self.conservation_manquants(etab, &registre).await?;
        let (lots, objets, effacements) = (liste(&r.lots), liste(&r.objets), r.effacements);
        let suivi = r.suivi;
        let bilan = BilanRejeu {
            lots: lots.len(),
            dossiers: objets.len(),
            effacements: effacements.len() + suivi.len(),
        };
        if !executer {
            return Ok(bilan);
        }
        // Fermé pendant le rejeu, même si personne ne l'avait encore constaté.
        self.rejeu_marquer(etab, true).await?;
        let premier: Option<DateTime<Utc>> = objets
            .iter()
            .filter_map(|o| o["traite_le"].as_str())
            .filter_map(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&Utc))
            .min();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Les effacements accordés se refont ici : la demande qui les portait peut manquer à la base restaurée.
        // Avant de suspendre les gardes : ils passent par les mêmes contrôles et cascades que la première fois.
        for e in &effacements {
            sqlx::query(
                "INSERT INTO cons_effacement_rejoue (etablissement_id, effacement_id, objet_type, objet_id)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(etab)
            .bind(e.id)
            .bind(&e.objet_type)
            .bind(e.objet_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // Les gardes des photos et des coordonnées n'admettent la suppression que pour la ligne désignée.
            sqlx::query("SELECT set_config('ent.effacement_rgpd', $1, true)")
                .bind(e.id.to_string())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            ExecuteurEffacementEnt
                .effacer(&mut tx, etab, &e.categorie, &e.objet_type, e.objet_id)
                .await
                .map_err(|_| {
                    EntDbError::ConflitDossier(
                        "le rejeu d'un effacement a échoué : ne pas rouvrir la base",
                    )
                })?;
        }
        // Gardes suspendues pour cette seule transaction : le lot restauré peut être dans un état antérieur. L'ENT est fermé : bloquer
        // les écritures, si le rôle ne peut pas faire autrement, ne gêne personne.
        let tables = ["cons_lot".to_string(), "cons_lot_objet".to_string()];
        let gardes = crate::gardes_base::suspendre(&mut tx, &tables, true)
            .await
            .map_err(|e| {
                tracing::error!(erreur = %e, "gardes non suspendues");
                EntDbError::ConflitDossier(
                    "connexion d'administration exigée (ENT_ADMIN_DATABASE_URL)",
                )
            })?;
        // Un compte créé après la sauvegarde n'existe plus dans cette base : le lot revient sans lui.
        let lots = sans_comptes_absents(&mut tx, lots).await?;
        let objets = sans_comptes_absents(&mut tx, objets).await?;
        let colonnes: Vec<String> = sqlx::query_scalar(
            "SELECT quote_ident(attname) FROM pg_attribute
              WHERE attrelid = 'public.cons_lot'::regclass AND attnum > 0 AND NOT attisdropped AND attname <> 'id' ORDER BY attnum",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Remplacé sur place : ses validations, son journal et son versement le désignent.
        let maj = colonnes
            .iter()
            .map(|c| format!("{c} = EXCLUDED.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        sqlx::query(&format!(
            "INSERT INTO cons_lot SELECT * FROM jsonb_populate_recordset(NULL::cons_lot, $1) WHERE etablissement_id = $2
             ON CONFLICT (id) DO UPDATE SET {maj} WHERE cons_lot.etablissement_id = $2"
        ))
        .bind(Value::Array(lots))
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM cons_lot_objet o USING jsonb_populate_recordset(NULL::cons_lot_objet, $1) n
              WHERE o.etablissement_id = $2 AND n.etablissement_id = $2 AND (o.id = n.id
                    OR (o.lot_id = n.lot_id AND o.objet_type = n.objet_type AND o.objet_id = n.objet_id))",
        )
        .bind(Value::Array(objets.clone()))
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO cons_lot_objet SELECT * FROM jsonb_populate_recordset(NULL::cons_lot_objet, $1) WHERE etablissement_id = $2")
            .bind(Value::Array(objets))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        crate::gardes_base::retablir(&mut tx, gardes)
            .await
            .map_err(|e| {
                tracing::error!(erreur = %e, "gardes non rétablies : tout est annulé");
                EntDbError::ConflitDossier("les gardes de la base n'ont pas pu être rétablies")
            })?;
        // Le journal des destructions du suivi revient avec ; l'auteur n'est pas gardé hors de la base.
        sqlx::query(
            "INSERT INTO ent_sui_destruction (id, etablissement_id, categorie, objet_id, avant, echeance, par_user_id, le)
             SELECT id, $2, categorie, objet_id, avant, echeance, '00000000-0000-0000-0000-000000000000'::uuid, le
               FROM jsonb_populate_recordset(NULL::ent_sui_destruction, $1) ON CONFLICT (id) DO NOTHING",
        )
        .bind(Value::Array(suivi))
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Les lots sont remis avant d'être refaits : si la suite échoue, la reprise repart de cet instant.
        let depuis: Option<DateTime<Utc>> = sqlx::query_scalar(
            "UPDATE cons_rejeu_etat SET rejeu_depuis = LEAST(rejeu_depuis, $2) WHERE portee = $1 RETURNING rejeu_depuis",
        )
        .bind(etab)
        .bind(premier.map(|t| t - chrono::Duration::milliseconds(1)))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        if let Some(depuis) = depuis {
            self.conservation_rejouer_lots(
                etab,
                depuis,
                &ExecuteurSocles::rejeu(self.pool().clone()),
            )
            .await?;
        }
        self.conservation_rejouer(etab).await?;
        self.conservation_retirer_fichiers(etab).await?;
        self.conservation_noter_copie(etab, n).await?;
        self.rejeu_marquer(etab, false).await?;
        Ok(bilan)
    }

    /// Refait tout ce qui manque à une base restaurée : établissements supprimés, comptes anonymisés, puis le registre de chaque
    /// établissement. L'ENT ne rouvre qu'à la fin, si tout a réussi. `executer = false` : compte seulement.
    pub async fn rejouer_base(&self, executer: bool) -> Result<BilanRejeuBase, EntDbError> {
        let manquants = self.journal_manquants().await?;
        let nombre = |n| manquants.iter().filter(|m| m.nature == n).count();
        let mut bilan = BilanRejeuBase {
            comptes: nombre(NatureEffacement::Compte),
            etablissements: nombre(NatureEffacement::Etablissement),
            registres: Vec::new(),
        };
        if executer {
            self.rejeu_marquer(TOUTE_LA_BASE, true).await?;
            let suppresseur = SuppresseurEnt::new(self);
            for m in &manquants {
                match m.nature {
                    NatureEffacement::Compte => self.compte_rejouer(m.numero, m.id).await?,
                    // Jamais validé : son numéro est pris, rien n'est effacé.
                    NatureEffacement::Annule => {
                        let mut c = self.pool().acquire().await.map_err(db)?;
                        noter_applique(&mut c, m.numero, m.nature, m.id).await?;
                    }
                    NatureEffacement::Etablissement => {
                        suppresseur.rejouer(m.numero, m.id).await.map_err(|e| {
                            tracing::error!(etablissement = %m.id, erreur = %e, "suppression d'établissement non refaite");
                            EntDbError::ConflitDossier(
                                "la suppression d'un établissement n'a pas pu être refaite : ne pas rouvrir la base",
                            )
                        })?;
                    }
                }
            }
        }
        for (etab, nom) in self.conservation_etablissements().await? {
            let supprime = manquants
                .iter()
                .any(|m| m.nature == NatureEffacement::Etablissement && m.id == etab)
                || self.conservation_etab_supprime(etab).await?;
            if supprime {
                if executer {
                    self.rejeu_marquer(etab, false).await?;
                }
                continue;
            }
            let b = self.conservation_rejouer_registre(etab, executer).await?;
            bilan.registres.push((nom, etab, b));
        }
        if executer {
            self.rejeu_marquer(TOUTE_LA_BASE, false).await?;
        }
        Ok(bilan)
    }

    /// Le stockage a été perdu ou changé, la base est la bonne : réécrit le journal et les registres d'après elle. Refusé tant qu'un
    /// rejeu est attendu, car la base ne ferait alors pas foi.
    pub async fn rejeu_journal_perdu(&self) -> Result<usize, EntDbError> {
        if self.rejeu_attendu(None).await? {
            return Err(EntDbError::ConflitDossier(
                "un rejeu est attendu : la base ne fait pas foi, retrouvez d'abord le stockage",
            ));
        }
        let mut n = self.journal_reconstruire().await?;
        for (etab, _) in self.conservation_etablissements().await? {
            match self.conservation_derniere_copie(etab).await {
                Ok(_) => continue,
                Err(EntDbError::ConflitDossier(_)) => {}
                Err(e) => return Err(e),
            }
            self.conservation_noter_copie(etab, 0).await?;
            self.conservation_copier_registre(etab).await?;
            n += 1;
        }
        Ok(n)
    }

    /// Établissements de la base, pour l'outil d'exploitation.
    pub async fn conservation_etablissements(&self) -> Result<Vec<(Uuid, String)>, EntDbError> {
        sqlx::query_as(
            "SELECT id, nom FROM ent_etablissement
             UNION ALL
             SELECT m.etablissement_id, m.etablissement_id::text
               FROM (SELECT DISTINCT etablissement_id FROM ent_membership) m
              WHERE NOT EXISTS (SELECT 1 FROM ent_etablissement e WHERE e.id = m.etablissement_id)
              ORDER BY 2, 1",
        )
        .fetch_all(self.pool())
        .await
        .map_err(db)
    }
}
