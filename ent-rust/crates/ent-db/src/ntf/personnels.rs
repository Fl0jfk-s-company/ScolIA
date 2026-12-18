//! Socle 8, lot N12 — les personnels comme destinataires : indisponibilité (3ᵉ étage des heures calmes), suivi d'un élève
//! (NTF-153) et indicateurs de charge (NTF-155). Réf. : `08_NOTIFICATIONS.md` §9.3, §17.14, R-N66, S-61, Q-N43.
//!
//! Toutes les fonctions s'exécutent dans la transaction de l'appelant (`TenantTx`, RLS posée). Le **droit** d'ouvrir un suivi
//! (`notifications.suivi_eleve` : mes classes, mes groupes, désignés) et celui de lire les indicateurs sont décidés par
//! l'appelant ; ce module borne la durée, l'unicité et la minimisation.
//!
//! Limites assumées : le suivi désigne des personnes à ajouter aux destinataires d'un avis d'élève (`suivis_de_l_eleve`) ; son
//! branchement à l'expédition des natures de la vie scolaire vient avec le lot N11 (bascule des émetteurs), qui relit le droit
//! de lecture de chaque nature à la remise (`reclasser`). Une suspension d'engagement sans date de fin n'est pas lue comme
//! indisponibilité (elle reporterait les avis sans terme).

use chrono::{DateTime, Duration, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

/// Durée maximale d'un suivi d'élève (S-61) : trois mois, renouvelables.
pub const SUIVI_MAX_JOURS: i64 = 93;

/// Seuil d'agrégation des indicateurs de charge : jamais un groupe de moins de trois personnes (NTF-155).
pub const CHARGE_GROUPE_MIN: i64 = 3;

/// États d'une absence d'agent qui comptent comme indisponibilité : un simple signalement n'a aucun effet (R-AP46).
pub const ETATS_ABSENCE_EFFECTIFS: [&str; 7] = [
    "declaree",
    "en_instruction",
    "validee",
    "prise_en_compte",
    "decision_employeur",
    "traitee",
    "prevue",
];

/// Une durée de suivi est valide entre 1 et 93 jours.
pub fn duree_suivi_valide(jours: i64) -> bool {
    (1..=SUIVI_MAX_JOURS).contains(&jours)
}

/// Une nature de suivi est un code de catalogue (jamais un texte saisi).
pub fn nature_suivie_valide(code: &str) -> bool {
    super::catalogue::nature(code).is_some()
}

/// Fin de l'indisponibilité d'un personnel à l'instant `maintenant` : pause choisie par l'agent (P10, jusqu'à la fin du jour
/// indiqué), absence en cours (plages non retirées si elle en a, sinon son intervalle), suspension d'engagement datée.
/// `None` : disponible, ou la personne n'est pas un agent. Les avis de sécurité ne sont jamais retenus (c'est `decider` qui ne
/// retient que U0 et U1).
pub async fn indisponible_jusqua(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    personne_id: Uuid,
    fuseau: &str,
    maintenant: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
    sqlx::query_scalar(
        "WITH ag AS (
            SELECT id, notifications_en_pause_jusqu_au AS pause FROM ent_agent
             WHERE etablissement_id = $1 AND personne_id = $2),
         fins AS (
            SELECT ((ag.pause + 1)::timestamp AT TIME ZONE $3) AS fin FROM ag
             WHERE ag.pause IS NOT NULL AND ((ag.pause + 1)::timestamp AT TIME ZONE $3) > $4
            UNION ALL
            SELECT CASE WHEN EXISTS (SELECT 1 FROM ent_absp_plage p WHERE p.etablissement_id = a.etablissement_id
                                        AND p.absence_id = a.id AND p.retiree_le IS NULL)
                        THEN (SELECT max(p.fin) FROM ent_absp_plage p
                               WHERE p.etablissement_id = a.etablissement_id AND p.absence_id = a.id
                                 AND p.retiree_le IS NULL AND p.debut <= $4 AND p.fin > $4)
                        ELSE a.fin END
              FROM ag JOIN ent_absp_absence a ON a.etablissement_id = $1 AND a.agent_id = ag.id
             WHERE a.etat = ANY($5) AND a.debut <= $4 AND a.fin > $4
            UNION ALL
            SELECT (((s.au + 1)::timestamp) AT TIME ZONE $3)
              FROM ag JOIN ent_agent_engagement e ON e.etablissement_id = $1 AND e.agent_id = ag.id
              JOIN ent_agent_engagement_suspension s ON s.etablissement_id = e.etablissement_id AND s.engagement_id = e.id
             WHERE s.levee_le IS NULL AND s.annule_le IS NULL AND s.au IS NOT NULL
               AND s.du <= ($4 AT TIME ZONE $3)::date AND s.au >= ($4 AT TIME ZONE $3)::date)
         SELECT max(fin) FROM fins WHERE fin > $4",
    )
    .bind(etablissement_id)
    .bind(personne_id)
    .bind(fuseau)
    .bind(maintenant)
    .bind(&ETATS_ABSENCE_EFFECTIFS[..])
    .fetch_one(&mut *conn)
    .await
}

#[derive(Debug)]
pub enum RefusSuivi {
    /// Durée hors de 1 à 93 jours.
    DureeInvalide,
    /// Nature absente du catalogue.
    NatureInconnue,
    /// Le personnel ou l'élève n'existe pas dans cet établissement.
    Introuvable,
    /// Un suivi est déjà en cours pour ce personnel et cet élève (le renouveler).
    DejaSuivi,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for RefusSuivi {
    fn from(e: sqlx::Error) -> Self {
        RefusSuivi::Db(e)
    }
}

/// NTF-153 : un personnel suit un élève de sa portée pour une durée bornée. `natures` vide = toutes les natures que son droit
/// de lecture autorise. Les suivis échus sont d'abord clos pour libérer l'unicité.
#[allow(clippy::too_many_arguments)]
pub async fn ouvrir_suivi(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    agent_id: Uuid,
    eleve_id: Uuid,
    natures: &[&str],
    duree_jours: i64,
    par_user_id: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, RefusSuivi> {
    creer_suivi(
        conn,
        etablissement_id,
        agent_id,
        eleve_id,
        natures,
        duree_jours,
        par_user_id,
        None,
        maintenant,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn creer_suivi(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    agent_id: Uuid,
    eleve_id: Uuid,
    natures: &[&str],
    duree_jours: i64,
    par_user_id: Option<Uuid>,
    renouvelle_de: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, RefusSuivi> {
    if !duree_suivi_valide(duree_jours) {
        return Err(RefusSuivi::DureeInvalide);
    }
    if natures.iter().any(|n| !nature_suivie_valide(n)) {
        return Err(RefusSuivi::NatureInconnue);
    }
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)
            AND EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $3)",
    )
    .bind(etablissement_id)
    .bind(agent_id)
    .bind(eleve_id)
    .fetch_one(&mut *conn)
    .await?;
    if !existe {
        return Err(RefusSuivi::Introuvable);
    }
    // Les suivis échus sont clos à leur échéance, ce qui libère l'unicité du suivi en cours.
    sqlx::query(
        "UPDATE ent_ntf_suivi_eleve SET termine_le = jusqua
          WHERE etablissement_id = $1 AND agent_id = $2 AND eleve_id = $3 AND termine_le IS NULL AND jusqua <= $4",
    )
    .bind(etablissement_id)
    .bind(agent_id)
    .bind(eleve_id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    let id = Uuid::new_v4();
    let ins = sqlx::query(
        "INSERT INTO ent_ntf_suivi_eleve (id, etablissement_id, agent_id, eleve_id, depuis, jusqua, renouvelle_de, cree_par, cree_le)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $5) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(etablissement_id)
    .bind(agent_id)
    .bind(eleve_id)
    .bind(maintenant)
    .bind(maintenant + Duration::days(duree_jours))
    .bind(renouvelle_de)
    .bind(par_user_id)
    .execute(&mut *conn)
    .await?;
    if ins.rows_affected() == 0 {
        return Err(RefusSuivi::DejaSuivi);
    }
    for n in natures {
        sqlx::query("INSERT INTO ent_ntf_suivi_nature (etablissement_id, suivi_id, nature) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
            .bind(etablissement_id)
            .bind(id)
            .bind(*n)
            .execute(&mut *conn)
            .await?;
    }
    Ok(id)
}

/// Renouvelle un suivi en cours : le précédent est clos à `maintenant`, un nouveau suivi part avec les mêmes natures.
pub async fn renouveler_suivi(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    suivi_id: Uuid,
    duree_jours: i64,
    par_user_id: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, RefusSuivi> {
    if !duree_suivi_valide(duree_jours) {
        return Err(RefusSuivi::DureeInvalide);
    }
    let s: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT agent_id, eleve_id FROM ent_ntf_suivi_eleve
          WHERE etablissement_id = $1 AND id = $2 AND termine_le IS NULL FOR UPDATE",
    )
    .bind(etablissement_id)
    .bind(suivi_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((agent_id, eleve_id)) = s else {
        return Err(RefusSuivi::Introuvable);
    };
    let natures: Vec<String> = sqlx::query_scalar(
        "SELECT nature FROM ent_ntf_suivi_nature WHERE etablissement_id = $1 AND suivi_id = $2 ORDER BY nature",
    )
    .bind(etablissement_id)
    .bind(suivi_id)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_ntf_suivi_eleve SET termine_le = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etablissement_id)
    .bind(suivi_id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    let refs: Vec<&str> = natures.iter().map(String::as_str).collect();
    creer_suivi(
        conn,
        etablissement_id,
        agent_id,
        eleve_id,
        &refs,
        duree_jours,
        par_user_id,
        Some(suivi_id),
        maintenant,
    )
    .await
}

/// Fin anticipée d'un suivi. `true` si un suivi en cours a été clos.
pub async fn terminer_suivi(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    suivi_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<bool, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE ent_ntf_suivi_eleve SET termine_le = $3 WHERE etablissement_id = $1 AND id = $2 AND termine_le IS NULL",
    )
    .bind(etablissement_id)
    .bind(suivi_id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// Les personnes (`ent_personne`) qui suivent cet élève pour cette nature à `maintenant` : suivi en cours, non échu, dont la
/// liste de natures est vide ou contient la nature. Le droit de lecture de la nature est relu par l'expéditeur (`reclasser`).
pub async fn suivis_de_l_eleve(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    nature: &str,
    maintenant: DateTime<Utc>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT ag.personne_id
           FROM ent_ntf_suivi_eleve s JOIN ent_agent ag ON ag.etablissement_id = s.etablissement_id AND ag.id = s.agent_id
          WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.termine_le IS NULL AND s.depuis <= $4 AND s.jusqua > $4
            AND (NOT EXISTS (SELECT 1 FROM ent_ntf_suivi_nature n WHERE n.etablissement_id = s.etablissement_id AND n.suivi_id = s.id)
                 OR EXISTS (SELECT 1 FROM ent_ntf_suivi_nature n WHERE n.etablissement_id = s.etablissement_id
                               AND n.suivi_id = s.id AND n.nature = $3))
          ORDER BY ag.personne_id",
    )
    .bind(etablissement_id)
    .bind(eleve_id)
    .bind(nature)
    .bind(maintenant)
    .fetch_all(&mut *conn)
    .await
}

/// Mes suivis en cours (jamais ceux des autres).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct MonSuivi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub depuis: DateTime<Utc>,
    pub jusqua: DateTime<Utc>,
}

pub async fn mes_suivis(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    personne_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Vec<MonSuivi>, sqlx::Error> {
    sqlx::query_as::<_, MonSuivi>(
        "SELECT s.id, s.eleve_id, s.depuis, s.jusqua
           FROM ent_ntf_suivi_eleve s JOIN ent_agent ag ON ag.etablissement_id = s.etablissement_id AND ag.id = s.agent_id
          WHERE s.etablissement_id = $1 AND ag.personne_id = $2 AND s.termine_le IS NULL AND s.jusqua > $3
          ORDER BY s.jusqua, s.id",
    )
    .bind(etablissement_id)
    .bind(personne_id)
    .bind(maintenant)
    .fetch_all(&mut *conn)
    .await
}

/// NTF-155 : charge de notification d'un groupe de personnels (agrégée par nature d'engagement, jamais nominative).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct ChargeGroupe {
    pub engagement_nature: String,
    pub personnes: i64,
    pub avis: i64,
    pub hors_horaires: i64,
    /// Moyenne d'avis par personne et par semaine sur la période.
    pub avis_par_personne_et_semaine: f64,
}

/// Avis reçus par les personnels sur `[du, au[`, par nature d'engagement ; un groupe de moins de [`CHARGE_GROUPE_MIN`]
/// personnes est omis (pas de lecture indirecte d'une personne). « Hors horaires » : en semaine avant 7 h 30 ou à partir de
/// 18 h 30, ou le week-end, en heure de l'établissement. Seuls les avis effectivement remis comptent.
pub async fn charge_par_groupe(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    du: DateTime<Utc>,
    au: DateTime<Utc>,
) -> Result<Vec<ChargeGroupe>, sqlx::Error> {
    sqlx::query_as::<_, ChargeGroupe>(
        "WITH p AS (SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
              ag AS (SELECT DISTINCT ON (a.id) a.id, a.personne_id, e.nature AS engagement_nature
                       FROM ent_agent a JOIN ent_agent_engagement e ON e.etablissement_id = a.etablissement_id AND e.agent_id = a.id
                      WHERE a.etablissement_id = $1 AND e.du <= ($3::timestamptz)::date AND (e.au IS NULL OR e.au >= ($2::timestamptz)::date)
                      ORDER BY a.id, e.du DESC),
              recus AS (SELECT ag.id AS agent_id, ag.engagement_nature, d.premier_remis_le,
                               (d.premier_remis_le AT TIME ZONE COALESCE((SELECT fuseau FROM p), 'Europe/Paris')) AS local
                          FROM ag JOIN ent_ntf_destinataire d ON d.etablissement_id = $1 AND d.personne_id = ag.personne_id
                         WHERE d.retenu AND d.premier_remis_le >= $2 AND d.premier_remis_le < $3)
         SELECT engagement_nature, count(DISTINCT agent_id) AS personnes, count(*) AS avis,
                count(*) FILTER (WHERE extract(isodow FROM local) >= 6 OR local::time < TIME '07:30' OR local::time >= TIME '18:30') AS hors_horaires,
                (count(*)::float8 / count(DISTINCT agent_id)::float8) / GREATEST(extract(epoch FROM ($3::timestamptz - $2::timestamptz)) / 604800.0, 1.0 / 7.0)
                  AS avis_par_personne_et_semaine
           FROM recus GROUP BY engagement_nature HAVING count(DISTINCT agent_id) >= $4
          ORDER BY engagement_nature",
    )
    .bind(etablissement_id)
    .bind(du)
    .bind(au)
    .bind(CHARGE_GROUPE_MIN)
    .fetch_all(&mut *conn)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_suivi_dure_au_plus_trois_mois() {
        assert!(!duree_suivi_valide(0) && !duree_suivi_valide(-5));
        assert!(duree_suivi_valide(1) && duree_suivi_valide(93));
        assert!(!duree_suivi_valide(94));
    }

    #[test]
    fn seules_les_natures_du_catalogue_se_suivent() {
        assert!(nature_suivie_valide(
            super::super::catalogue::ABSENCE_CONSTATEE.code
        ));
        assert!(!nature_suivie_valide("texte libre"));
    }

    #[test]
    fn un_simple_signalement_n_est_pas_une_indisponibilite() {
        assert!(!ETATS_ABSENCE_EFFECTIFS.contains(&"signalee"));
        assert!(!ETATS_ABSENCE_EFFECTIFS.contains(&"refusee"));
        assert!(!ETATS_ABSENCE_EFFECTIFS.contains(&"annulee"));
        assert!(ETATS_ABSENCE_EFFECTIFS.contains(&"validee"));
    }
}
