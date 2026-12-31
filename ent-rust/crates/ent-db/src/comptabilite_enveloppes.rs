//! Socle 48, lot CG2 : **enveloppes** par pôle, discipline, séjour ou projet (CGA-131 à 138, migration 8144).
//!
//! Les crédits d'une enveloppe sont la somme d'écritures en ajout seul (dotations, virements, dépassements autorisés). L'engagé est la
//! somme des demandes d'achat rattachées, soumises ou validées : le dépassement est interdit au demandeur (CGA-137), qui peut en
//! demander l'autorisation motivée à la direction. S'y ajoutent les scénarios (variation d'un brouillon) et le document du conseil.

use crate::comptabilite::{entite_id, exercice_courant, geste};
use crate::comptabilite_partage::personnes;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

const MONTANT_MAX: i64 = 100_000_000_000;

/// États d'une demande d'achat qui pèsent sur son enveloppe.
const ENGAGEANTS: &str = "('soumise', 'validee', 'commandee', 'close')";

fn texte<'a>(v: &'a str, max: usize, message: &'static str) -> Result<&'a str, EntDbError> {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > max {
        return Err(refus(message));
    }
    Ok(v)
}

fn montant(v: i64) -> Result<i64, EntDbError> {
    if v <= 0 || v > MONTANT_MAX {
        return Err(refus("montant : supérieur à zéro"));
    }
    Ok(v)
}

/// Verrou et responsable de l'enveloppe ; plus rien ne bouge sur un exercice clos.
async fn verrouiller(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Option<Uuid>, String)> = sqlx::query_as(
        "SELECT v.responsable_user_id, x.etat FROM ent_cg_enveloppe v \
           JOIN ent_cg_exercice x ON x.etablissement_id = v.etablissement_id AND x.id = v.exercice_id \
          WHERE v.etablissement_id = $1 AND v.id = $2 FOR UPDATE OF v",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (responsable, etat) = r.ok_or_else(|| refus("enveloppe inconnue"))?;
    if etat == "clos" {
        return Err(conflit("exercice clos : l'enveloppe ne bouge plus"));
    }
    Ok(responsable)
}

/// Crédits et engagé d'une enveloppe, hors la demande indiquée.
async fn solde(conn: &mut PgConnection, etab: Uuid, id: Uuid, hors: Option<Uuid>) -> Result<(i64, i64), EntDbError> {
    sqlx::query_as(&format!(
        "SELECT COALESCE((SELECT sum(montant_centimes) FROM ent_cg_enveloppe_credit WHERE etablissement_id = $1 AND enveloppe_id = $2), 0)::BIGINT, \
                COALESCE((SELECT sum(d.total_ht_centimes + d.total_tva_centimes) FROM ent_cg_demande_enveloppe r \
                            JOIN ent_cg_demande d ON d.etablissement_id = r.etablissement_id AND d.id = r.demande_id \
                           WHERE r.etablissement_id = $1 AND r.enveloppe_id = $2 AND d.etat IN {ENGAGEANTS} \
                             AND ($3::uuid IS NULL OR d.id <> $3)), 0)::BIGINT"
    ))
    .bind(etab)
    .bind(id)
    .bind(hors)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// À la soumission d'une demande rattachée : elle doit tenir dans le disponible de son enveloppe (CGA-137).
pub(crate) async fn controler_demande(conn: &mut PgConnection, etab: Uuid, demande: Uuid) -> Result<(), EntDbError> {
    let r: Option<(Uuid, i64)> = sqlx::query_as(
        "SELECT r.enveloppe_id, d.total_ht_centimes + d.total_tva_centimes FROM ent_cg_demande_enveloppe r \
           JOIN ent_cg_demande d ON d.etablissement_id = r.etablissement_id AND d.id = r.demande_id \
          WHERE r.etablissement_id = $1 AND r.demande_id = $2",
    )
    .bind(etab)
    .bind(demande)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((enveloppe, total)) = r else { return Ok(()) };
    verrouiller(conn, etab, enveloppe).await?;
    let (credits, engage) = solde(conn, etab, enveloppe, Some(demande)).await?;
    if engage.saturating_add(total) > credits {
        return Err(conflit("le disponible de l'enveloppe ne couvre pas cette demande : demander un dépassement à la direction"));
    }
    Ok(())
}

async fn crediter(
    conn: &mut PgConnection,
    etab: Uuid,
    enveloppe: Uuid,
    poste: &str,
    nature: &str,
    montant: i64,
    motif: Option<&str>,
    actor: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_enveloppe_credit (id, etablissement_id, enveloppe_id, poste, nature, montant_centimes, motif, saisi_par_user_id, saisi_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(enveloppe)
    .bind(poste)
    .bind(nature)
    .bind(montant)
    .bind(motif)
    .bind(actor)
    .bind(le)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    async fn cg_peut(&self, etab: Uuid, actor: Uuid, role: &str, action: Action) -> bool {
        self.fin_exiger(etab, actor, role, action).await.is_ok()
    }

    /// Enveloppes d'un exercice (par défaut le dernier exercice ouvert) : toutes pour qui prépare ou vote le budget, sinon celles dont la personne est responsable ou membre.
    pub async fn cg_enveloppes_a(&self, etab: Uuid, actor: Uuid, role: &str, exercice: Option<Uuid>, maintenant: DateTime<Utc>) -> Result<EnveloppesDto, EntDbError> {
        let prepare = self.cg_peut(etab, actor, role, Action::BudgetPreparer).await;
        let tout = prepare || self.cg_peut(etab, actor, role, Action::BudgetVoter).await;
        if !tout {
            self.fin_exiger(etab, actor, role, Action::AchatsDemander).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let exercice = match exercice {
            Some(x) => Some(x),
            None => exercice_courant(&mut tx, etab, entite, maintenant).await?.map(|x| x.0),
        };
        let rows: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT e.id, e.nature, e.libelle, e.responsable_user_id FROM ent_cg_enveloppe e \
              WHERE e.etablissement_id = $1 AND e.entite_id = $2 AND e.exercice_id = $3 \
                AND ($4 OR e.responsable_user_id = $5 OR EXISTS (SELECT 1 FROM ent_cg_enveloppe_membre m \
                        WHERE m.etablissement_id = e.etablissement_id AND m.enveloppe_id = e.id AND m.user_id = $5)) \
              ORDER BY e.nature, e.libelle",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(tout)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut enveloppes = Vec::with_capacity(rows.len());
        for (id, nature, libelle, responsable) in rows {
            let membres: Vec<Uuid> =
                sqlx::query_scalar("SELECT user_id FROM ent_cg_enveloppe_membre WHERE etablissement_id = $1 AND enveloppe_id = $2")
                    .bind(etab)
                    .bind(id)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
            let membres = personnes(&mut tx, &membres).await?;
            let responsable = match responsable {
                Some(u) => personnes(&mut tx, &[u]).await?.pop(),
                None => None,
            };
            let postes: Vec<(String, i64)> = sqlx::query_as(
                "SELECT poste, sum(montant_centimes)::BIGINT FROM ent_cg_enveloppe_credit \
                  WHERE etablissement_id = $1 AND enveloppe_id = $2 GROUP BY poste ORDER BY poste",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let demandes: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
                "SELECT d.id, d.objet, d.etat, d.total_ht_centimes + d.total_tva_centimes FROM ent_cg_demande_enveloppe r \
                   JOIN ent_cg_demande d ON d.etablissement_id = r.etablissement_id AND d.id = r.demande_id \
                  WHERE r.etablissement_id = $1 AND r.enveloppe_id = $2 ORDER BY d.objet, d.id",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let depassements: Vec<(Uuid, String, i64, String, String)> = sqlx::query_as(
                "SELECT p.id, p.poste, p.montant_centimes, p.motif, COALESCE(NULLIF(btrim(u.display_name), ''), u.email) \
                   FROM ent_cg_enveloppe_depassement p JOIN ent_user u ON u.id = p.demande_par_user_id \
                  WHERE p.etablissement_id = $1 AND p.enveloppe_id = $2 AND p.accorde IS NULL ORDER BY p.demande_le",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let (credits, engage) = solde(&mut tx, etab, id, None).await?;
            let est_responsable = responsable.as_ref().is_some_and(|r| r.user_id == actor);
            enveloppes.push(EnveloppeDto {
                id,
                nature,
                libelle,
                responsable: responsable.map(|p| PersonneEnveloppeDto { user_id: p.user_id, nom: p.nom }),
                membres: membres.into_iter().map(|p| PersonneEnveloppeDto { user_id: p.user_id, nom: p.nom }).collect(),
                postes: postes.into_iter().map(|(poste, montant_centimes)| PosteEnveloppeDto { poste, montant_centimes }).collect(),
                credits_centimes: credits,
                engage_centimes: engage,
                disponible_centimes: credits - engage,
                demandes: demandes
                    .into_iter()
                    .map(|(demande_id, objet, etat, montant_centimes)| DemandeEnveloppeDto { demande_id, objet, etat, montant_centimes })
                    .collect(),
                est_responsable,
                depassements: depassements
                    .into_iter()
                    .map(|(id, poste, montant_centimes, motif, demandeur)| DemandeDepassementDto { id, poste, montant_centimes, motif, demandeur })
                    .collect(),
            });
        }
        let possibles = if prepare {
            let ids = self.porteurs_du_droit_conn(&mut tx, etab, Action::AchatsDemander).await?;
            personnes(&mut tx, &ids).await?.into_iter().map(|p| PersonneEnveloppeDto { user_id: p.user_id, nom: p.nom }).collect()
        } else {
            Vec::new()
        };
        let miennes: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
            "SELECT d.id, d.objet, d.etat, d.total_ht_centimes + d.total_tva_centimes FROM ent_cg_demande d \
              WHERE d.etablissement_id = $1 AND d.entite_id = $2 AND d.demandeur_user_id = $3 AND d.etat IN ('brouillon', 'a_completer') \
              ORDER BY d.objet, d.id",
        )
        .bind(etab)
        .bind(entite)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(EnveloppesDto {
            exercice_id: exercice,
            peut_creer: prepare,
            peut_decider: self.cg_peut(etab, actor, role, Action::BudgetVoter).await,
            enveloppes,
            possibles,
            mes_demandes: miennes
                .into_iter()
                .map(|(demande_id, objet, etat, montant_centimes)| DemandeEnveloppeDto { demande_id, objet, etat, montant_centimes })
                .collect(),
        })
    }

    /// Crée une enveloppe avec son responsable, ses membres et ses dotations par poste (`budget.preparer`).
    pub async fn cg_creer_enveloppe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerEnveloppeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EnveloppesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let libelle = texte(&b.libelle, 120, "libellé : 1 à 120 caractères")?;
        if !matches!(b.nature.as_str(), "pole" | "discipline" | "sejour" | "projet") {
            return Err(refus("nature d'enveloppe inconnue"));
        }
        if b.postes.is_empty() || b.postes.len() > 50 || b.membres.len() > 100 {
            return Err(refus("1 à 50 postes et 100 membres au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ouvert: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3",
        )
        .bind(etab)
        .bind(b.exercice_id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert.as_deref() != Some("ouvert") {
            return Err(refus("exercice inconnu ou fermé"));
        }
        let possibles = self.porteurs_du_droit_conn(&mut tx, etab, Action::AchatsDemander).await?;
        if b.responsable_user_id.iter().chain(&b.membres).any(|u| !possibles.contains(u)) {
            return Err(refus("responsable et membres : des personnels qui peuvent demander des achats"));
        }
        let id = Uuid::new_v4();
        let cree = sqlx::query(
            "INSERT INTO ent_cg_enveloppe (id, etablissement_id, entite_id, exercice_id, nature, libelle, responsable_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (etablissement_id, exercice_id, libelle) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(b.exercice_id)
        .bind(&b.nature)
        .bind(libelle)
        .bind(b.responsable_user_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if cree.rows_affected() == 0 {
            return Err(conflit("une enveloppe porte déjà ce nom pour cet exercice"));
        }
        for membre in &b.membres {
            sqlx::query(
                "INSERT INTO ent_cg_enveloppe_membre (etablissement_id, enveloppe_id, user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(membre)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for p in &b.postes {
            let poste = texte(&p.poste, 120, "poste : 1 à 120 caractères")?;
            crediter(&mut tx, etab, id, poste, "dotation", montant(p.montant_centimes)?, None, actor, maintenant).await?;
        }
        geste(&mut tx, etab, actor, "enveloppe_creee", Some(id), None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        self.cg_enveloppes_a(etab, actor, role, Some(b.exercice_id), maintenant).await
    }

    /// Virement entre postes (CGA-134) : le responsable au sein de son enveloppe, qui prépare le budget entre enveloppes.
    pub async fn cg_virer_enveloppe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &VirementEnveloppeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let prepare = self.cg_peut(etab, actor, role, Action::BudgetPreparer).await;
        if !prepare {
            self.fin_exiger(etab, actor, role, Action::AchatsDemander).await?;
        }
        let montant = montant(b.montant_centimes)?;
        let motif = texte(&b.motif, 300, "motif : 1 à 300 caractères")?;
        let source_poste = texte(&b.source_poste, 120, "poste : 1 à 120 caractères")?;
        let cible_poste = texte(&b.cible_poste, 120, "poste : 1 à 120 caractères")?;
        if b.source_enveloppe_id == b.cible_enveloppe_id && source_poste == cible_poste {
            return Err(refus("le virement doit changer de poste"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrous pris dans un ordre constant.
        let mut ids = [b.source_enveloppe_id, b.cible_enveloppe_id];
        ids.sort_unstable();
        for id in ids {
            let responsable = verrouiller(&mut tx, etab, id).await?;
            if !prepare && (b.source_enveloppe_id != b.cible_enveloppe_id || responsable != Some(actor)) {
                return Err(refus("seul le responsable vire au sein de son enveloppe"));
            }
        }
        let exercices: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT exercice_id) FROM ent_cg_enveloppe WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids[..])
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if exercices != 1 {
            return Err(refus("les deux enveloppes doivent être du même exercice"));
        }
        let sur_poste: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(montant_centimes), 0)::BIGINT FROM ent_cg_enveloppe_credit \
              WHERE etablissement_id = $1 AND enveloppe_id = $2 AND poste = $3",
        )
        .bind(etab)
        .bind(b.source_enveloppe_id)
        .bind(source_poste)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (credits, engage) = solde(&mut tx, etab, b.source_enveloppe_id, None).await?;
        let libre = if b.source_enveloppe_id == b.cible_enveloppe_id { sur_poste } else { sur_poste.min(credits - engage) };
        if montant > libre {
            return Err(conflit("le poste ou l'enveloppe de départ n'a pas assez de crédits disponibles"));
        }
        crediter(&mut tx, etab, b.source_enveloppe_id, source_poste, "virement", -montant, Some(motif), actor, maintenant).await?;
        crediter(&mut tx, etab, b.cible_enveloppe_id, cible_poste, "virement", montant, Some(motif), actor, maintenant).await?;
        geste(&mut tx, etab, actor, "enveloppe_virement", Some(b.source_enveloppe_id), None, maintenant).await?;
        tx.commit().await.map_err(db)
    }

    /// Rattache une demande d'achat à une enveloppe : son demandeur, membre ou responsable de l'enveloppe.
    pub async fn cg_rattacher_demande_enveloppe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        enveloppe: Uuid,
        b: &RattacherDemandeBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let responsable = verrouiller(&mut tx, etab, enveloppe).await?;
        let membre: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_enveloppe_membre WHERE etablissement_id = $1 AND enveloppe_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(enveloppe)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !membre && responsable != Some(actor) {
            return Err(refus("enveloppe réservée à son responsable et à ses membres"));
        }
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2 AND demandeur_user_id = $3 \
                AND etat IN ('brouillon', 'a_completer'))",
        )
        .bind(etab)
        .bind(b.demande_id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(refus("seul le demandeur rattache sa demande, avant de la soumettre"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_demande_enveloppe (etablissement_id, demande_id, enveloppe_id) VALUES ($1, $2, $3) \
             ON CONFLICT (etablissement_id, demande_id) DO UPDATE SET enveloppe_id = EXCLUDED.enveloppe_id",
        )
        .bind(etab)
        .bind(b.demande_id)
        .bind(enveloppe)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Demande motivée de dépassement (CGA-137) par le responsable, un membre ou qui prépare le budget.
    pub async fn cg_demander_depassement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        enveloppe: Uuid,
        b: &DepassementEnveloppeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let prepare = self.cg_peut(etab, actor, role, Action::BudgetPreparer).await;
        if !prepare {
            self.fin_exiger(etab, actor, role, Action::AchatsDemander).await?;
        }
        let montant = montant(b.montant_centimes)?;
        let poste = texte(&b.poste, 120, "poste : 1 à 120 caractères")?;
        let motif = texte(&b.motif, 300, "motif : 1 à 300 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let responsable = verrouiller(&mut tx, etab, enveloppe).await?;
        let membre: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_enveloppe_membre WHERE etablissement_id = $1 AND enveloppe_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(enveloppe)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !prepare && !membre && responsable != Some(actor) {
            return Err(refus("enveloppe réservée à son responsable et à ses membres"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_enveloppe_depassement (id, etablissement_id, enveloppe_id, poste, montant_centimes, motif, demande_par_user_id, demande_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(enveloppe)
        .bind(poste)
        .bind(montant)
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// La direction accorde ou refuse un dépassement (CGA-138, `budget.voter`), jamais le sien.
    pub async fn cg_decider_depassement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DeciderDepassementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetVoter).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String, i64, String, Uuid, Option<bool>)> = sqlx::query_as(
            "SELECT enveloppe_id, poste, montant_centimes, motif, demande_par_user_id, accorde FROM ent_cg_enveloppe_depassement \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (enveloppe, poste, montant, motif, demandeur, deja) = r.ok_or_else(|| refus("demande de dépassement inconnue"))?;
        if deja.is_some() {
            return Err(conflit("demande déjà décidée"));
        }
        if demandeur == actor {
            return Err(refus("un dépassement ne s'autorise pas soi-même"));
        }
        verrouiller(&mut tx, etab, enveloppe).await?;
        sqlx::query(
            "UPDATE ent_cg_enveloppe_depassement SET accorde = $3, decide_par_user_id = $4, decide_le = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.accorde)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if b.accorde {
            crediter(&mut tx, etab, enveloppe, &poste, "depassement", montant, Some(&motif), actor, maintenant).await?;
        }
        let action = if b.accorde { "enveloppe_depassement" } else { "enveloppe_depassement_refuse" };
        geste(&mut tx, etab, actor, action, Some(enveloppe), None, maintenant).await?;
        tx.commit().await.map_err(db)
    }
}

/// Socle fixe par discipline puis reste au prorata des poids ; la somme est exactement le total (plus forts restes).
pub(crate) fn repartir(total: i64, socle: i64, poids: &[i64]) -> Option<Vec<i64>> {
    let n = i64::try_from(poids.len()).ok()?;
    let reste = total.checked_sub(socle.checked_mul(n)?)?;
    let somme: i128 = poids.iter().map(|p| i128::from(*p)).sum();
    if reste < 0 || somme <= 0 || poids.iter().any(|p| *p < 0) {
        return None;
    }
    let mut parts: Vec<i64> = poids.iter().map(|p| socle + (i128::from(reste) * i128::from(*p) / somme) as i64).collect();
    let mut ordre: Vec<usize> = (0..poids.len()).collect();
    ordre.sort_by_key(|i| std::cmp::Reverse(i128::from(reste) * i128::from(poids[*i]) % somme));
    let manque = total - parts.iter().sum::<i64>();
    for i in ordre.into_iter().take(usize::try_from(manque).ok()?) {
        parts[i] += 1;
    }
    Some(parts)
}

const POSTE_CREDITS: &str = "Crédits pédagogiques";

impl PgEnt {
    /// Répartition **proposée** des crédits pédagogiques par matière (CGA-131). N'écrit rien.
    pub async fn cg_repartition_credits_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RepartitionCreditsBody,
    ) -> Result<RepartitionCreditsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let total = montant(b.total_centimes)?;
        if b.socle_centimes < 0 || b.socle_centimes > total {
            return Err(refus("socle : de 0 au total à répartir"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let exercice: Option<(chrono::NaiveDate, chrono::NaiveDate)> =
            sqlx::query_as("SELECT du, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3")
                .bind(etab)
                .bind(b.exercice_id)
                .bind(entite)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (du, au) = exercice.ok_or_else(|| refus("exercice inconnu"))?;
        // L'année scolaire qui recouvre le plus l'exercice.
        let annee: Option<(Uuid, chrono::NaiveDate, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT id, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND date_debut <= $3 AND date_fin >= $2 \
              ORDER BY (LEAST(date_fin, $3) - GREATEST(date_debut, $2)) DESC LIMIT 1",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, debut, fin) = annee.ok_or_else(|| refus("aucune année scolaire sur cet exercice"))?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?.clamp(debut, fin);
        let poids: Vec<(String, i64)> = match b.base.as_str() {
            // Un cours d'une semaine sur deux compte pour moitié.
            "heures" => sqlx::query_as(
                "SELECT m.libelle, sum(c.heures_hebdo * CASE WHEN c.semaines IN ('A', 'B') THEN 50 ELSE 100 END)::BIGINT \
                   FROM ent_cours c JOIN ent_matiere m ON m.id = c.matiere_id AND m.etablissement_id = c.etablissement_id \
                  WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.heures_hebdo > 0 \
                    AND c.ouvert_le <= $3 AND (c.ferme_le IS NULL OR c.ferme_le >= $3) \
                  GROUP BY m.libelle ORDER BY m.libelle",
            )
            .bind(etab)
            .bind(annee)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
            "eleves" => sqlx::query_as(
                "SELECT m.libelle, count(DISTINCT p.eleve_id) \
                   FROM ent_cours c JOIN ent_matiere m ON m.id = c.matiere_id AND m.etablissement_id = c.etablissement_id \
                   CROSS JOIN LATERAL ent_public_cours_jour(c.etablissement_id, $3, c.id) p \
                  WHERE c.etablissement_id = $1 AND c.annee_id = $2 \
                  GROUP BY m.libelle ORDER BY m.libelle",
            )
            .bind(etab)
            .bind(annee)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
            _ => return Err(refus("base de répartition : heures ou élèves")),
        };
        let mut avertissements = Vec::new();
        if poids.is_empty() {
            avertissements.push("Aucun cours avec matière trouvé : saisir les enveloppes à la main.".to_string());
            tx.commit().await.map_err(db)?;
            return Ok(RepartitionCreditsDto { base: b.base.clone(), lignes: Vec::new(), avertissements });
        }
        let parts = repartir(total, b.socle_centimes, &poids.iter().map(|p| p.1).collect::<Vec<_>>())
            .ok_or_else(|| refus("le socle par discipline dépasse le total à répartir"))?;
        let deja: Vec<String> =
            sqlx::query_scalar("SELECT libelle FROM ent_cg_enveloppe WHERE etablissement_id = $1 AND exercice_id = $2")
                .bind(etab)
                .bind(b.exercice_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let lignes = poids
            .into_iter()
            .zip(parts)
            .map(|((libelle, poids), montant_centimes)| CreditDisciplineDto {
                deja_creee: deja.contains(&libelle),
                libelle,
                poids,
                montant_centimes,
            })
            .collect();
        Ok(RepartitionCreditsDto { base: b.base.clone(), lignes, avertissements })
    }

    /// Crée les enveloppes de discipline vérifiées : toutes, ou aucune (`budget.preparer`).
    pub async fn cg_creer_credits_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCreditsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EnveloppesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        if b.lignes.is_empty() || b.lignes.len() > 100 {
            return Err(refus("1 à 100 disciplines à la fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ouvert: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3",
        )
        .bind(etab)
        .bind(b.exercice_id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert.as_deref() != Some("ouvert") {
            return Err(refus("exercice inconnu ou fermé"));
        }
        for l in &b.lignes {
            let libelle = texte(&l.libelle, 120, "libellé : 1 à 120 caractères")?;
            let dotation = montant(l.montant_centimes)?;
            let id = Uuid::new_v4();
            let cree = sqlx::query(
                "INSERT INTO ent_cg_enveloppe (id, etablissement_id, entite_id, exercice_id, nature, libelle, cree_le) \
                 VALUES ($1, $2, $3, $4, 'discipline', $5, $6) ON CONFLICT (etablissement_id, exercice_id, libelle) DO NOTHING",
            )
            .bind(id)
            .bind(etab)
            .bind(entite)
            .bind(b.exercice_id)
            .bind(libelle)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if cree.rows_affected() == 0 {
                return Err(conflit("une enveloppe porte déjà ce nom pour cet exercice : la retirer de la liste"));
            }
            crediter(&mut tx, etab, id, POSTE_CREDITS, "dotation", dotation, None, actor, maintenant).await?;
            geste(&mut tx, etab, actor, "enveloppe_creee", Some(id), None, maintenant).await?;
        }
        tx.commit().await.map_err(db)?;
        self.cg_enveloppes_a(etab, actor, role, Some(b.exercice_id), maintenant).await
    }
}

#[cfg(test)]
mod tests_repartition {
    use super::repartir;

    #[test]
    fn socle_puis_prorata_au_centime() {
        assert_eq!(repartir(1000, 100, &[1, 1, 1]), Some(vec![334, 333, 333]));
        assert_eq!(repartir(1000, 0, &[3, 1]), Some(vec![750, 250]));
        assert_eq!(repartir(100, 60, &[1, 1]), None);
        assert_eq!(repartir(100, 0, &[0, 0]), None);
    }
}
