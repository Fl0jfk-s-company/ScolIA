//! Socle 28, lot MS10 : suivi personnel de l'aide. Les fiches vivent dans `ent-types` ; la base ne garde que « lue » ou « vue », pour la
//! personne seule. La direction ne voit qu'un taux par profil, jamais un nom, et rien sous cinq personnes (R-MSE18).

use crate::internat_nuit::{db, refus};
use crate::portail::profil_du_role;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::{Action, Role};
use ent_types::aide::*;
use ent_types::portail_perso::{code_profil, libelle_profil, profil_de_code};
use std::collections::BTreeMap;
use uuid::Uuid;

/// En dessous, un taux désignerait quelqu'un.
const GROUPE_MIN: i64 = 5;

pub fn profil_aide(role: &str) -> &'static str {
    Role::parse(role).map_or("personnel", |r| code_profil(profil_du_role(r)))
}

impl PgEnt {
    async fn aide_lues(&self, etab: Uuid, compte: Uuid) -> Result<Vec<String>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar(
            "SELECT code FROM mes_aide_suivi WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Centre d'aide : parcours de prise en main, fiches du profil, nouveautés ; pour la direction, le taux par profil.
    pub async fn aide(&self, etab: Uuid, compte: Uuid, role: &str) -> Result<AideVue, EntDbError> {
        let profil = profil_aide(role);
        let lues = self.aide_lues(etab, compte).await?;
        let taux = if self
            .a_action_etablissement(etab, compte, role, Action::MiseEnServiceLire)
            .await?
        {
            self.aide_taux(etab).await?
        } else {
            Vec::new()
        };
        Ok(AideVue {
            profil: profil.into(),
            parcours: parcours(profil)
                .into_iter()
                .map(|f| FicheVue::de(f, &lues))
                .collect(),
            fiches: FICHES
                .iter()
                .filter(|f| f.profils.is_empty() || f.profils.contains(&profil))
                .map(|f| FicheVue::de(f, &lues))
                .collect(),
            nouveautes: nouveautes_de(profil, &lues),
            taux,
        })
    }

    /// Fiches proches d'une question ; à défaut de question, celles d'un écran.
    pub async fn aide_chercher(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
        question: &str,
        ecran: &str,
    ) -> Result<Vec<FicheVue>, EntDbError> {
        let profil = profil_aide(role);
        let trouvees = if question.trim().is_empty() {
            fiches_de_l_ecran(ecran, profil)
        } else {
            chercher(&question.chars().take(200).collect::<String>(), profil)
        };
        let lues = self.aide_lues(etab, compte).await?;
        Ok(trouvees
            .into_iter()
            .map(|f| FicheVue::de(f, &lues))
            .collect())
    }

    pub async fn aide_marquer(
        &self,
        etab: Uuid,
        compte: Uuid,
        b: &MarquerAide,
    ) -> Result<(), EntDbError> {
        if !code_marquable(&b.code) {
            return Err(refus("fiche inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if b.fait {
            "INSERT INTO mes_aide_suivi (etablissement_id, user_id, code) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM mes_aide_suivi WHERE etablissement_id = $1 AND user_id = $2 AND code = $3"
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(compte)
            .bind(&b.code)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn aide_taux(&self, etab: Uuid) -> Result<Vec<TauxAide>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Codes lus par personne, sans nom : le calcul se fait ici, seul le taux sort.
        let l: Vec<(String, Vec<String>)> = sqlx::query_as(
            "SELECT m.role, coalesce(array_agg(s.code) FILTER (WHERE s.code IS NOT NULL), '{}')
               FROM ent_membership m LEFT JOIN mes_aide_suivi s ON s.etablissement_id = m.etablissement_id AND s.user_id = m.user_id
              WHERE m.etablissement_id = $1 AND m.etat = 'ouvert' GROUP BY m.user_id, m.role",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut par: BTreeMap<&'static str, (i64, i64)> = BTreeMap::new();
        for (role, codes) in l {
            let profil = profil_aide(&role);
            let voulu = parcours(profil);
            let lues = voulu
                .iter()
                .filter(|f| codes.iter().any(|c| c == f.code))
                .count();
            let x = par.entry(profil).or_default();
            x.0 += 1;
            x.1 += i64::from(lues * 2 >= voulu.len());
        }
        Ok(par
            .into_iter()
            .filter(|(_, (n, _))| *n >= GROUPE_MIN)
            .map(|(p, (n, faits))| TauxAide {
                profil: profil_de_code(p)
                    .map_or("Autres personnels", libelle_profil)
                    .into(),
                personnes: n,
                pour_cent: faits * 100 / n,
            })
            .collect())
    }
}
