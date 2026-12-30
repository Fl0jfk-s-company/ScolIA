//! Socle 49 (paie), compléments RH1, RH2, RH4 et RH6 : garanties du dossier et des contrats.
//!
//! * **Délégation de pouvoir** (R-RH49, RHP-274) : exigée pour signer un contrat ou enregistrer un licenciement ou une rupture
//!   conventionnelle dès qu'une délégation a été enregistrée, ou toujours si l'établissement le coche.
//! * **Cumul** (R-RH44) : un contrat d'un agent public (régime confirmé) exige une autorisation en cours à son début.
//! * **Périodes de protection** (R-RH43, RHP-272) : une rupture à l'initiative de l'employeur est refusée sans avis juridique
//!   consigné. Durées après le fait (maternité 10 semaines, paternité 10 semaines, mandat 12 mois) : **À CONFIRMER** par le
//!   juriste ; elles se corrigent à la saisie.
//! * **DPAE** (R-RH45), **nuits et astreintes** du socle 41 (R-RH50), **temps partiel thérapeutique** (RHP-277), clé de sécurité
//!   (RHP-270), revue des consultations (RHP-263), IBAN partagés (48 R-CG47). Aucune donnée médicale : des dates et des codes.

use crate::champs_chiffres::ChampsSensibles;
use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::{journaliser, journaliser_detail};
use crate::paie_rh13a::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paie_complements::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Motifs de fin à l'initiative de l'employeur, que la protection bloque.
const RUPTURES_EMPLOYEUR: [&str; 5] = [
    "licenciement",
    "rupture_conventionnelle",
    "rupture_periode_essai",
    "rupture_anticipee_cdd",
    "autre",
];

/// Fin de la protection après la fin du fait, selon le motif [NV].
pub(crate) fn fin_protection_de(motif: &str, fin_fait: NaiveDate) -> NaiveDate {
    match motif {
        "maternite" | "paternite" => fin_fait + Duration::days(70),
        "mandat" => fin_fait
            .checked_add_months(Months::new(12))
            .unwrap_or(fin_fait),
        _ => fin_fait,
    }
}

pub(crate) async fn reglage_garanties(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglageGarantiesDto, EntDbError> {
    let l: Option<(bool, bool)> = sqlx::query_as(
        "SELECT delegation_toujours_exigee, arrete_exige_dpae FROM ent_rh_garantie_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(
        l.map_or_else(ReglageGarantiesDto::default, |(a, b)| ReglageGarantiesDto {
            delegation_toujours_exigee: a,
            arrete_exige_dpae: b,
        }),
    )
}

/// R-RH49 : délégation en cours pour `objet` (`contrats` : détenue par `acteur` ; `ruptures` : en cours, quel qu'en soit le
/// titulaire).
pub(crate) async fn exiger_delegation(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Option<Uuid>,
    objet: &str,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    let toujours = reglage_garanties(&mut *conn, etab)
        .await?
        .delegation_toujours_exigee;
    let actif: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_delegation_pouvoir WHERE etablissement_id = $1)",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !toujours && !actif {
        return Ok(());
    }
    let en_cours: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_delegation_pouvoir WHERE etablissement_id = $1 AND revoque_le IS NULL \
            AND objet IN ($2, 'tous') AND du <= $3 AND au >= $3 AND ($4::uuid IS NULL OR delegataire_user_id = $4))",
    )
    .bind(etab)
    .bind(objet)
    .bind(jour)
    .bind(acteur)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if en_cours {
        Ok(())
    } else {
        Err(conflit(
            "aucune délégation de pouvoir en cours pour cette signature ou cette rupture : l'enregistrer d'abord",
        ))
    }
}

/// R-RH44 : un agent public ne signe un contrat de l'organisme qu'avec une autorisation de cumul qui couvre son début.
pub(crate) async fn exiger_cumul(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    debut: NaiveDate,
) -> Result<(), EntDbError> {
    let manque: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_salarie s \
            JOIN ent_agent_engagement g ON g.etablissement_id = s.etablissement_id AND g.agent_id = s.agent_id \
            JOIN ent_rh_regime_engagement r ON r.etablissement_id = g.etablissement_id AND r.engagement_id = g.id \
           WHERE s.etablissement_id = $1 AND s.id = $2 AND r.etat = 'confirme' \
             AND r.regime_juridique IN ('agent_public_etat', 'fonctionnaire_territorial') \
             AND r.du <= $3 AND (r.au IS NULL OR r.au >= $3)) \
          AND NOT EXISTS (SELECT 1 FROM ent_rh_cumul_autorisation c WHERE c.etablissement_id = $1 AND c.salarie_id = $2 \
             AND c.du <= $3 AND c.au >= $3)",
    )
    .bind(etab)
    .bind(salarie)
    .bind(debut)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if manque {
        Err(conflit(
            "agent public : enregistrer l'autorisation de cumul avant de signer le contrat",
        ))
    } else {
        Ok(())
    }
}

/// R-RH43 : refuse une rupture de l'employeur en période protégée sans avis juridique consigné.
pub(crate) async fn exiger_hors_protection(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    motif: &str,
    jour: NaiveDate,
    fin: NaiveDate,
) -> Result<(), EntDbError> {
    if !RUPTURES_EMPLOYEUR.contains(&motif) {
        return Ok(());
    }
    let protege: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_periode_protegee p WHERE p.etablissement_id = $1 AND p.salarie_id = $2 \
             AND p.annulee_le IS NULL AND p.avis_le IS NULL AND p.du <= GREATEST($3, $4) AND p.fin_protection >= LEAST($3, $4)) \
          OR EXISTS (SELECT 1 FROM ent_paie_arret a WHERE a.etablissement_id = $1 AND a.salarie_id = $2 AND a.professionnel \
             AND a.annule_le IS NULL AND a.du <= GREATEST($3, $4) AND a.au >= LEAST($3, $4) \
             AND NOT EXISTS (SELECT 1 FROM ent_rh_periode_protegee p WHERE p.etablissement_id = a.etablissement_id \
                AND p.salarie_id = a.salarie_id AND p.motif = 'at_mp' AND p.annulee_le IS NULL AND p.avis_le IS NOT NULL \
                AND p.du <= a.au AND p.fin_protection >= a.du))",
    )
    .bind(etab)
    .bind(salarie)
    .bind(jour)
    .bind(fin)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if protege {
        Err(conflit(
            "période de protection : consigner l'avis juridique sur la période avant d'enregistrer cette rupture",
        ))
    } else {
        Ok(())
    }
}

/// R-RH45 : une entrée du mois sans DPAE attestée empêche l'arrêté (réglable).
pub(crate) async fn exiger_dpae_des_entrees(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    mois: NaiveDate,
) -> Result<(), EntDbError> {
    if !reglage_garanties(&mut *conn, etab).await?.arrete_exige_dpae {
        return Ok(());
    }
    let fin = mois.checked_add_months(Months::new(1)).unwrap_or(mois);
    let manque: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_contrat c JOIN ent_rh_salarie s \
             ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id \
           WHERE c.etablissement_id = $1 AND s.employeur_id = $2 AND c.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
             AND c.du >= $3 AND c.du < $4 \
             AND NOT EXISTS (SELECT 1 FROM ent_rh_dpae d WHERE d.etablissement_id = c.etablissement_id AND d.contrat_id = c.id))",
    )
    .bind(etab)
    .bind(employeur)
    .bind(mois)
    .bind(fin)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if manque {
        Err(conflit(
            "une entrée du mois n'a pas de déclaration préalable à l'embauche attestée : la saisir avant l'arrêté",
        ))
    } else {
        Ok(())
    }
}

/// Nuits assurées, astreintes et temps partiel thérapeutique du mois, portés en variables de la période ouverte (R-RH50,
/// RHP-277, RHP-278). Rend (créées, annulées). Idempotent ; un fait retiré annule sa variable.
pub(crate) async fn importer_nuits_et_tpt(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    mois: NaiveDate,
    periode: Uuid,
    actor: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(u32, u32), EntDbError> {
    let fin = mois
        .checked_add_months(Months::new(1))
        .and_then(|d| d.pred_opt())
        .unwrap_or(mois);
    let version = mois.year() * 12 + mois.month() as i32;
    // Les sources : (code, libellé, unité, type, sélection des faits : source, salarié, quantité en millièmes).
    let sources: [(&str, &str, &str, &str, i32, &str); 3] = [
        (
            "internat_nuit_h",
            "Heures de nuit à l'internat",
            "heure",
            "internat_nuit",
            1,
            "SELECT n.id AS source, s.id AS salarie, round(extract(epoch FROM (n.fin_le - n.pris_le)) / 3.6)::BIGINT AS q \
               FROM ent_internat_service_nuit n \
               JOIN ent_personne p ON p.etablissement_id = n.etablissement_id AND p.user_id = n.user_id \
               JOIN ent_agent a ON a.etablissement_id = p.etablissement_id AND a.personne_id = p.id \
               JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.agent_id = a.id AND s.employeur_id = $2 \
              WHERE n.etablissement_id = $1 AND n.nuit BETWEEN $3 AND $4 AND n.retire_le IS NULL \
                AND n.pris_le IS NOT NULL AND n.fin_le IS NOT NULL",
        ),
        (
            "internat_astreinte_j",
            "Jours d'astreinte à l'internat",
            "jour",
            "internat_astreinte",
            0,
            "SELECT t.id AS source, s.id AS salarie, ((LEAST(t.au, $4) - GREATEST(t.du, $3)) + 1)::BIGINT * 1000 AS q \
               FROM ent_internat_astreinte t \
               JOIN ent_personne p ON p.etablissement_id = t.etablissement_id AND p.user_id = t.user_id \
               JOIN ent_agent a ON a.etablissement_id = p.etablissement_id AND a.personne_id = p.id \
               JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.agent_id = a.id AND s.employeur_id = $2 \
              WHERE t.etablissement_id = $1 AND t.retire_le IS NULL AND t.du <= $4 AND t.au >= $3",
        ),
        (
            "tpt_jours",
            "Jours en temps partiel thérapeutique",
            "jour",
            "tpt",
            0,
            "SELECT t.id AS source, s.id AS salarie, ((LEAST(t.au, $4) - GREATEST(t.du, $3)) + 1)::BIGINT * 1000 AS q \
               FROM ent_rh_tpt t \
               JOIN ent_rh_salarie s ON s.etablissement_id = t.etablissement_id AND s.id = t.salarie_id AND s.employeur_id = $2 \
              WHERE t.etablissement_id = $1 AND t.du <= $4 AND t.au >= $3",
        ),
    ];
    let (mut creees, mut annulees) = (0u32, 0u32);
    for (code, libelle, unite, type_source, version_fixe, faits) in sources {
        let version = if version_fixe > 0 {
            version_fixe
        } else {
            version
        };
        let l: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(faits)
            .bind(etab)
            .bind(employeur)
            .bind(mois)
            .bind(fin)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        let presentes: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        annulees += sqlx::query(
            "UPDATE ent_rh_variable SET etat = 'annulee', motif = 'fait retiré', modifie_le = $5 \
              WHERE etablissement_id = $1 AND periode_id = $2 AND source_type = $3 AND etat <> 'annulee' \
                AND NOT (source_id = ANY($4))",
        )
        .bind(etab)
        .bind(periode)
        .bind(type_source)
        .bind(&presentes)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?
        .rows_affected() as u32;
        if l.is_empty() {
            continue;
        }
        sqlx::query(
            "INSERT INTO ent_rh_rubrique (id, etablissement_id, code, libelle, origine, unite) \
             VALUES (gen_random_uuid(), $1, $2, $3, 'heure', $4) ON CONFLICT (etablissement_id, code) DO NOTHING",
        )
        .bind(etab)
        .bind(code)
        .bind(libelle)
        .bind(unite)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        for (source, salarie, quantite) in l {
            if quantite <= 0 {
                continue;
            }
            creees += sqlx::query(
                "INSERT INTO ent_rh_variable (id, etablissement_id, periode_id, salarie_id, rubrique_id, quantite, mois_fait, \
                        source_type, source_id, source_version, cree_par_user_id, cree_le, modifie_le) \
                 SELECT $1, $2, $3, $4, r.id, $5, $6, $7, $8, $9, $10, $11, $11 FROM ent_rh_rubrique r \
                  WHERE r.etablissement_id = $2 AND r.code = $12 ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(periode)
            .bind(salarie)
            .bind(quantite)
            .bind(mois)
            .bind(type_source)
            .bind(source)
            .bind(version)
            .bind(actor)
            .bind(maintenant)
            .bind(code)
            .execute(&mut *conn)
            .await
            .map_err(db)?
            .rows_affected() as u32;
        }
    }
    Ok((creees, annulees))
}

fn texte<'a>(
    t: &'a str,
    min: usize,
    max: usize,
    message: &'static str,
) -> Result<&'a str, EntDbError> {
    let t = t.trim();
    if (min..=max).contains(&t.chars().count()) && !t.chars().any(char::is_control) {
        Ok(t)
    } else {
        Err(refus(message))
    }
}

/// Le salarié existe et n'est pas l'acteur (R-RH41).
async fn salarie_d_autrui(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    salarie: Uuid,
) -> Result<(), EntDbError> {
    let ok: Option<bool> = sqlx::query_scalar(
        "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if ok.is_none() {
        return Err(introuvable());
    }
    if crate::paie_rh3b::est_soi_meme(conn, etab, salarie, actor).await? {
        return Err(EntDbError::Forbidden);
    }
    Ok(())
}

impl PgEnt {
    /// Salariés pour les formulaires (`rh.dossier.lire`) : matricule et nom.
    pub async fn rh_garanties_salaries_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PersonneChoixDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT s.id, s.matricule || ' — ' || btrim(coalesce(p.prenom, '') || ' ' || p.nom) \
               FROM ent_rh_salarie s \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 ORDER BY 2 LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, libelle)| PersonneChoixDto { id, libelle })
            .collect())
    }

    /// Comptes du personnel, pour désigner un délégataire (`rh.dossier.gerer`).
    pub async fn rh_garanties_comptes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PersonneChoixDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT p.user_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom) FROM ent_agent a \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE a.etablissement_id = $1 AND p.user_id IS NOT NULL ORDER BY 2 LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, libelle)| PersonneChoixDto { id, libelle })
            .collect())
    }

    pub async fn rh_reglage_garanties_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglageGarantiesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = reglage_garanties(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn rh_definir_reglage_garanties_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ReglageGarantiesDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_garantie_reglage (etablissement_id, delegation_toujours_exigee, arrete_exige_dpae, \
                    modifie_par_user_id, modifie_le) VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (etablissement_id) DO UPDATE SET delegation_toujours_exigee = $2, arrete_exige_dpae = $3, \
                    modifie_par_user_id = $4, modifie_le = $5",
        )
        .bind(etab)
        .bind(s.delegation_toujours_exigee)
        .bind(s.arrete_exige_dpae)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "reglage_garanties_defini",
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rh_delegations_pouvoir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DelegationPouvoirDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, NaiveDate, NaiveDate, String, bool)> = sqlx::query_as(
            "SELECT d.id, COALESCE((SELECT btrim(coalesce(p.prenom, '') || ' ' || p.nom) FROM ent_personne p \
                        WHERE p.etablissement_id = d.etablissement_id AND p.user_id = d.delegataire_user_id LIMIT 1), 'compte'), \
                    d.objet, d.du, d.au, d.piece_ref, d.revoque_le IS NOT NULL \
               FROM ent_rh_delegation_pouvoir d WHERE d.etablissement_id = $1 ORDER BY d.au DESC, d.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, delegataire, objet, du, au, piece_ref, revoquee)| DelegationPouvoirDto {
                    id,
                    delegataire,
                    objet,
                    du,
                    au,
                    piece_ref,
                    revoquee,
                },
            )
            .collect())
    }

    /// Enregistre une délégation (`rh.parametrer`) ; jamais à soi-même.
    pub async fn rh_enregistrer_delegation_pouvoir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &EnregistrerDelegationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        if !matches!(s.objet.as_str(), "contrats" | "ruptures" | "tous") {
            return Err(refus("objet de la délégation inconnu"));
        }
        if s.au < s.du || (s.au - s.du).num_days() > 366 * 6 {
            return Err(refus(
                "dates de la délégation incohérentes (six ans au plus)",
            ));
        }
        let piece = texte(
            &s.piece_ref,
            3,
            160,
            "référence de la pièce : 3 à 160 caractères",
        )?;
        if s.delegataire_user_id == actor {
            return Err(refus("on ne se délègue pas un pouvoir à soi-même"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2)",
        )
        .bind(etab)
        .bind(s.delegataire_user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_delegation_pouvoir (id, etablissement_id, delegataire_user_id, objet, du, au, piece_ref, \
                    enregistre_par_user_id, enregistre_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.delegataire_user_id)
        .bind(&s.objet)
        .bind(s.du)
        .bind(s.au)
        .bind(piece)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "delegation_pouvoir_enregistree",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn rh_revoquer_delegation_pouvoir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_rh_delegation_pouvoir SET revoque_le = $3 WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "delegation_pouvoir_revoquee",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rh_cles_securite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CleSecuriteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT k.id, s.matricule, k.numero, k.remise_le, k.rendue_le FROM ent_rh_cle_securite k \
               JOIN ent_rh_salarie s ON s.etablissement_id = k.etablissement_id AND s.id = k.salarie_id \
              WHERE k.etablissement_id = $1 ORDER BY (k.rendue_le IS NOT NULL), k.remise_le DESC, k.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, matricule, numero, remise_le, rendue_le)| CleSecuriteDto {
                    id,
                    matricule,
                    numero,
                    remise_le,
                    rendue_le,
                },
            )
            .collect())
    }

    pub async fn rh_remettre_cle_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &RemettreCleBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let numero = texte(&s.numero, 3, 40, "numéro de la clé : 3 à 40 caractères")?;
        if s.remise_le > maintenant.date_naive() {
            return Err(refus("la date de remise n'est pas future"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        salarie_d_autrui(&mut tx, etab, actor, s.salarie_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_cle_securite (id, etablissement_id, salarie_id, numero, remise_le, remise_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(numero)
        .bind(s.remise_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("cette clé est déjà remise et non rendue")
            }
            e => db(e),
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "cle_securite_remise",
            Some(s.salarie_id),
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn rh_rendre_cle_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_cle_securite SET rendue_le = GREATEST($3, remise_le) \
              WHERE etablissement_id = $1 AND id = $2 AND rendue_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant.date_naive())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "cle_securite_rendue",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Consultations de rémunérations, bulletins, NIR et IBAN d'un trimestre, par personne (`rh.rapports`, RHP-263).
    pub async fn rh_revue_consultations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: i32,
        trimestre: i32,
    ) -> Result<RevueConsultationsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRapports)
            .await?;
        let (debut, fin) = bornes_trimestre(annee, trimestre)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT COALESCE((SELECT btrim(coalesce(p.prenom, '') || ' ' || p.nom) FROM ent_personne p \
                        WHERE p.etablissement_id = j.etablissement_id AND p.user_id = j.acteur_user_id LIMIT 1), 'compte'), \
                    j.action, count(*)::BIGINT FROM ent_rh_journal j \
              WHERE j.etablissement_id = $1 AND j.le >= $2 AND j.le < $3 \
                AND j.action IN ('remuneration_lue', 'calcul_lu', 'nir_lu', 'iban_lu', 'dossier_lu', 'bulletins_archive_lue') \
              GROUP BY 1, 2 ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(debut.and_hms_opt(0, 0, 0).map(|d| d.and_utc()))
        .bind(fin.and_hms_opt(0, 0, 0).map(|d| d.and_utc()))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let att: Option<(DateTime<Utc>, Option<String>)> = sqlx::query_as(
            "SELECT attestee_le, commentaire FROM ent_rh_revue_consultations \
              WHERE etablissement_id = $1 AND annee = $2 AND trimestre = $3",
        )
        .bind(etab)
        .bind(annee)
        .bind(trimestre)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let total = lignes.iter().map(|l| l.2).sum();
        Ok(RevueConsultationsDto {
            annee,
            trimestre,
            lignes: lignes
                .into_iter()
                .map(|(acteur, action, nombre)| RevueLigneDto {
                    acteur,
                    action,
                    nombre,
                })
                .collect(),
            total,
            attestee_le: att.as_ref().map(|a| a.0),
            commentaire: att.and_then(|a| a.1),
        })
    }

    /// Atteste la revue d'un trimestre clos (une seule fois).
    pub async fn rh_attester_revue_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &AttesterRevueBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let r = self
            .rh_revue_consultations_a(etab, actor, role, s.annee, s.trimestre)
            .await?;
        let (_, fin) = bornes_trimestre(s.annee, s.trimestre)?;
        if maintenant.date_naive() < fin {
            return Err(conflit("le trimestre n'est pas terminé"));
        }
        let commentaire = match s
            .commentaire
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            Some(c) => Some(texte(c, 3, 500, "commentaire : 3 à 500 caractères")?),
            None => None,
        };
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_revue_consultations (id, etablissement_id, annee, trimestre, consultations, commentaire, \
                    attestee_par_user_id, attestee_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.annee)
        .bind(s.trimestre)
        .bind(r.total)
        .bind(commentaire)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("la revue de ce trimestre est déjà attestée")
            }
            e => db(e),
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "revue_consultations_attestee",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Salariés dont l'IBAN est celui d'un fournisseur ou d'un autre salarié (48 R-CG47). Calcule les empreintes manquantes.
    pub async fn rh_ibans_partages_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<IbanPartageDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieIbanValider)
            .await?;
        let coffre = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let manquantes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, iban_chiffre FROM ent_rh_salarie WHERE etablissement_id = $1 AND iban_chiffre IS NOT NULL \
                AND iban_empreinte IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id, scelle) in manquantes {
            let clair = coffre
                .ouvrir("ent_rh_salarie", "iban_chiffre", id, &scelle)
                .map_err(EntDbError::Domain)?;
            // Même usage que les fournisseurs (socle 48) : les empreintes se comparent.
            let e = coffre
                .empreinte("fournisseur-iban-v1", &clair)
                .map_err(EntDbError::Domain)?;
            sqlx::query("UPDATE ent_rh_salarie SET iban_empreinte = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(e)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let l: Vec<(String, String)> = sqlx::query_as(
            "SELECT s.matricule, 'fournisseur' FROM ent_rh_salarie s WHERE s.etablissement_id = $1 AND EXISTS ( \
                SELECT 1 FROM ent_cg_fournisseur_banque f WHERE f.etablissement_id = s.etablissement_id \
                   AND f.iban_empreinte = s.iban_empreinte AND f.etat IN ('en_attente', 'valide')) \
             UNION ALL \
             SELECT s.matricule, 'salarie' FROM ent_rh_salarie s WHERE s.etablissement_id = $1 AND EXISTS ( \
                SELECT 1 FROM ent_rh_salarie o WHERE o.etablissement_id = s.etablissement_id AND o.id <> s.id \
                   AND o.iban_empreinte = s.iban_empreinte AND o.agent_id <> s.agent_id) \
             ORDER BY 1, 2",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "iban_controle_fournisseurs",
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(matricule, avec)| IbanPartageDto { matricule, avec })
            .collect())
    }

    pub async fn rh_cumuls_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<CumulDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, NaiveDate, String)> = sqlx::query_as(
            "SELECT c.id, s.matricule, c.du, c.au, c.piece_ref FROM ent_rh_cumul_autorisation c \
               JOIN ent_rh_salarie s ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id \
              WHERE c.etablissement_id = $1 ORDER BY c.au, c.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, matricule, du, au, piece_ref)| CumulDto {
                id,
                matricule,
                du,
                au,
                piece_ref,
                a_renouveler: au <= jour + Duration::days(60),
            })
            .collect())
    }

    pub async fn rh_enregistrer_cumul_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &EnregistrerCumulBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        if s.au < s.du || (s.au - s.du).num_days() > 366 * 6 {
            return Err(refus("dates de l'autorisation incohérentes"));
        }
        let piece = texte(
            &s.piece_ref,
            3,
            160,
            "référence de l'autorisation : 3 à 160 caractères",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        salarie_d_autrui(&mut tx, etab, actor, s.salarie_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_cumul_autorisation (id, etablissement_id, salarie_id, du, au, piece_ref, \
                    enregistre_par_user_id, enregistre_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(s.du)
        .bind(s.au)
        .bind(piece)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "cumul_autorisation_enregistree",
            Some(s.salarie_id),
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Périodes de protection en cours ou à venir, déclarées ou déduites d'un arrêt professionnel (`rh.dossier.gerer`).
    pub async fn rh_periodes_protegees_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<PeriodeProtegeeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Option<Uuid>,
            String,
            String,
            NaiveDate,
            NaiveDate,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT p.id, s.matricule, p.motif, p.du, p.fin_protection, p.avis_juridique FROM ent_rh_periode_protegee p \
               JOIN ent_rh_salarie s ON s.etablissement_id = p.etablissement_id AND s.id = p.salarie_id \
              WHERE p.etablissement_id = $1 AND p.annulee_le IS NULL AND p.fin_protection >= $2 \
             UNION ALL \
             SELECT NULL::uuid, s.matricule, 'at_mp', a.du, a.au, NULL::text FROM ent_paie_arret a \
               JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.id = a.salarie_id \
              WHERE a.etablissement_id = $1 AND a.professionnel AND a.annule_le IS NULL AND a.au >= $2 \
             ORDER BY 5, 2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, matricule, motif, du, fin_protection, avis_juridique)| PeriodeProtegeeDto {
                    id,
                    matricule,
                    motif,
                    du,
                    fin_protection,
                    avis_juridique,
                },
            )
            .collect())
    }

    pub async fn rh_declarer_periode_protegee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DeclarerPeriodeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        if !matches!(
            s.motif.as_str(),
            "maternite" | "paternite" | "at_mp" | "mandat" | "autre"
        ) {
            return Err(refus("motif de protection inconnu"));
        }
        if s.fin_fait < s.du || (s.fin_fait - s.du).num_days() > 366 * 8 {
            return Err(refus("dates de la période incohérentes"));
        }
        let fin_protection = s
            .fin_protection
            .unwrap_or_else(|| fin_protection_de(&s.motif, s.fin_fait));
        if fin_protection < s.fin_fait {
            return Err(refus("la protection ne finit pas avant le fait"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        salarie_d_autrui(&mut tx, etab, actor, s.salarie_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_periode_protegee (id, etablissement_id, salarie_id, motif, du, fin_fait, fin_protection, \
                    declaree_par_user_id, declaree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(&s.motif)
        .bind(s.du)
        .bind(s.fin_fait)
        .bind(fin_protection)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "periode_protegee_declaree",
            Some(s.salarie_id),
            Some(id),
            Some(&s.motif),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Consigne l'avis juridique (mot de passe confirmé) : les ruptures redeviennent possibles pour cette période.
    pub async fn rh_avis_periode_protegee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &AvisJuridiqueBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhContratSigner)
            .await?;
        let avis = texte(
            &s.avis,
            10,
            500,
            "avis juridique : 10 à 500 caractères (auteur, date, conclusion)",
        )?;
        self.verifier_mot_de_passe_actuel(etab, actor, &s.mot_de_passe)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salarie: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_rh_periode_protegee SET avis_juridique = $3, avis_par_user_id = $4, avis_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL RETURNING salarie_id",
        )
        .bind(etab)
        .bind(id)
        .bind(avis)
        .bind(actor)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let salarie = salarie.ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "periode_protegee_avis",
            Some(salarie),
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rh_tpt_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<TptDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, NaiveDate, i32, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT t.id, s.matricule, t.du, t.au, t.quotite_pm, t.reprise_signalee_le FROM ent_rh_tpt t \
               JOIN ent_rh_salarie s ON s.etablissement_id = t.etablissement_id AND s.id = t.salarie_id \
              WHERE t.etablissement_id = $1 ORDER BY (t.reprise_signalee_le IS NOT NULL), t.au, t.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, matricule, du, au, quotite_pm, reprise_signalee_le)| TptDto {
                    id,
                    matricule,
                    du,
                    au,
                    quotite_pm,
                    reprise_signalee_le,
                    reprise_a_signaler: reprise_signalee_le.is_none() && au < jour,
                },
            )
            .collect())
    }

    pub async fn rh_declarer_tpt_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DeclarerTptBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        if s.au < s.du || (s.au - s.du).num_days() > 1100 {
            return Err(refus("dates du temps partiel incohérentes"));
        }
        if !(100_000..=900_000).contains(&s.quotite_pm) {
            return Err(refus("quotité de 10 à 90 %"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        salarie_d_autrui(&mut tx, etab, actor, s.salarie_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_tpt (id, etablissement_id, salarie_id, du, au, quotite_pm, declare_par_user_id, declare_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(s.du)
        .bind(s.au)
        .bind(s.quotite_pm)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "tpt_declare",
            Some(s.salarie_id),
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn rh_signaler_reprise_tpt_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_rh_tpt SET reprise_signalee_le = $3 WHERE etablissement_id = $1 AND id = $2 AND reprise_signalee_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(maintenant.date_naive())
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "tpt_reprise_signalee",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

fn bornes_trimestre(annee: i32, trimestre: i32) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    if !(2020..=2200).contains(&annee) || !(1..=4).contains(&trimestre) {
        return Err(refus("trimestre inconnu"));
    }
    let mois = u32::try_from((trimestre - 1) * 3 + 1).map_err(|_| refus("trimestre inconnu"))?;
    let debut =
        NaiveDate::from_ymd_opt(annee, mois, 1).ok_or_else(|| refus("trimestre inconnu"))?;
    let fin = debut
        .checked_add_months(Months::new(3))
        .ok_or_else(|| refus("trimestre inconnu"))?;
    Ok((debut, fin))
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn protection_apres_le_fait() {
        assert_eq!(
            fin_protection_de("maternite", d(2026, 1, 1)),
            d(2026, 3, 12)
        );
        assert_eq!(fin_protection_de("mandat", d(2026, 1, 31)), d(2027, 1, 31));
        assert_eq!(fin_protection_de("at_mp", d(2026, 5, 5)), d(2026, 5, 5));
    }

    #[test]
    fn trimestres() {
        assert_eq!(
            bornes_trimestre(2026, 4).ok(),
            Some((d(2026, 10, 1), d(2027, 1, 1)))
        );
        assert!(bornes_trimestre(2026, 5).is_err());
    }
}
