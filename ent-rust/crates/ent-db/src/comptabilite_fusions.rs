//! Socle 48 (comptabilité) : **fusion de deux fiches fournisseur**, à deux personnes (R-CG23, migration 6462).
//!
//! Fusionner rattache les demandes, commandes, contrats, factures et articles d'une fiche à une autre : les factures encore à approuver
//! seront payées sur l'IBAN de la fiche qui absorbe. C'est donc un changement de bénéficiaire, protégé comme un changement d'IBAN : une
//! personne propose (`fournisseurs.gerer`), une **autre** confirme ou refuse (`fournisseurs.iban.valider`) en voyant les deux IBAN masqués.
//! L'IBAN validé de chaque fiche est relu à la confirmation : s'il a changé depuis la proposition, il faut proposer de nouveau.
//! L'établissement dont une seule personne tient la comptabilité décoche le réglage `fusion_deux_personnes` : la fusion se fait alors en
//! une fois, et la trace le dit.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::introuvable;
use crate::comptabilite_fournisseurs::parametres;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite_achats::*;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct LigneFusion {
    id: Uuid,
    source_id: Uuid,
    source_numero: String,
    source_nom: String,
    source_iban: Option<String>,
    cible_id: Uuid,
    cible_numero: String,
    cible_nom: String,
    cible_iban: Option<String>,
    factures: i64,
    motif: String,
    etat: String,
    propose_par_user_id: Uuid,
    propose_le: DateTime<Utc>,
    decide_par_user_id: Option<Uuid>,
    decide_le: Option<DateTime<Utc>>,
    motif_decision: Option<String>,
}

const SELECTION: &str = "SELECT p.id, p.source_id, s.numero AS source_numero, s.raison_sociale AS source_nom, bs.iban_masque AS source_iban, \
     p.cible_id, c.numero AS cible_numero, c.raison_sociale AS cible_nom, bc.iban_masque AS cible_iban, \
     (SELECT count(*) FROM ent_cg_facture_fournisseur f WHERE f.etablissement_id = p.etablissement_id AND f.fournisseur_id = p.source_id \
         AND f.etat NOT IN ('payee', 'annulee')) AS factures, \
     p.motif, p.etat, p.propose_par_user_id, p.propose_le, p.decide_par_user_id, p.decide_le, p.motif_decision \
   FROM ent_cg_fournisseur_fusion p \
   JOIN ent_cg_fournisseur s ON s.etablissement_id = p.etablissement_id AND s.id = p.source_id \
   JOIN ent_cg_fournisseur c ON c.etablissement_id = p.etablissement_id AND c.id = p.cible_id \
   LEFT JOIN ent_cg_fournisseur_banque bs ON bs.etablissement_id = p.etablissement_id AND bs.id = p.banque_source_id \
   LEFT JOIN ent_cg_fournisseur_banque bc ON bc.etablissement_id = p.etablissement_id AND bc.id = p.banque_cible_id";

fn vers_dto(
    l: LigneFusion,
    actor: Uuid,
    bilan: Option<FusionFournisseursDto>,
) -> PropositionFusionDto {
    PropositionFusionDto {
        id: l.id,
        source_id: l.source_id,
        source_numero: l.source_numero,
        source_raison_sociale: l.source_nom,
        source_iban_masque: l.source_iban,
        cible_id: l.cible_id,
        cible_numero: l.cible_numero,
        cible_raison_sociale: l.cible_nom,
        cible_iban_masque: l.cible_iban,
        factures_a_regler: l.factures,
        motif: l.motif,
        proposee_par_moi: l.propose_par_user_id == actor,
        etat: l.etat,
        propose_par_user_id: l.propose_par_user_id,
        propose_le: l.propose_le,
        decide_par_user_id: l.decide_par_user_id,
        decide_le: l.decide_le,
        motif_decision: l.motif_decision,
        bilan,
    }
}

fn motif_borne(m: &str) -> Result<&str, EntDbError> {
    let m = m.trim();
    if m.is_empty() {
        return Err(refus("motif obligatoire"));
    }
    if m.chars().count() > 300 {
        return Err(refus("motif : 300 caractères au plus"));
    }
    Ok(m)
}

impl PgEnt {
    /// Propose de fusionner la fiche `source` dans une autre (`fournisseurs.gerer`, motif obligatoire). Rien ne bouge avant la confirmation
    /// d'une autre personne, sauf si l'établissement a décoché la double validation : la fusion se fait alors tout de suite.
    pub async fn cg_fusionner_fournisseurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source: Uuid,
        b: &FusionnerFournisseursBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionFusionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let motif = motif_borne(&b.motif)?;
        if source == b.cible_id {
            return Err(refus("un fournisseur ne fusionne pas avec lui-même"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrouiller(&mut tx, source, b.cible_id).await?;
        fusion_possible(&mut tx, etab, entite, source, b.cible_id).await?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_fusion WHERE etablissement_id = $1 AND source_id = $2 AND etat = 'proposee')",
        )
        .bind(etab)
        .bind(source)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("une fusion de cette fiche attend déjà sa décision"));
        }
        let deux = parametres(&mut tx, etab, entite)
            .await?
            .fusion_deux_personnes;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_fournisseur_fusion (id, etablissement_id, source_id, cible_id, motif, banque_source_id, banque_cible_id, \
                deux_personnes, etat, propose_par_user_id, propose_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'proposee', $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(source)
        .bind(b.cible_id)
        .bind(motif)
        .bind(banque_validee(&mut tx, etab, source).await?)
        .bind(banque_validee(&mut tx, etab, b.cible_id).await?)
        .bind(deux)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_fusion_proposee",
            Some(source),
            None,
            maintenant,
        )
        .await?;
        let bilan = if deux {
            None
        } else {
            let bilan = appliquer(&mut tx, etab, source, b.cible_id, maintenant).await?;
            decider(&mut tx, etab, id, "confirmee", actor, None, maintenant).await?;
            geste(
                &mut tx,
                etab,
                actor,
                "fournisseur_fusionne",
                Some(source),
                None,
                maintenant,
            )
            .await?;
            Some(bilan)
        };
        let dto = vers_dto(lire(&mut tx, etab, id).await?, actor, bilan);
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Fusions qui attendent leur décision, la plus ancienne d'abord.
    pub async fn cg_fusions_a_decider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PropositionFusionDto>, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneFusion> =
            sqlx::query_as(&format!("{SELECTION} WHERE p.etablissement_id = $1 AND p.etat = 'proposee' ORDER BY p.propose_le, p.id"))
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|x| vers_dto(x, actor, None)).collect())
    }

    /// Confirme une fusion proposée par une autre personne (`fournisseurs.iban.valider`). Tout est relu : états des fiches, factures
    /// approuvées, IBAN en attente et IBAN validés vus à la proposition.
    pub async fn cg_confirmer_fusion_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionFusionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursIbanValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Verrous des fiches d'abord, puis la proposition : même ordre qu'à la proposition.
        let vue = lire(&mut tx, etab, id).await?;
        verrouiller(&mut tx, vue.source_id, vue.cible_id).await?;
        let p = proposition(&mut tx, etab, id).await?;
        if crate::individu::meme_individu(&mut tx, etab, p.propose_par, actor).await? {
            return Err(conflit(
                "la fusion se confirme par une autre personne que celle qui l'a proposée (R-CG23)",
            ));
        }
        fusion_possible(&mut tx, etab, entite, vue.source_id, vue.cible_id).await?;
        if banque_validee(&mut tx, etab, vue.source_id).await? != p.banque_source
            || banque_validee(&mut tx, etab, vue.cible_id).await? != p.banque_cible
        {
            return Err(conflit(
                "les coordonnées bancaires d'une des fiches ont changé depuis la proposition : la refuser, puis proposer de nouveau",
            ));
        }
        let bilan = appliquer(&mut tx, etab, vue.source_id, vue.cible_id, maintenant).await?;
        decider(&mut tx, etab, id, "confirmee", actor, None, maintenant).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_fusionne",
            Some(vue.source_id),
            None,
            maintenant,
        )
        .await?;
        let dto = vers_dto(lire(&mut tx, etab, id).await?, actor, Some(bilan));
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Refuse une fusion proposée (`fournisseurs.iban.valider`, motif obligatoire) : rien ne bouge.
    pub async fn cg_refuser_fusion_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionFusionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursIbanValider)
            .await?;
        let motif = motif_borne(&b.motif)?;
        self.cg_clore_fusion(
            etab,
            actor,
            id,
            "refusee",
            Some(motif),
            "fournisseur_fusion_refusee",
            maintenant,
        )
        .await
    }

    /// Retire une fusion proposée (`fournisseurs.gerer`) : son auteur s'est trompé, ou elle n'a plus lieu d'être.
    pub async fn cg_annuler_fusion_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionFusionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        self.cg_clore_fusion(
            etab,
            actor,
            id,
            "annulee",
            None,
            "fournisseur_fusion_annulee",
            maintenant,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn cg_clore_fusion(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        etat: &str,
        motif: Option<&str>,
        action: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionFusionDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        proposition(&mut tx, etab, id).await?;
        decider(&mut tx, etab, id, etat, actor, motif, maintenant).await?;
        let l = lire(&mut tx, etab, id).await?;
        geste(
            &mut tx,
            etab,
            actor,
            action,
            Some(l.source_id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(vers_dto(l, actor, None))
    }
}

struct Proposition {
    propose_par: Uuid,
    banque_source: Option<Uuid>,
    banque_cible: Option<Uuid>,
}

/// Proposition encore à décider, verrouillée.
async fn proposition(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Proposition, EntDbError> {
    let (etat, propose_par, banque_source, banque_cible): (String, Uuid, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT etat, propose_par_user_id, banque_source_id, banque_cible_id FROM ent_cg_fournisseur_fusion \
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etat != "proposee" {
        return Err(conflit("cette fusion est déjà décidée"));
    }
    Ok(Proposition {
        propose_par,
        banque_source,
        banque_cible,
    })
}

async fn lire(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LigneFusion, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECTION} WHERE p.etablissement_id = $1 AND p.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn decider(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    etat: &str,
    actor: Uuid,
    motif: Option<&str>,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_cg_fournisseur_fusion SET etat = $3, decide_par_user_id = $4, decide_le = $5, motif_decision = $6 \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .bind(etat)
    .bind(actor)
    .bind(maintenant)
    .bind(motif)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Verrou des deux fiches, partagé avec le dépôt et la décision des factures : dans l'ordre des identifiants, jamais d'interblocage.
async fn verrouiller(conn: &mut PgConnection, source: Uuid, cible: Uuid) -> Result<(), EntDbError> {
    let mut ids = [source, cible];
    ids.sort();
    for i in ids {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_facture:' || $1::TEXT, 0))")
            .bind(i)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(())
}

async fn banque_validee(
    conn: &mut PgConnection,
    etab: Uuid,
    fournisseur: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar("SELECT id FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide'")
        .bind(etab)
        .bind(fournisseur)
        .fetch_optional(conn)
        .await
        .map_err(db)
}

/// La fusion peut-elle se faire maintenant ? Vérifié à la proposition, puis à la confirmation.
async fn fusion_possible(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    source: Uuid,
    cible: Uuid,
) -> Result<(), EntDbError> {
    if etat_fiche(conn, etab, entite, source).await? == "fusionne" {
        return Err(conflit("fiche déjà fusionnée"));
    }
    if etat_fiche(conn, etab, entite, cible).await? != "actif" {
        return Err(conflit("la fiche qui absorbe doit être active"));
    }
    let en_attente: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'en_attente')",
    )
    .bind(etab)
    .bind(source)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if en_attente {
        return Err(conflit(
            "un IBAN est en attente de validation sur la fiche : le refuser ou le valider d'abord",
        ));
    }
    // Une facture approuvée l'a été pour ce fournisseur et son IBAN : la fusion attend son paiement.
    let approuvee: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND fournisseur_id = $2 \
           AND etat IN ('bon_a_payer_1', 'bon_a_payer'))",
    )
    .bind(etab)
    .bind(source)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if approuvee {
        return Err(conflit("des factures approuvées restent à payer sur cette fiche : les payer ou retirer leur bon à payer d'abord"));
    }
    Ok(())
}

/// Fait la fusion : l'historique est rattaché à la fiche qui absorbe ; les écritures déjà passées restent sur le tiers d'origine.
async fn appliquer(
    conn: &mut PgConnection,
    etab: Uuid,
    source: Uuid,
    cible: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<FusionFournisseursDto, EntDbError> {
    sqlx::query(
        "UPDATE ent_cg_fournisseur SET etat = 'fusionne', fusionne_dans_id = $3, fusionne_le = $4, maj_le = $4 \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(source)
    .bind(cible)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    // Une récurrence laissée sur la fiche absorbée serait refusée à sa prochaine échéance.
    let recurrentes = rattacher(conn, "ent_cg_demande_recurrente", etab, source, cible).await?;
    Ok(FusionFournisseursDto {
        demandes: recurrentes + rattacher(conn, "ent_cg_demande", etab, source, cible).await?,
        commandes: rattacher(conn, "ent_cg_commande", etab, source, cible).await?,
        contrats: rattacher(conn, "ent_cg_contrat", etab, source, cible).await?,
        factures: rattacher(conn, "ent_cg_facture_fournisseur", etab, source, cible).await?,
        articles: rattacher(conn, "ent_cg_catalogue_article", etab, source, cible).await?,
    })
}

async fn etat_fiche(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<String, EntDbError> {
    sqlx::query_scalar("SELECT etat FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
        .bind(etab)
        .bind(id)
        .bind(entite)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Rattache à la fiche qui absorbe les lignes d'une table portant `fournisseur_id` ; rend leur nombre. Requêtes écrites en dur
/// (aucun nom de table dynamique).
async fn rattacher(
    conn: &mut PgConnection,
    table: &str,
    etab: Uuid,
    source: Uuid,
    cible: Uuid,
) -> Result<i64, EntDbError> {
    let sql = match table {
        "ent_cg_demande" => "UPDATE ent_cg_demande SET fournisseur_id = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2",
        "ent_cg_demande_recurrente" => {
            "UPDATE ent_cg_demande_recurrente SET fournisseur_id = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2"
        }
        "ent_cg_commande" => "UPDATE ent_cg_commande SET fournisseur_id = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2",
        "ent_cg_contrat" => "UPDATE ent_cg_contrat SET fournisseur_id = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2",
        "ent_cg_facture_fournisseur" => "UPDATE ent_cg_facture_fournisseur SET fournisseur_id = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2",
        "ent_cg_catalogue_article" => "UPDATE ent_cg_catalogue_article SET fournisseur_id = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2",
        _ => return Err(refus("table de rattachement inconnue")),
    };
    let n = sqlx::query(sql)
        .bind(etab)
        .bind(source)
        .bind(cible)
        .execute(conn)
        .await
        .map_err(db)?
        .rows_affected();
    Ok(i64::try_from(n).unwrap_or(i64::MAX))
}
