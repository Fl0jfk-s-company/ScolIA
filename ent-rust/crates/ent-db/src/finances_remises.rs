//! Socle 24, lot F6 : remises d'ordre. Celles que les absences justifiées proposent se relisent (et se refusent, avec un
//! motif) avant émission ; une absence corrigée les recalcule (FD-21) ; une fermeture, un stage ou un voyage se saisissent
//! pour une classe ou des élèves. Et le seuil sous lequel de petites consommations attendent la pièce suivante.

use std::collections::HashMap;

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::finances::{
    PropositionRemiseDto, RefusRemiseBody, RemisePeriodeBody, RemisePeriodeDto, SeuilEmissionDto,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    annees_facturees, credit_aux_jours, db, inserer_avoirs, introuvable, invalide,
    lignes_eleve_annee, AvoirAFaire,
};
use crate::finances_auto::retirer_lignes_brouillon;
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Une remise refusée chevauche-t-elle la période ?
pub(crate) async fn remise_refusee(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<bool, EntDbError> {
    let (r,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_remise_refusee
                         WHERE etablissement_id = $1 AND eleve_id = $2 AND du <= $4 AND au >= $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(au)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r)
}

/// Les clés des lignes de remise encore en brouillon d'un élève sur une période.
async fn cles_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT l.source_cle FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.statut = 'brouillon'
            AND (l.source_cle LIKE 'absence:%' OR l.source_cle LIKE 'remise:%')
            AND l.periode_debut <= $4 AND l.periode_fin >= $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Absence refusée ou démentie par un appel (FD-21) : les remises en brouillon sont recalculées d'après ce qui reste
/// justifié ; une remise déjà émise ne se réécrit pas, la comptabilité est prévenue.
pub(crate) async fn corriger_remise_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    absence: Uuid,
    causalite: Causalite,
) -> Result<Option<(Uuid, NaiveDate)>, EntDbError> {
    let lu: Option<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT eleve_id, debut, fin FROM ent_absence WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(absence)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((eleve, debut, fin)) = lu else {
        return Ok(None);
    };
    // La suite d'absences dont elle faisait partie peut s'étendre de part et d'autre.
    let (du, au) = (debut - Duration::days(400), fin + Duration::days(400));
    let brouillons: Vec<String> = sqlx::query_scalar(
        "SELECT l.source_cle FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.statut = 'brouillon' AND l.source_cle LIKE 'absence:%'
            AND l.periode_debut <= $4 AND l.periode_fin >= $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(debut - Duration::days(21))
    .bind(fin + Duration::days(21))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for cle in &brouillons {
        retirer_lignes_brouillon(conn, etab, cle, Some(eleve), None).await?;
    }
    let restantes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_absence
          WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'justifiee' AND id <> $3 AND fin >= $4 AND debut <= $5
          ORDER BY debut",
    )
    .bind(etab)
    .bind(eleve)
    .bind(absence)
    .bind(du.max(debut - Duration::days(21)))
    .bind(au.min(fin + Duration::days(21)))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for id in restantes {
        crate::finances::facturer_absence_prolongee(conn, etab, id, None, causalite).await?;
    }
    let (emise,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fac_ligne l
                          JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                         WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.statut <> 'brouillon'
                           AND l.source_cle LIKE 'absence:%' AND l.periode_debut <= $4 AND l.periode_fin >= $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(debut)
    .bind(fin)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(emise.then_some((eleve, debut)))
}

/// Une remise déjà émise porte sur une absence corrigée : une tâche pour la comptabilité, qui décide.
pub(crate) async fn prevenir_remise_emise(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    debut: NaiveDate,
) -> Result<(), EntDbError> {
    crate::facturation_payeurs::ouvrir_tache_evenement(
        conn,
        etab,
        "compte_a_verifier",
        Some(eleve),
        None,
        None,
        debut,
        "Une remise d'ordre émise porte sur une absence corrigée depuis : à revoir.",
        None,
        None,
    )
    .await?;
    Ok(())
}

impl PgEnt {
    /// Les remises d'ordre préparées et pas encore émises (FAC-178), la plus ancienne d'abord.
    pub async fn remises_proposees_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PropositionRemiseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<(Uuid, String, NaiveDate, NaiveDate, i64)> = sqlx::query_as(
            "SELECT l.eleve_id, concat_ws(' ', e.prenom, e.nom), min(l.periode_debut), max(l.periode_fin),
                    sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT
               FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
              WHERE l.etablissement_id = $1 AND f.statut = 'brouillon'
                AND (l.source_cle LIKE 'absence:%' OR l.source_cle LIKE 'remise:%')
                AND l.periode_debut IS NOT NULL
              GROUP BY l.eleve_id, e.prenom, e.nom, split_part(l.source_cle, ':', 1), split_part(l.source_cle, ':', 2)
              ORDER BY min(l.periode_debut), 2 LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus
            .into_iter()
            .map(
                |(eleve_id, eleve, du, au, montant_centimes)| PropositionRemiseDto {
                    eleve_id,
                    eleve,
                    du,
                    au,
                    montant_centimes,
                },
            )
            .collect())
    }

    /// Refuse une remise préparée (FAC-179) : ses lignes en brouillon sont retirées et la période n'est plus proposée.
    pub async fn refuser_remise_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RefusRemiseBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = b.motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(invalide(
                "dites pourquoi la remise est refusée (3 à 300 caractères)",
            ));
        }
        if b.au < b.du {
            return Err(invalide("période : fin avant début"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let cles = cles_brouillon(&mut tx, etab, b.eleve_id, b.du, b.au).await?;
        if cles.is_empty() {
            return Err(introuvable());
        }
        for cle in &cles {
            retirer_lignes_brouillon(&mut tx, etab, cle, Some(b.eleve_id), None).await?;
        }
        sqlx::query(
            "INSERT INTO ent_fin_remise_refusee (id, etablissement_id, eleve_id, du, au, motif, refusee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.du)
        .bind(b.au)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "remise.refuser",
                "ligne",
            )
            .eleve(b.eleve_id)
            .detail(motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fermeture, stage, voyage : prépare la remise de restauration et d'internat des jours indiqués, pour les élèves
    /// d'une classe ou désignés. Rejouable : une même période ne se rend qu'une fois.
    pub async fn remise_periode_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RemisePeriodeBody,
    ) -> Result<RemisePeriodeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = b.motif.trim();
        if !(3..=80).contains(&motif.chars().count()) {
            return Err(invalide("motif obligatoire (3 à 80 caractères)"));
        }
        if b.au < b.du || (b.au - b.du).num_days() > 120 {
            return Err(invalide("période de 1 à 120 jours"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let classe = b.classe.as_deref().map(str::trim).filter(|c| !c.is_empty());
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_eleve
              WHERE etablissement_id = $1 AND fusionne_dans IS NULL
                AND (($2::text IS NOT NULL AND classe = $2 AND status = 'actif') OR id = ANY($3))",
        )
        .bind(etab)
        .bind(classe)
        .bind(&b.eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if eleves.is_empty() || eleves.len() > 500 {
            return Err(invalide(
                "choisissez une classe ou des élèves (500 au plus)",
            ));
        }
        let mut rapport = RemisePeriodeDto::default();
        for eleve in eleves {
            let mut avant = 0;
            for annee in annees_facturees(&mut tx, etab, eleve).await? {
                let lignes = lignes_eleve_annee(&mut tx, etab, eleve, &annee).await?;
                // Les jours déjà rendus sur la ligne (absence ou remise précédente) ne sont pas rendus deux fois.
                let rendus: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
                    "SELECT ligne_origine_id, periode_debut, periode_fin FROM ent_fac_ligne
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND ligne_origine_id IS NOT NULL
                        AND (source_cle LIKE 'absence:%' OR source_cle LIKE 'remise:%')
                        AND periode_debut <= $4 AND periode_fin >= $3",
                )
                .bind(etab)
                .bind(eleve)
                .bind(b.du)
                .bind(b.au)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let avoirs: Vec<AvoirAFaire> = lignes
                    .into_iter()
                    .filter(|l| {
                        let c = if l.categorie.as_deref() == Some("reduction") {
                            l.categorie_article.as_deref()
                        } else {
                            l.categorie.as_deref()
                        };
                        matches!(c, Some("restauration") | Some("internat"))
                    })
                    .map(|l| AvoirAFaire {
                        credit: {
                            let brut = credit_aux_jours(&l, b.du, b.au);
                            let deja: i64 = rendus
                                .iter()
                                .filter(|(o, _, _)| *o == l.id)
                                .map(|(_, d, f)| credit_aux_jours(&l, b.du.max(*d), b.au.min(*f)))
                                .sum();
                            if brut >= 0 {
                                (brut - deja).max(0)
                            } else {
                                (brut - deja).min(0)
                            }
                        },
                        eleve_id: Some(eleve),
                        libelle: format!(
                            "Remise du {} au {} ({motif}) — {}",
                            b.du.format("%d/%m/%Y"),
                            b.au.format("%d/%m/%Y"),
                            l.libelle
                        ),
                        source_cle: format!("remise:{}_{}:{}", b.du, b.au, l.id),
                        periode: l
                            .periode_debut
                            .zip(l.periode_fin)
                            .map(|(d, f)| (b.du.max(d), b.au.min(f)))
                            .filter(|(a, z)| a <= z),
                        origine: l,
                    })
                    .filter(|a| a.credit != 0)
                    .collect();
                let r = inserer_avoirs(
                    &mut tx,
                    etab,
                    Some(&annee),
                    motif,
                    avoirs,
                    Some(actor),
                    Causalite::default(),
                )
                .await?;
                avant += r.creees;
            }
            if avant > 0 {
                rapport.eleves += 1;
                rapport.lignes += avant;
            }
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "remise.periode",
                "ligne",
            )
            .detail(&format!(
                "{motif} : {} élève(s), {} ligne(s) du {} au {}",
                rapport.eleves, rapport.lignes, b.du, b.au
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }

    pub async fn seuil_emission_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<SeuilEmissionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let seuil_centimes = seuil_tx(&mut tx, etab).await?;
        let plafond_reductions_bps = plafond_reductions_tx(&mut tx, etab).await?;
        let releve_non_payeur: bool = sqlx::query_scalar(
            "SELECT COALESCE((SELECT releve_non_payeur FROM ent_fin_seuil_emission WHERE etablissement_id = $1), false)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(SeuilEmissionDto {
            seuil_centimes,
            plafond_reductions_bps,
            releve_non_payeur,
        })
    }

    pub async fn modifier_seuil_emission_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SeuilEmissionDto,
    ) -> Result<SeuilEmissionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        if !(0..=100_000).contains(&b.seuil_centimes) {
            return Err(invalide("seuil entre 0 et 1 000 €"));
        }
        if !(0..=10_000).contains(&b.plafond_reductions_bps) {
            return Err(invalide("plafond des réductions entre 0 et 100 %"));
        }
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "INSERT INTO ent_fin_seuil_emission
                    (etablissement_id, seuil_centimes, maj_par, plafond_reductions_bps, releve_non_payeur)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id)
             DO UPDATE SET seuil_centimes = $2, maj_le = now(), maj_par = $3, plafond_reductions_bps = $4,
                    releve_non_payeur = $5",
        )
        .bind(etab)
        .bind(b.seuil_centimes)
        .bind(actor)
        .bind(b.plafond_reductions_bps)
        .bind(b.releve_non_payeur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "emission.seuil",
                "parametres",
            )
            .montant(b.seuil_centimes),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(b.clone())
    }
}

/// Plafond du cumul des réductions (F8), en points de base ; 10000 tant que rien n'est réglé.
pub(crate) async fn plafond_reductions_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<i32, EntDbError> {
    let lu: Option<(i32,)> = sqlx::query_as(
        "SELECT plafond_reductions_bps FROM ent_fin_seuil_emission WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lu.map_or(10_000, |l| l.0))
}

async fn seuil_tx(conn: &mut PgConnection, etab: Uuid) -> Result<i64, EntDbError> {
    let lu: Option<(i64,)> = sqlx::query_as(
        "SELECT seuil_centimes FROM ent_fin_seuil_emission WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lu.map_or(0, |l| l.0))
}

/// Les pièces d'un lot faites **seulement** de consommations et sous le seuil : elles attendent la suivante.
pub(crate) async fn sous_le_seuil(
    conn: &mut PgConnection,
    etab: Uuid,
    factures: &[Uuid],
) -> Result<HashMap<Uuid, i64>, EntDbError> {
    let seuil = seuil_tx(conn, etab).await?;
    if seuil == 0 {
        return Ok(HashMap::new());
    }
    let lus: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT f.id FROM ent_fac_facture f
          WHERE f.etablissement_id = $1 AND f.id = ANY($2) AND f.total_centimes > 0 AND f.total_centimes < $3
            AND NOT EXISTS (SELECT 1 FROM ent_fac_ligne l WHERE l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
                             AND (l.source_cle IS NULL OR l.source_cle NOT LIKE 'conso:%'))",
    )
    .bind(etab)
    .bind(factures)
    .bind(seuil)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lus.into_iter().map(|(id,)| (id, seuil)).collect())
}
