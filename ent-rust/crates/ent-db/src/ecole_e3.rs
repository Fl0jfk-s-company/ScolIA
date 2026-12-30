//! Socle 50 (premier degré), lot E50-3 — livret scolaire du premier degré : positionnement par domaine et par
//! période, appréciation courte, visa du directeur qui fige la période. Droits : positionner et rédiger =
//! `competences.evaluer`, lire = `competences.lire`, viser et rouvrir = `cahier.viser`.
//! (Portée « mes élèves » et lecture par la famille : lots suivants.)

use domain_eleve::{
    appreciation_valide, cycle_niveau, domaine_du_niveau, domaines_livret, livret_complet,
    maitrise_connue, periode_connue,
};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e3", e))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionLivret {
    pub domaine: String,
    pub maitrise: String,
}

pub use ent_types::ecole::{
    LigneLivretFamilleDto as LigneLivretFamille, LivretFamilleDto as LivretFamille,
};

pub(crate) fn libelle_domaine(code: &str) -> &str {
    match code {
        "langage" => "Langage oral et écrit",
        "francais" => "Français",
        "mathematiques" => "Mathématiques",
        "langues_vivantes" => "Langues vivantes",
        "eps" => "Éducation physique et sportive",
        "arts" => "Arts",
        "emc" => "Enseignement moral et civique",
        "sciences" => "Sciences et technologie",
        "histoire_geographie" => "Histoire et géographie",
        "explorer_le_monde" => "Explorer le monde",
        "numerique" => "Numérique",
        autre => autre,
    }
}

pub(crate) fn libelle_maitrise(code: &str) -> &str {
    match code {
        "non_atteints" => "Objectifs non atteints",
        "partiellement_atteints" => "Partiellement atteints",
        "atteints" => "Objectifs atteints",
        "depasses" => "Objectifs dépassés",
        autre => autre,
    }
}

pub(crate) fn libelle_periode(code: &str) -> &str {
    match code {
        "T1" => "Trimestre 1",
        "T2" => "Trimestre 2",
        "T3" => "Trimestre 3",
        "S1" => "Semestre 1",
        "S2" => "Semestre 2",
        "BF" => "Bilan de fin de cycle",
        autre => autre,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LivretPeriode {
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub periode: String,
    /// Domaines à positionner d'après le ou les niveaux de la classe.
    pub domaines_attendus: Vec<String>,
    pub positions: Vec<PositionLivret>,
    pub appreciation: Option<String>,
    pub vise: bool,
    /// L'appelant peut viser ou rouvrir cette période (direction, ou directeur de l'école).
    pub peut_viser: bool,
}

impl PgEnt {
    /// Porte du livret au quotidien (lire, positionner, apprécier) : le professeur y entre par sa classe, que
    /// `acces_classe` vérifie ensuite ; viser et rouvrir restent des gestes d'établissement ou du directeur de l'école (`exiger_visa_ecole`).
    fn exiger_livret_classe(role: &str, action: Action) -> Result<(), EntDbError> {
        if Self::porte_classe_ouverte(role, action) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Codes de niveau de la classe de l'élève pour l'année (affectation la plus récente).
    async fn livret_niveaux(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        annee: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<String>, EntDbError> {
        let codes: Vec<String> = sqlx::query_scalar(
            "SELECT n.code FROM public.ent_ecole_classe_niveau cn
               JOIN public.ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
              WHERE cn.etablissement_id = $1
                AND cn.classe_id = (SELECT a.classe_id FROM public.ent_affectation a
                                     WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.annee_id = $3
                                       AND a.classe_id IS NOT NULL
                                     ORDER BY a.date_debut DESC LIMIT 1)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        if codes.is_empty() {
            return Err(invalide(
                "élève sans classe d'école aux niveaux posés cette année-là",
            ));
        }
        Ok(codes)
    }

    fn attendus(niveaux: &[String]) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for n in niveaux {
            if let Some(c) = cycle_niveau(n) {
                for d in domaines_livret(c) {
                    if !v.iter().any(|x| x == d) {
                        v.push((*d).to_string());
                    }
                }
            }
        }
        v
    }

    async fn livret_lire_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        annee: Uuid,
        eleve: Uuid,
        periode: &str,
    ) -> Result<LivretPeriode, EntDbError> {
        let niveaux = Self::livret_niveaux(tx, etab, annee, eleve).await?;
        let positions = sqlx::query(
            "SELECT domaine, maitrise FROM public.ent_ecole_livret_position
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND periode = $4 ORDER BY domaine",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(periode)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| PositionLivret { domaine: r.get("domaine"), maitrise: r.get("maitrise") })
        .collect();
        let bilan = sqlx::query(
            "SELECT appreciation, visa_le FROM public.ent_ecole_livret_periode
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND periode = $4",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(periode)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        Ok(LivretPeriode {
            eleve_id: eleve,
            annee_id: annee,
            periode: periode.to_string(),
            domaines_attendus: Self::attendus(&niveaux),
            positions,
            appreciation: bilan.as_ref().and_then(|b| b.get("appreciation")),
            vise: bilan.as_ref().is_some_and(|b| {
                b.get::<Option<chrono::DateTime<chrono::Utc>>, _>("visa_le")
                    .is_some()
            }),
            peut_viser: false,
        })
    }

    async fn livret_exiger_ouvert(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        annee: Uuid,
        eleve: Uuid,
        periode: &str,
    ) -> Result<(), EntDbError> {
        let visa: Option<Option<chrono::DateTime<chrono::Utc>>> = sqlx::query_scalar(
            "SELECT visa_le FROM public.ent_ecole_livret_periode
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND periode = $4",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(periode)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        if visa.flatten().is_some() {
            return Err(conflit("période visée : la rouvrir d'abord"));
        }
        Ok(())
    }

    /// Pose ou remplace des positions (un domaine à la fois : le dernier gagne) tant que la période n'est pas visée.
    pub async fn ecole_livret_positionner_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        annee_id: Uuid,
        eleve_id: Uuid,
        periode: &str,
        positions: &[PositionLivret],
    ) -> Result<LivretPeriode, EntDbError> {
        Self::exiger_livret_classe(role, Action::CompetencesEvaluer)?;
        if !periode_connue(periode) {
            return Err(invalide("période : T1, T2, T3, S1, S2 ou BF"));
        }
        if positions.is_empty() {
            return Err(invalide("aucune position à poser"));
        }
        for p in positions {
            if !maitrise_connue(&p.maitrise) {
                return Err(invalide("niveau de maîtrise inconnu"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let classe = Self::classe_de_eleve(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe,
            domain_eleve::horloge::jour_paris(),
            Action::CompetencesEvaluer,
        )
        .await?;
        let niveaux = Self::livret_niveaux(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        for p in positions {
            if !niveaux.iter().any(|n| domaine_du_niveau(n, &p.domaine)) {
                return Err(invalide("domaine non suivi au cycle de cet élève"));
            }
        }
        Self::livret_exiger_ouvert(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        for p in positions {
            sqlx::query(
                "INSERT INTO public.ent_ecole_livret_position
                     (etablissement_id, annee_id, eleve_id, periode, domaine, maitrise, saisi_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (etablissement_id, annee_id, eleve_id, periode, domaine) DO UPDATE SET
                     maitrise = EXCLUDED.maitrise, saisi_par = EXCLUDED.saisi_par, modifie_le = now()",
            )
            .bind(etablissement_id)
            .bind(annee_id)
            .bind(eleve_id)
            .bind(periode)
            .bind(&p.domaine)
            .bind(&p.maitrise)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let r =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Rédige l'appréciation de la période (texte court, 600 caractères au plus).
    pub async fn ecole_livret_apprecier_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        annee_id: Uuid,
        eleve_id: Uuid,
        periode: &str,
        appreciation: &str,
    ) -> Result<LivretPeriode, EntDbError> {
        Self::exiger_livret_classe(role, Action::CompetencesEvaluer)?;
        if !periode_connue(periode) {
            return Err(invalide("période : T1, T2, T3, S1, S2 ou BF"));
        }
        if !appreciation_valide(appreciation) {
            return Err(invalide("appréciation : 1 à 600 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let classe = Self::classe_de_eleve(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe,
            domain_eleve::horloge::jour_paris(),
            Action::CompetencesEvaluer,
        )
        .await?;
        Self::livret_niveaux(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        Self::livret_exiger_ouvert(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        sqlx::query(
            "INSERT INTO public.ent_ecole_livret_periode
                 (etablissement_id, annee_id, eleve_id, periode, appreciation, redige_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, annee_id, eleve_id, periode) DO UPDATE SET
                 appreciation = EXCLUDED.appreciation, redige_par = EXCLUDED.redige_par, modifie_le = now()",
        )
        .bind(etablissement_id)
        .bind(annee_id)
        .bind(eleve_id)
        .bind(periode)
        .bind(appreciation.trim())
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Livret lu par la famille (responsable ou élève) : les seules périodes **visées**, avec les droits de
    /// lecture des bulletins du second degré (rubrique « notes », interdictions, ancien élève). Une période
    /// rouverte par la direction disparaît jusqu'à son nouveau visa.
    pub async fn ecole_livret_famille_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<LivretFamille>, EntDbError> {
        // Le personnel lit le livret par sa classe (`ecole_livret_lire`), jamais par cette porte.
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        self.eva_acces_bulletins(etablissement_id, acteur, role, eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let periodes: Vec<(Uuid, String, String, Option<String>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT p.annee_id, a.libelle, p.periode, p.appreciation, p.visa_le
               FROM public.ent_ecole_livret_periode p
               JOIN public.ent_annee_scolaire a ON a.etablissement_id = p.etablissement_id AND a.id = p.annee_id
              WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.visa_le IS NOT NULL
              ORDER BY a.libelle DESC, p.periode DESC",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::with_capacity(periodes.len());
        for (annee_id, annee, periode, appreciation, vise_le) in periodes {
            let l = Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, &periode)
                .await?;
            let domaines = l
                .positions
                .into_iter()
                .map(|p| LigneLivretFamille {
                    domaine: libelle_domaine(&p.domaine).to_string(),
                    maitrise: libelle_maitrise(&p.maitrise).to_string(),
                })
                .collect();
            sortie.push(LivretFamille {
                annee,
                periode: libelle_periode(&periode).to_string(),
                vise_le: domain_eleve::heure_paris(vise_le).date(),
                domaines,
                appreciation,
            });
        }
        Ok(sortie)
    }

    pub async fn ecole_livret_lire(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        annee_id: Uuid,
        eleve_id: Uuid,
        periode: &str,
    ) -> Result<LivretPeriode, EntDbError> {
        Self::exiger_livret_classe(role, Action::CompetencesLire)?;
        if !periode_connue(periode) {
            return Err(invalide("période : T1, T2, T3, S1, S2 ou BF"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let classe = Self::classe_de_eleve(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe,
            domain_eleve::horloge::jour_paris(),
            Action::CompetencesLire,
        )
        .await?;
        let mut r =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        r.peut_viser = Self::exiger_visa_ecole(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe,
            Action::CahierViser,
        )
        .await
        .is_ok();
        Ok(r)
    }

    /// Vise la période : tous les domaines d'un cycle de la classe sont positionnés et l'appréciation est rédigée.
    pub async fn ecole_livret_viser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        annee_id: Uuid,
        eleve_id: Uuid,
        periode: &str,
    ) -> Result<LivretPeriode, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierViser) {
            return Err(EntDbError::Forbidden);
        }
        if !periode_connue(periode) {
            return Err(invalide("période : T1, T2, T3, S1, S2 ou BF"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let classe = Self::classe_de_eleve(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        Self::exiger_visa_ecole(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe,
            Action::CahierViser,
        )
        .await?;
        let l =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        if l.vise {
            return Err(conflit("période déjà visée"));
        }
        let niveaux = Self::livret_niveaux(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        let positionnes: Vec<&str> = l.positions.iter().map(|p| p.domaine.as_str()).collect();
        if !livret_complet(&niveaux, &positionnes) {
            return Err(conflit(
                "livret incomplet : des domaines ne sont pas positionnés",
            ));
        }
        if l.appreciation.is_none() {
            return Err(conflit("livret incomplet : appréciation à rédiger"));
        }
        sqlx::query(
            "UPDATE public.ent_ecole_livret_periode SET visa_le = now(), visa_par = $5
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND periode = $4",
        )
        .bind(etablissement_id)
        .bind(annee_id)
        .bind(eleve_id)
        .bind(periode)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn ecole_livret_rouvrir_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        annee_id: Uuid,
        eleve_id: Uuid,
        periode: &str,
    ) -> Result<LivretPeriode, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierViser) {
            return Err(EntDbError::Forbidden);
        }
        if !periode_connue(periode) {
            return Err(invalide("période : T1, T2, T3, S1, S2 ou BF"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let classe = Self::classe_de_eleve(&mut tx, etablissement_id, annee_id, eleve_id).await?;
        Self::exiger_visa_ecole(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe,
            Action::CahierViser,
        )
        .await?;
        let l =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        if !l.vise {
            return Err(conflit("période non visée"));
        }
        sqlx::query(
            "UPDATE public.ent_ecole_livret_periode SET visa_le = NULL, visa_par = NULL
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND periode = $4",
        )
        .bind(etablissement_id)
        .bind(annee_id)
        .bind(eleve_id)
        .bind(periode)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r =
            Self::livret_lire_tx(&mut tx, etablissement_id, annee_id, eleve_id, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}
