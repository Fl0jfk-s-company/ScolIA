//! Autorisations permanentes de sortie : ce qui vaut vraiment le jour d'un passage (année scolaire, jour de la
//! semaine, écart daté), et le travail de la vie scolaire (liste à revoir, fiche d'un élève, enregistrement).

use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure::{booleen, parametre};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::{
    niveau_depuis_classe_ou_mef, normalize_niveau, normalize_sortie_regime, AutorisationSortie,
    SortieRegleNiveau, SortieRegleRegime, UpsertAutorisationSortie,
};
use ent_types::sorties::{
    AutorisationARevoirDto, AutorisationFicheDto, EnregistrerAutorisationBody,
};
use std::collections::HashMap;
use uuid::Uuid;

/// Un accord saisi jusqu'à ce nombre de jours avant la rentrée vaut pour l'année qui s'ouvre (inscriptions d'été).
const AVANCE_RENTREE_JOURS: i64 = 92;
pub const TOUS_LES_JOURS: i16 = 127;

#[derive(Debug, Clone, Default)]
pub struct DetailSortie {
    pub jours: Option<i16>,
    pub ecart_motif: Option<String>,
    pub ecart_jusqu_au: Option<NaiveDate>,
}

/// Créneaux (matin, midi, soir) que les règles du niveau et du régime laissent à la famille.
pub fn plafond(
    niveau: Option<&SortieRegleNiveau>,
    regime: Option<&SortieRegleRegime>,
) -> [bool; 3] {
    let n = niveau.map_or([true; 3], |r| {
        let ok = !r.choix_parent_interdit;
        [
            ok && r.matin_autorise,
            ok && r.midi_autorise,
            ok && r.soir_autorise,
        ]
    });
    let g = regime.map_or([true; 3], |r| {
        let ok = !r.choix_parent_interdit;
        [
            ok && r.matin_autorise,
            ok && r.midi_autorise,
            ok && r.soir_autorise,
        ]
    });
    [n[0] && g[0], n[1] && g[1], n[2] && g[2]]
}

fn cle_classe(code: &str) -> String {
    code.trim().to_lowercase()
}

/// Accord non saisi, déduit d'un réglage de l'établissement pour ce passage.
fn ouvert(etab: Uuid, eleve: Uuid, [matin, midi, soir]: [bool; 3]) -> AutorisationSortie {
    AutorisationSortie {
        id: Uuid::nil(),
        etablissement_id: etab,
        eleve_id: eleve,
        matin,
        midi,
        soir,
        interdit_etablissement: false,
        updated_by_user_id: Uuid::nil(),
        updated_at: chrono::Utc::now(),
    }
}

/// `rentree` : début de l'année scolaire du jour, si les accords se reconfirment chaque année.
pub fn perimee(a: &AutorisationSortie, rentree: Option<NaiveDate>) -> bool {
    rentree.is_some_and(|r| a.updated_at.date_naive() < r - Duration::days(AVANCE_RENTREE_JOURS))
}

/// L'accord tel qu'il s'applique le `jour` : périmé ou hors des jours choisis, il n'ouvre rien ; un écart
/// dont la date de fin est passée retombe sur la règle. Une interdiction reste une interdiction.
pub fn effective(
    mut a: AutorisationSortie,
    detail: &DetailSortie,
    plafond: [bool; 3],
    jour: NaiveDate,
    rentree: Option<NaiveDate>,
) -> AutorisationSortie {
    let bit = 1_i16 << jour.weekday().num_days_from_monday();
    if perimee(&a, rentree) || detail.jours.unwrap_or(TOUS_LES_JOURS) & bit == 0 {
        (a.matin, a.midi, a.soir) = (false, false, false);
    } else if detail.ecart_jusqu_au.is_some_and(|fin| fin < jour) {
        a.matin &= plafond[0];
        a.midi &= plafond[1];
        a.soir &= plafond[2];
    }
    a
}

#[derive(sqlx::FromRow)]
struct LigneRevue {
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    mef: Option<String>,
    regime: Option<String>,
    matin: bool,
    midi: bool,
    soir: bool,
    updated_at: chrono::DateTime<chrono::Utc>,
    ecart_jusqu_au: Option<NaiveDate>,
}

impl PgEnt {
    async fn rentree_des_accords(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<NaiveDate>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annuelle = parametre(&mut tx, etab, "sorties.autorisation_annuelle")
            .await?
            .as_bool()
            .unwrap_or(true);
        if !annuelle {
            return Ok(None);
        }
        sqlx::query_scalar(
            "SELECT date_debut FROM ent_annee_scolaire
              WHERE etablissement_id = $1 AND date_debut <= $2 ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)
    }

    pub(crate) async fn plafond_eleve(
        &self,
        etab: Uuid,
        classe: Option<&str>,
        mef: Option<&str>,
        regime: Option<&str>,
    ) -> Result<[bool; 3], EntDbError> {
        let (niveau, regime) = self.regles_eleve(etab, classe, mef, regime).await?;
        Ok(plafond(niveau.as_ref(), regime.as_ref()))
    }

    /// Niveau rattaché à chaque classe : sert quand le nom de la classe ne le dit pas (école, CAP, BTS…).
    async fn niveaux_des_classes(&self, etab: Uuid) -> Result<HashMap<String, String>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String)> = sqlx::query_as(
            "SELECT c.code, COALESCE(n.libelle_court, n.code) FROM ent_classe c
               JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
              WHERE c.etablissement_id = $1 AND c.archivee_le IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(|(c, n)| (cle_classe(&c), n)).collect())
    }

    pub(crate) async fn regles_eleve(
        &self,
        etab: Uuid,
        classe: Option<&str>,
        mef: Option<&str>,
        regime: Option<&str>,
    ) -> Result<(Option<SortieRegleNiveau>, Option<SortieRegleRegime>), EntDbError> {
        let niveau = match niveau_depuis_classe_ou_mef(classe, mef) {
            None => match classe {
                Some(c) => self.niveaux_des_classes(etab).await?.remove(&cle_classe(c)),
                None => None,
            },
            n => n,
        };
        let niveau = match niveau {
            Some(n) => {
                self.sorties
                    .get_regle_niveau(etab, &normalize_niveau(&n))
                    .await?
            }
            None => None,
        };
        let regime = match regime {
            Some(r) => {
                self.sorties
                    .get_regle_regime(etab, &normalize_sortie_regime(r))
                    .await?
            }
            None => None,
        };
        Ok((niveau, regime))
    }

    /// Réglage « un élève majeur sort librement » (éteint par défaut). Une interdiction posée par
    /// l'établissement l'emporte toujours : sur l'élève, ou sur son niveau ou son régime (« aucune sortie »).
    async fn majeur_sort_librement(
        &self,
        etab: Uuid,
        eleve: &domain_eleve::Eleve,
        accord: Option<&AutorisationSortie>,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        if accord.is_some_and(|a| a.interdit_etablissement) {
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let libre = booleen(&mut tx, etab, "sorties.majeur_libre").await?;
        drop(tx);
        if !libre || !self.eleve_est_majeur(etab, eleve.id, jour).await? {
            return Ok(false);
        }
        let (niveau, regime) = self
            .regles_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        Ok(!niveau.is_some_and(|r| r.choix_parent_interdit)
            && !regime.is_some_and(|r| r.choix_parent_interdit))
    }

    /// Réglage « sans réponse de la famille, la règle s'applique » (éteint par défaut : le portail refuse).
    /// Sans aucune règle pour le niveau ni le régime de l'élève, rien ne s'ouvre.
    async fn accord_par_la_regle(
        &self,
        etab: Uuid,
        eleve: &domain_eleve::Eleve,
    ) -> Result<Option<AutorisationSortie>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let suivie = booleen(&mut tx, etab, "sorties.sans_choix_suit_regle").await?;
        drop(tx);
        if !suivie {
            return Ok(None);
        }
        let (niveau, regime) = self
            .regles_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        if niveau.is_none() && regime.is_none() {
            return Ok(None);
        }
        Ok(Some(ouvert(
            etab,
            eleve.id,
            plafond(niveau.as_ref(), regime.as_ref()),
        )))
    }

    async fn detail_sortie(&self, etab: Uuid, eleve: Uuid) -> Result<DetailSortie, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(i16, Option<String>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT jours, ecart_motif, ecart_jusqu_au FROM ent_sortie_autorisation_detail
              WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map_or_else(
            DetailSortie::default,
            |(jours, ecart_motif, ecart_jusqu_au)| DetailSortie {
                jours: Some(jours),
                ecart_motif,
                ecart_jusqu_au,
            },
        ))
    }

    /// L'accord permanent qui vaut pour un passage au portail ce jour-là.
    pub(crate) async fn autorisation_du_jour(
        &self,
        etab: Uuid,
        eleve: &domain_eleve::Eleve,
        accord: Option<AutorisationSortie>,
        jour: NaiveDate,
    ) -> Result<Option<AutorisationSortie>, EntDbError> {
        if self
            .majeur_sort_librement(etab, eleve, accord.as_ref(), jour)
            .await?
        {
            return Ok(Some(ouvert(etab, eleve.id, [true; 3])));
        }
        let Some(a) = accord else {
            return self.accord_par_la_regle(etab, eleve).await;
        };
        let detail = self.detail_sortie(etab, eleve.id).await?;
        let plafond = self
            .plafond_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        let rentree = self.rentree_des_accords(etab, jour).await?;
        Ok(Some(effective(a, &detail, plafond, jour, rentree)))
    }

    /// L'accord tel que la famille et l'élève le lisent : périmé ou écart terminé, il dit la même chose que
    /// le portail. Les jours retenus sont donnés à part (`precisions_accord`).
    pub(crate) async fn accord_affiche(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        accord: Option<AutorisationSortie>,
    ) -> Result<Option<AutorisationSortie>, EntDbError> {
        let Some(eleve) = self.eleves.get(etab, eleve_id).await? else {
            return Ok(accord);
        };
        let jour = self.aujourdhui_etablissement(etab).await?;
        if self
            .majeur_sort_librement(etab, &eleve, accord.as_ref(), jour)
            .await?
        {
            return Ok(Some(ouvert(etab, eleve_id, [true; 3])));
        }
        let Some(a) = accord else {
            return self.accord_par_la_regle(etab, &eleve).await;
        };
        let mut detail = self.detail_sortie(etab, eleve_id).await?;
        detail.jours = None;
        let plafond = self
            .plafond_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        let rentree = self.rentree_des_accords(etab, jour).await?;
        Ok(Some(effective(a, &detail, plafond, jour, rentree)))
    }

    /// (à reconfirmer pour l'année, jours retenus). À appeler après le contrôle d'accès au récapitulatif.
    pub async fn precisions_accord(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
    ) -> Result<(bool, i16), EntDbError> {
        let a = self.sorties.get_autorisation(etab, eleve_id).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let rentree = self.rentree_des_accords(etab, jour).await?;
        if let Some(eleve) = self.eleves.get(etab, eleve_id).await? {
            if self
                .majeur_sort_librement(etab, &eleve, a.as_ref(), jour)
                .await?
            {
                return Ok((false, TOUS_LES_JOURS));
            }
        }
        let detail = self.detail_sortie(etab, eleve_id).await?;
        Ok((
            a.as_ref().is_some_and(|a| perimee(a, rentree)),
            detail.jours.unwrap_or(TOUS_LES_JOURS),
        ))
    }

    /// La famille redonne son accord : un écart posé par la vie scolaire ne lui survit pas.
    pub(crate) async fn oublier_ecart_sortie(
        &self,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_sortie_autorisation_detail SET ecart_motif = NULL, ecart_jusqu_au = NULL
              WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Accords à revoir : d'une autre année, au-delà de la règle du niveau ou du régime actuels (changement
    /// de classe, saisie du secrétariat), ou dont l'écart est arrivé à sa fin.
    pub async fn autorisations_a_revoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AutorisationARevoirDto>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let rentree = self.rentree_des_accords(etab, jour).await?;
        let niveaux = self.sorties.list_regles_niveau(etab).await?;
        let regimes = self.sorties.list_regles_regime(etab).await?;
        let classes = self.niveaux_des_classes(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<LigneRevue> = sqlx::query_as(
            "SELECT a.eleve_id, e.nom, e.prenom, e.classe, e.mef, e.regime, a.matin, a.midi, a.soir,
                    a.updated_at, d.ecart_jusqu_au
               FROM ent_sortie_autorisation a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
               LEFT JOIN ent_sortie_autorisation_detail d
                 ON d.etablissement_id = a.etablissement_id AND d.eleve_id = a.eleve_id
              WHERE a.etablissement_id = $1 AND NOT a.interdit_etablissement
              ORDER BY e.classe, e.nom, e.prenom LIMIT 5000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let mut out = Vec::new();
        for l in lignes.into_iter().filter(|l| !caches.contains(&l.eleve_id)) {
            let niveau = niveau_depuis_classe_ou_mef(l.classe.as_deref(), l.mef.as_deref())
                .or_else(|| {
                    l.classe
                        .as_deref()
                        .and_then(|c| classes.get(&cle_classe(c)).cloned())
                })
                .map(|n| normalize_niveau(&n));
            let regime = l.regime.as_deref().map(normalize_sortie_regime);
            let p = plafond(
                niveaux.iter().find(|r| Some(&r.niveau) == niveau.as_ref()),
                regimes
                    .iter()
                    .find(|r| Some(r.regime.as_str()) == regime.as_deref()),
            );
            let au_dela = (l.matin && !p[0]) || (l.midi && !p[1]) || (l.soir && !p[2]);
            let ancienne = rentree.is_some_and(|r| {
                l.updated_at.date_naive() < r - Duration::days(AVANCE_RENTREE_JOURS)
            });
            let raison = if ancienne {
                "annee"
            } else if l.ecart_jusqu_au.is_some_and(|f| f < jour) && au_dela {
                "ecart_termine"
            } else if au_dela && l.ecart_jusqu_au.is_none() {
                "regle"
            } else {
                continue;
            };
            out.push(AutorisationARevoirDto {
                eleve_id: l.eleve_id,
                eleve_nom: format!("{} {}", l.prenom, l.nom).trim().to_string(),
                classe: l.classe,
                raison: raison.to_string(),
                matin: l.matin,
                midi: l.midi,
                soir: l.soir,
                permis_matin: p[0],
                permis_midi: p[1],
                permis_soir: p[2],
            });
        }
        Ok(out)
    }

    pub async fn autorisation_fiche_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<AutorisationFicheDto, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        let eleve = self
            .eleves
            .get(etab, eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        let a = self.sorties.get_autorisation(etab, eleve_id).await?;
        let detail = self.detail_sortie(etab, eleve_id).await?;
        let p = self
            .plafond_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let rentree = self.rentree_des_accords(etab, jour).await?;
        Ok(AutorisationFicheDto {
            eleve_id,
            saisie: a.is_some(),
            matin: a.as_ref().is_some_and(|a| a.matin),
            midi: a.as_ref().is_some_and(|a| a.midi),
            soir: a.as_ref().is_some_and(|a| a.soir),
            interdit: a.as_ref().is_some_and(|a| a.interdit_etablissement),
            a_reconfirmer: a.as_ref().is_some_and(|a| perimee(a, rentree)),
            jours: detail.jours.unwrap_or(TOUS_LES_JOURS),
            ecart_motif: detail.ecart_motif,
            ecart_jusqu_au: detail.ecart_jusqu_au,
            permis_matin: p[0],
            permis_midi: p[1],
            permis_soir: p[2],
        })
    }

    /// Saisie de la vie scolaire (fiche papier, correction). Au-delà de la règle, c'est permis mais avec une
    /// raison et une date de fin.
    pub async fn enregistrer_autorisation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        b: EnregistrerAutorisationBody,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let eleve = self
            .eleves
            .get(etab, eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        if !(0..=TOUS_LES_JOURS).contains(&b.jours) {
            return Err(EntDbError::SaisieInvalide("jours de la semaine inconnus"));
        }
        let p = self
            .plafond_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        let ecart = !b.interdit && ((b.matin && !p[0]) || (b.midi && !p[1]) || (b.soir && !p[2]));
        let motif = b
            .ecart_motif
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        let (motif, fin) = if ecart {
            let jour = self.aujourdhui_etablissement(etab).await?;
            match (motif, b.ecart_jusqu_au) {
                (Some(m), Some(f))
                    if m.chars().count() <= 200 && f >= jour && f <= jour + Duration::days(366) =>
                {
                    (Some(m), Some(f))
                }
                _ => return Err(EntDbError::SaisieInvalide(
                    "au-delà de la règle : indiquez la raison et une date de fin (un an au plus)",
                )),
            }
        } else {
            (None, None)
        };
        // Le détail d'abord : une panne ne laisse jamais un accord élargi sans sa date de fin.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sortie_autorisation_detail
                (etablissement_id, eleve_id, jours, ecart_motif, ecart_jusqu_au, maj_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET jours = EXCLUDED.jours,
                ecart_motif = EXCLUDED.ecart_motif, ecart_jusqu_au = EXCLUDED.ecart_jusqu_au,
                maj_par_user_id = EXCLUDED.maj_par_user_id, maj_le = now()",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(b.jours)
        .bind(motif)
        .bind(fin)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.upsert_autorisation_sortie_for_actor(
            role,
            UpsertAutorisationSortie {
                etablissement_id: etab,
                eleve_id,
                matin: b.matin,
                midi: b.midi,
                soir: b.soir,
                interdit_etablissement: b.interdit,
                actor_user_id: acteur,
            },
        )
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accord(jour_saisie: &str) -> AutorisationSortie {
        AutorisationSortie {
            id: Uuid::nil(),
            etablissement_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            matin: true,
            midi: true,
            soir: true,
            interdit_etablissement: false,
            updated_by_user_id: Uuid::nil(),
            updated_at: format!("{jour_saisie}T10:00:00Z").parse().unwrap(),
        }
    }

    #[test]
    fn annee_jour_et_ecart_bornent_l_accord() {
        let j = |s: &str| s.parse::<NaiveDate>().unwrap();
        let creneaux = |a: AutorisationSortie| (a.matin, a.midi, a.soir);
        let rentree = Some(j("2026-09-01"));
        let tous = DetailSortie::default();
        let libre = [true; 3];
        // Saisie d'été : vaut pour l'année qui s'ouvre. Saisie de l'an dernier : à reconfirmer.
        let ete = effective(accord("2026-07-02"), &tous, libre, j("2026-09-02"), rentree);
        assert_eq!(creneaux(ete), (true, true, true));
        let vieux = effective(accord("2025-09-05"), &tous, libre, j("2026-09-02"), rentree);
        assert_eq!(creneaux(vieux), (false, false, false));
        // « Le mercredi seulement » (2026-09-02 est un mercredi).
        let mercredi = DetailSortie {
            jours: Some(4),
            ..Default::default()
        };
        let a = effective(
            accord("2026-09-01"),
            &mercredi,
            libre,
            j("2026-09-02"),
            rentree,
        );
        assert_eq!(creneaux(a), (true, true, true));
        let a = effective(
            accord("2026-09-01"),
            &mercredi,
            libre,
            j("2026-09-03"),
            rentree,
        );
        assert_eq!(creneaux(a), (false, false, false));
        // Écart terminé : retour à la règle.
        let ecart = DetailSortie {
            jours: None,
            ecart_motif: Some("kiné".into()),
            ecart_jusqu_au: Some(j("2026-09-10")),
        };
        let sans_midi = [true, false, true];
        let pendant = effective(
            accord("2026-09-01"),
            &ecart,
            sans_midi,
            j("2026-09-10"),
            rentree,
        );
        assert_eq!(creneaux(pendant), (true, true, true));
        let apres = effective(
            accord("2026-09-01"),
            &ecart,
            sans_midi,
            j("2026-09-11"),
            rentree,
        );
        assert_eq!(creneaux(apres), (true, false, true));
    }
}
