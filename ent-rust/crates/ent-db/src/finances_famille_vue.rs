//! Lectures de l'espace famille et des aides (socle 24, F7 et F8) : totaux par enfant, relevé informatif du parent
//! qui ne paie pas (R-F8, fermé par défaut), aides affectées qui dépassent ce qu'elles peuvent couvrir.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::finances::{ExcedentAideDto, ReleveSimplifieDto, TotalEnfantDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::finances::{db, echeances_couvertes, FactureRow, SELECT_FACTURE};
use crate::service::{EntDbError, PgEnt};

/// Totaux facturés par enfant et par catégorie sur les comptes où la personne paie (FAC-229).
pub(crate) async fn totaux_par_enfant(
    conn: &mut PgConnection,
    etab: Uuid,
    foyers: &[Uuid],
) -> Result<Vec<TotalEnfantDto>, EntDbError> {
    let lus: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT concat_ws(' ', e.prenom, e.nom), COALESCE(f.annee_scolaire, ''), COALESCE(l.categorie, 'autre'),
                sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT
           FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
           JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
          WHERE l.etablissement_id = $1 AND f.foyer_id = ANY($2) AND f.statut NOT IN ('brouillon', 'annulee')
          GROUP BY e.id, e.prenom, e.nom, 2, 3
          ORDER BY 2 DESC, 1, 3 LIMIT 200",
    )
    .bind(etab)
    .bind(foyers)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lus.into_iter().map(total).collect())
}

/// Phrase « comment payer » d'un compte.
fn comment_payer(preleve: bool, ordre: Option<&str>, iban: Option<&str>, reference: Option<&str>) -> String {
    if preleve {
        return "Prélevé automatiquement sur votre compte : n'envoyez ni chèque ni virement.".to_string();
    }
    let mut moyens = Vec::new();
    if let Some(o) = ordre.filter(|s| !s.trim().is_empty()) {
        moyens.push(format!("par chèque à l'ordre de {}", o.trim()));
    }
    if let Some(i) = iban.filter(|s| !s.trim().is_empty()) {
        moyens.push(format!("par virement sur l'IBAN {}", i.trim()));
    }
    if moyens.is_empty() {
        return "Demandez à la comptabilité comment régler.".to_string();
    }
    let rappel = reference.map_or(String::new(), |r| format!(" Référence à rappeler : {r}."));
    format!("Réglez {}.{rappel}", moyens.join(" ou "))
}

/// FAC-252 : relevé simplifié des comptes payés. Une dette gelée ou passée en perte n'y est pas réclamée.
/// Le prochain lot de prélèvements reprendra-t-il les échéances de ce foyer ?
pub(crate) async fn sera_preleve(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<bool, EntDbError> {
    let suspendu: Option<String> = sqlx::query_scalar("SELECT public.ent_pay_prelevement_suspendu($1, $2)")
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    Ok(suspendu.is_none()
        && crate::finances::mode_paiement(conn, etab, foyer).await? != "manuel"
        && crate::facturation_comptes_eleve::mandat_a_prelever(conn, etab, foyer).await?.is_ok())
}

pub(crate) async fn releves_simplifies(
    conn: &mut PgConnection,
    etab: Uuid,
    foyers: &[Uuid],
    jour: NaiveDate,
) -> Result<Vec<ReleveSimplifieDto>, EntDbError> {
    let params = crate::finances::params_tx(conn, etab).await?;
    let (coordonnees, _) = crate::documents_habillage::coordonnees_emetteur_tx(conn, etab).await?;
    let contact = coordonnees.join(" — ");
    let mut releves = Vec::new();
    for &foyer in foyers {
        let factures: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise'
              AND f.type_piece = 'facture' ORDER BY f.emise_at"
        ))
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut r = ReleveSimplifieDto {
            foyer_id: foyer,
            contact: contact.clone(),
            ..ReleveSimplifieDto::default()
        };
        let mut a_venir: BTreeMap<NaiveDate, i64> = BTreeMap::new();
        let mut reference = None;
        for f in factures {
            for (e, couvert) in echeances_couvertes(conn, etab, &f).await? {
                let du = e.montant_centimes - couvert;
                if du <= 0 || e.perdue || e.gelee {
                    continue;
                }
                reference.get_or_insert_with(|| f.numero.clone());
                r.du_centimes += du;
                if e.date_echeance < jour {
                    r.en_retard_centimes += du;
                } else {
                    *a_venir.entry(e.date_echeance).or_default() += du;
                }
            }
        }
        if let Some((date, montant)) = a_venir.into_iter().next() {
            r.prochaine_date = Some(date);
            r.prochaine_centimes = montant;
        }
        let preleve = sera_preleve(conn, etab, foyer).await?;
        r.comment_payer = comment_payer(
            preleve,
            params.crediteur_nom.as_deref(),
            params.crediteur_iban.as_deref(),
            reference.as_deref(),
        );
        releves.push(r);
    }
    Ok(releves)
}

fn total(l: (String, String, String, i64)) -> TotalEnfantDto {
    TotalEnfantDto {
        eleve: l.0,
        annee_scolaire: l.1,
        categorie: l.2,
        total_centimes: l.3,
    }
}

/// Frais des enfants mineurs dont la personne a l'autorité parentale sans rien payer pour eux : des totaux par
/// catégorie, sans montant payé, sans payeur, sans adresse, sans bourse ni réduction (R-F8, R-F38).
pub(crate) async fn releve_informatif(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    foyers_payes: &[Uuid],
    jour: NaiveDate,
) -> Result<Vec<TotalEnfantDto>, EntDbError> {
    let ouvert: bool = sqlx::query_scalar(
        "SELECT COALESCE((SELECT releve_non_payeur FROM ent_fin_seuil_emission WHERE etablissement_id = $1), false)",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !ouvert {
        return Ok(Vec::new());
    }
    let lus: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT concat_ws(' ', e.prenom, e.nom), COALESCE(f.annee_scolaire, ''), COALESCE(l.categorie, 'autre'),
                sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT
           FROM ent_eleve e
           JOIN ent_fac_ligne l ON l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
          WHERE e.etablissement_id = $1 AND f.statut NOT IN ('brouillon', 'annulee')
            AND COALESCE(l.categorie, '') NOT IN ('bourse', 'reduction')
            AND e.id IN (SELECT eleve_id FROM ent_eleve_lien
                          WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale
                            AND suspendu_le IS NULL AND (date_fin IS NULL OR date_fin >= $4))
            AND NOT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, $4)
            AND NOT EXISTS (SELECT 1 FROM ent_fac_ligne x
                              JOIN ent_fac_facture y ON y.etablissement_id = x.etablissement_id AND y.id = x.facture_id
                             WHERE x.etablissement_id = $1 AND x.eleve_id = e.id AND y.foyer_id = ANY($3))
          GROUP BY e.id, e.prenom, e.nom, 2, 3
          ORDER BY 2 DESC, 1, 3 LIMIT 200",
    )
    .bind(etab)
    .bind(user)
    .bind(foyers_payes)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lus.into_iter().map(total).collect())
}

impl PgEnt {
    /// Aides affectées de l'année qui dépassent ce qui a été déduit (FAC-137, R-F14) : à reverser à la famille.
    /// Seuls les élèves dont l'année est facturée ; le type d'aide n'est pas nommé.
    pub async fn aides_excedents_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<ExcedentAideDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let annee = crate::finances::annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
            "WITH aides AS (
                SELECT b.eleve_id, br.montant_annuel_centimes AS montant
                  FROM ent_eleve_bourse b
                  JOIN ent_fin_bourse_bareme br ON br.etablissement_id = b.etablissement_id
                       AND br.bourse_type_id = b.bourse_type_id AND br.echelon = b.echelon AND br.annee_scolaire = $2
                 WHERE b.etablissement_id = $1 AND b.status = 'acceptee' AND b.avec_procuration
                   AND NOT EXISTS (SELECT 1 FROM brs_dossier d JOIN brs_campagne c
                                     ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
                                    WHERE d.etablissement_id = b.etablissement_id AND d.eleve_id = b.eleve_id
                                      AND c.annee_scolaire = $2 AND d.statut <> 'annulee')
                UNION ALL
                SELECT d.eleve_id, d.montant_annuel_centimes
                  FROM brs_dossier d JOIN brs_campagne c
                    ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
                 WHERE d.etablissement_id = $1 AND c.annee_scolaire = $2 AND d.statut = 'accordee'
                   AND d.mode_versement = 'deduction'),
             dues AS (SELECT eleve_id, sum(montant)::BIGINT AS montant FROM aides GROUP BY eleve_id),
             deduit AS (
                SELECT l.eleve_id, -sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT AS montant
                  FROM ent_fac_ligne l
                  JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                 WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2 AND f.statut <> 'annulee'
                   AND l.categorie = 'bourse'
                 GROUP BY l.eleve_id)
             SELECT dues.eleve_id, concat_ws(' ', e.prenom, e.nom), dues.montant, COALESCE(deduit.montant, 0)
               FROM dues
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = dues.eleve_id
               LEFT JOIN deduit ON deduit.eleve_id = dues.eleve_id
              WHERE dues.montant > COALESCE(deduit.montant, 0)
                AND EXISTS (SELECT 1 FROM ent_fac_ligne x WHERE x.etablissement_id = $1 AND x.eleve_id = dues.eleve_id
                              AND x.source_cle LIKE 'annuel:' || $2 || ':%')
              ORDER BY 2 LIMIT 500",
        )
        .bind(etab)
        .bind(&annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus
            .into_iter()
            .map(|(eleve_id, eleve, accorde, deduit)| ExcedentAideDto {
                eleve_id,
                eleve,
                accorde_centimes: accorde,
                deduit_centimes: deduit,
                a_reverser_centimes: accorde - deduit,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests_releve {
    use super::comment_payer;

    #[test]
    fn comment_payer_selon_le_compte() {
        assert!(comment_payer(true, Some("OGEC"), None, Some("F-1")).starts_with("Prélevé"));
        assert_eq!(
            comment_payer(false, Some("OGEC"), Some("FR76 1234"), Some("F-1")),
            "Réglez par chèque à l'ordre de OGEC ou par virement sur l'IBAN FR76 1234. Référence à rappeler : F-1."
        );
        assert!(comment_payer(false, Some(" "), None, None).starts_with("Demandez"));
    }
}
