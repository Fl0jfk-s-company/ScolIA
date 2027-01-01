//! Socle 14, AS3 : **sortie anticipée calculée** (§10.6, CAS-03, CAS-04, CAS-17). Quand les derniers cours du jour d'un
//! élève sont annulés ou non assurés, il peut partir à la fin de son dernier cours maintenu, à trois conditions : la
//! famille a autorisé la sortie en fin de journée, aucune interdiction ni restriction ne court, et l'annulation a été
//! saisie assez tôt (réglage `sorties.delai_anticipee_minutes`). Rien n'est demandé : c'est un calcul, sur les séances
//! de l'emploi du temps. La famille est prévenue une fois.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::sorties_suivi::{aviser_sortie, restriction_du_jour};
use crate::tenant_tx::TenantTx;

pub use ent_types::sorties_portail::SortieAnticipeeDto;

#[derive(sqlx::FromRow)]
struct Jour {
    eleve_id: Uuid,
    eleve_nom: String,
    fin_prevue: NaiveTime,
    fin_maintenue: Option<NaiveTime>,
    annonce_le: Option<NaiveDateTime>,
    soir: bool,
    interdit: bool,
}

impl PgEnt {
    /// Élèves dont la journée finit plus tôt que prévu (un seul si `eleve`), avec ce que chacun a le droit de faire.
    async fn sorties_anticipees_calculer(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        jour: NaiveDate,
        eleve: Option<Uuid>,
    ) -> Result<Vec<SortieAnticipeeDto>, EntDbError> {
        let delai: i64 =
            crate::structure_etab::structure::entier(tx, etab, "sorties.delai_anticipee_minutes")
                .await?;
        let lignes: Vec<Jour> = sqlx::query_as(
            "WITH s AS (
                SELECT p.eleve_id, x.id, x.heure_fin,
                       x.etat IN ('prevue', 'modifiee', 'ajoutee', 'neutralisee') AS maintenue
                  FROM ent_edt_seance x
                  CROSS JOIN LATERAL ent_public_cours_jour(x.etablissement_id, x.jour, x.cours_id) p
                 WHERE x.etablissement_id = $1 AND x.jour = $2 AND x.cours_id IS NOT NULL AND x.statut <> 'retiree'
                   AND x.etat <> 'deplacee' AND ($3::uuid IS NULL OR p.eleve_id = $3)
             )
             SELECT s.eleve_id, trim(e.nom || ' ' || e.prenom) AS eleve_nom,
                    max(s.heure_fin) AS fin_prevue,
                    max(s.heure_fin) FILTER (WHERE s.maintenue) AS fin_maintenue,
                    (SELECT max(m.cree_le) AT TIME ZONE ent_internat_fuseau($1) FROM ent_edt_modification m
                      WHERE m.etablissement_id = $1 AND m.levee_le IS NULL
                        AND m.seance_id = ANY(array_agg(s.id) FILTER (WHERE NOT s.maintenue))) AS annonce_le,
                    coalesce(a.soir, false) AS soir, coalesce(a.interdit_etablissement, false) AS interdit
               FROM s
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = s.eleve_id
               LEFT JOIN ent_sortie_autorisation a ON a.etablissement_id = $1 AND a.eleve_id = s.eleve_id
              GROUP BY s.eleve_id, e.nom, e.prenom, a.soir, a.interdit_etablissement
             HAVING max(s.heure_fin) FILTER (WHERE s.maintenue) IS NULL
                 OR max(s.heure_fin) FILTER (WHERE s.maintenue) < max(s.heure_fin)
              ORDER BY e.nom, e.prenom LIMIT 2000",
        )
        .bind(etab)
        .bind(jour)
        .bind(eleve)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(lignes.len());
        for l in lignes {
            // Tous les cours sautent : ce n'est pas une sortie anticipée (l'élève n'est pas là, ou reste en permanence).
            let Some(fin) = l.fin_maintenue else { continue };
            let restreint = restriction_du_jour(tx, etab, l.eleve_id, jour)
                .await?
                .is_some();
            let tardif = l
                .annonce_le
                .is_none_or(|a| a > jour.and_time(fin) - Duration::minutes(delai));
            let motif = if l.interdit || restreint {
                "Une interdiction ou une restriction de sortie court : reste jusqu'à l'heure prévue."
            } else if !l.soir {
                "La sortie en fin de journée n'est pas autorisée : reste jusqu'à l'heure prévue."
            } else if tardif {
                "Annulation trop tardive pour prévenir la famille : reste jusqu'à l'heure prévue."
            } else {
                "Derniers cours annulés."
            };
            let autorisee = !(l.interdit || restreint || !l.soir || tardif);
            out.push(SortieAnticipeeDto {
                eleve_id: l.eleve_id,
                eleve_label: l.eleve_nom,
                fin_prevue: l.fin_prevue,
                fin_maintenue: fin,
                peut_sortir_a: autorisee.then_some(fin),
                motif: motif.to_string(),
            });
        }
        Ok(out)
    }

    /// La sortie anticipée d'aujourd'hui pour un élève (`None` si sa journée finit à l'heure). Accès : celui du choix de
    /// sortie (famille qui agit pour l'élève, l'élève lui-même, personnel des sorties).
    pub async fn sortie_anticipee_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<SortieAnticipeeDto>, EntDbError> {
        // Le droit est celui de la lecture du choix : mêmes personnes, mêmes refus.
        self.choix_sortie_a(etab, actor, role, eleve_id).await?;
        let jour = self.horloge_sortie(etab).await?.0;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .sorties_anticipees_calculer(&mut tx, etab, jour, Some(eleve_id))
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().next())
    }

    /// Les journées écourtées du jour, pour la loge et la vie scolaire.
    pub async fn sorties_anticipees_du_jour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<SortieAnticipeeDto>, EntDbError> {
        if !Self::role_can_controle_sortie(role) && !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.horloge_sortie(etab).await?.0;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut l = self
            .sorties_anticipees_calculer(&mut tx, etab, jour, None)
            .await?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.eleve_id).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        l.retain(|x| !caches.contains(&x.eleve_id));
        Ok(l)
    }

    #[cfg(all(test, feature = "labo"))]
    pub(crate) async fn sorties_anticipees_du_jour_essai(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<SortieAnticipeeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .sorties_anticipees_calculer(&mut tx, etab, jour, None)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Prévient les familles des sorties anticipées permises aujourd'hui, une fois par élève et par jour.
    pub async fn sorties_anticipees_prevenir(
        &self,
        etab: Uuid,
        local: NaiveDateTime,
    ) -> Result<usize, EntDbError> {
        let jour = local.date();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .sorties_anticipees_calculer(&mut tx, etab, jour, None)
            .await?;
        let mut n = 0;
        for s in l {
            let Some(h) = s.peut_sortir_a else { continue };
            if local.time() > h {
                continue;
            }
            let corps = format!(
                "Les derniers cours d'aujourd'hui sont annulés : sortie possible à {} au lieu de {}.",
                h.format("%H:%M"),
                s.fin_prevue.format("%H:%M")
            );
            aviser_sortie(
                &mut tx,
                etab,
                s.eleve_id,
                s.eleve_id,
                format!("sorties.anticipee:{}:{jour}", s.eleve_id),
                "Sortie anticipée possible",
                &corps,
            )
            .await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
