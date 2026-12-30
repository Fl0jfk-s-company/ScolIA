//! I12 : effectifs prévisionnels de la rentrée. Calculés à la demande ; un instantané daté permet
//! de comparer à la même date l'année suivante.

use ent_auth::Action;
use ent_types::inscriptions_effectifs::{
    EffectifsDemande, EffectifsDto, InstantaneDto, LigneEffectifs,
};
use uuid::Uuid;

use crate::inscriptions::{db, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const REQUETE: &str = "
WITH niveaux AS (
    SELECT id, code, libelle, ordre FROM ent_niveau WHERE etablissement_id = $1 AND actif
), reinsc AS (
    SELECT DISTINCT ON (d.eleve_id) d.eleve_id, d.etat, NULLIF(btrim(d.niveau_demande), '') AS niveau
      FROM ent_inscription_dossier d
      JOIN ent_inscription_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
     WHERE d.etablissement_id = $1 AND c.annee_cible = $2 AND d.nature = 'reinscription'
       AND d.eleve_id IS NOT NULL AND d.etat <> 'annule'
     ORDER BY d.eleve_id, d.updated_at DESC
), presents AS (
    SELECT n.code AS niveau, r.etat,
           COALESCE(r.niveau, (SELECT s.code FROM niveaux s WHERE s.ordre > n.ordre ORDER BY s.ordre, s.code LIMIT 1)) AS vise,
           (e.date_sortie IS NOT NULL
             OR COALESCE(r.etat IN ('non_reinscription_famille', 'non_reinscription_etablissement'), false)) AS part
      FROM ent_eleve e
      JOIN ent_classe k ON k.etablissement_id = e.etablissement_id AND k.id = e.classe_id
      JOIN niveaux n ON n.id = k.niveau_id
      LEFT JOIN reinsc r ON r.eleve_id = e.id
     WHERE e.etablissement_id = $1 AND e.status <> 'sorti'
), admis AS (
    SELECT NULLIF(btrim(d.niveau_demande), '') AS niveau, d.etat
      FROM ent_inscription_dossier d
      JOIN ent_inscription_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
     WHERE d.etablissement_id = $1 AND c.annee_cible = $2 AND d.nature <> 'reinscription'
), places AS (
    SELECT o.niveau_code AS niveau, CASE WHEN bool_and(o.capacite IS NOT NULL) THEN sum(o.capacite) END AS capacite
      FROM ent_inscription_offre o
      JOIN ent_inscription_campagne c ON c.etablissement_id = o.etablissement_id AND c.id = o.campagne_id
     WHERE o.etablissement_id = $1 AND c.annee_cible = $2 AND o.archivee_le IS NULL
     GROUP BY o.niveau_code
)
SELECT n.code, n.libelle,
       (SELECT count(*) FROM presents p WHERE p.niveau = n.code),
       (SELECT count(*) FROM presents p WHERE p.vise = n.code AND NOT p.part),
       (SELECT count(*) FROM presents p WHERE p.vise = n.code AND NOT p.part AND p.etat IN ('confirmee', 'validee')),
       (SELECT count(*) FROM presents p WHERE p.vise = n.code AND p.part),
       (SELECT count(*) FROM admis a WHERE a.niveau = n.code AND a.etat = 'admis'),
       (SELECT count(*) FROM admis a WHERE a.niveau = n.code AND a.etat IN ('confirme', 'validee')),
       (SELECT count(*) FROM admis a WHERE a.niveau = n.code AND a.etat = 'liste_attente'),
       (SELECT p.capacite FROM places p WHERE p.niveau = n.code)
  FROM niveaux n ORDER BY n.ordre, n.code";

type Brute = (
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    Option<i64>,
);

/// Confirmés comptés entiers ; les autres pondérés par les hypothèses, arrondi au plus proche.
fn prevision(l: &LigneEffectifs, reinsc: i16, desist: i16) -> i64 {
    let pondere = |n: i64, taux: i16| (n * i64::from(taux) + 50) / 100;
    l.dont_confirmes
        + pondere(l.attendus - l.dont_confirmes, reinsc)
        + l.admis_confirmes
        + pondere(l.admis_a_confirmer, 100 - desist)
}

fn annee_precedente(a: &str) -> Option<String> {
    let (d, f) = a.split_once('-')?;
    Some(format!(
        "{}-{}",
        d.parse::<i32>().ok()? - 1,
        f.parse::<i32>().ok()? - 1
    ))
}

fn verifier(d: &EffectifsDemande) -> Result<(i16, i16), EntDbError> {
    let annee_ok = d
        .annee_cible
        .split_once('-')
        .and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))
        .is_some_and(|(a, b)| d.annee_cible.len() == 9 && b == a + 1);
    if !annee_ok {
        return Err(invalide("année scolaire attendue au format 2027-2028"));
    }
    let (r, x) = (
        d.taux_reinscription.unwrap_or(100),
        d.taux_desistement.unwrap_or(0),
    );
    if !(0..=100).contains(&r) || !(0..=100).contains(&x) {
        return Err(invalide("un taux est compris entre 0 et 100"));
    }
    Ok((r, x))
}

impl PgEnt {
    /// `inscriptions.gerer` sur l'établissement (direction et secrétariat) : agrégats seulement.
    pub async fn effectifs_previsionnels_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande: &EffectifsDemande,
    ) -> Result<EffectifsDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let (reinsc, desist) = verifier(demande)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let brutes: Vec<Brute> = sqlx::query_as(REQUETE)
            .bind(etab)
            .bind(&demande.annee_cible)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = brutes
            .into_iter()
            .map(|b| {
                let mut l = LigneEffectifs {
                    niveau_code: b.0,
                    libelle: b.1,
                    actuels: b.2,
                    attendus: b.3,
                    dont_confirmes: b.4,
                    departs: b.5,
                    admis_a_confirmer: b.6,
                    admis_confirmes: b.7,
                    attente: b.8,
                    capacite: b.9,
                    prevision: 0,
                };
                l.prevision = prevision(&l, reinsc, desist);
                l
            })
            .collect();
        let avant = match annee_precedente(&demande.annee_cible) {
            Some(a) => sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>, serde_json::Value)>(
                "SELECT pris_le, lignes FROM ent_inscription_prevision_instantane
                  WHERE etablissement_id = $1 AND annee_cible = $2
                    AND pris_le <= now() - interval '1 year' + interval '7 days'
                  ORDER BY pris_le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(a)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .and_then(|(pris_le, v)| {
                serde_json::from_value(v)
                    .ok()
                    .map(|lignes| InstantaneDto { pris_le, lignes })
            }),
            None => None,
        };
        Ok(EffectifsDto {
            annee_cible: demande.annee_cible.clone(),
            taux_reinscription: reinsc,
            taux_desistement: desist,
            lignes,
            annee_precedente: avant,
        })
    }

    /// Enregistre la photographie du jour (un seul instantané par jour : le dernier remplace).
    pub async fn prendre_instantane_effectifs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande: &EffectifsDemande,
    ) -> Result<EffectifsDto, EntDbError> {
        let dto = self
            .effectifs_previsionnels_for_actor(etab, actor, role, demande)
            .await?;
        let lignes =
            serde_json::to_value(&dto.lignes).map_err(|_| invalide("instantané illisible"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_inscription_prevision_instantane
              WHERE etablissement_id = $1 AND annee_cible = $2 AND pris_le::date = now()::date",
        )
        .bind(etab)
        .bind(&dto.annee_cible)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_inscription_prevision_instantane
                (id, etablissement_id, annee_cible, taux_reinscription, taux_desistement, lignes, pris_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&dto.annee_cible)
        .bind(dto.taux_reinscription)
        .bind(dto.taux_desistement)
        .bind(lignes)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prevision_pondere_les_non_confirmes() {
        let l = LigneEffectifs {
            attendus: 100,
            dont_confirmes: 40,
            admis_a_confirmer: 10,
            admis_confirmes: 5,
            ..Default::default()
        };
        assert_eq!(prevision(&l, 100, 0), 115);
        assert_eq!(prevision(&l, 90, 20), 40 + 54 + 5 + 8);
        assert_eq!(annee_precedente("2027-2028").as_deref(), Some("2026-2027"));
    }
}
