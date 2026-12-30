//! Socle 38, EX5 (suite) : campagne de demandes d'aménagement (EXA-200 à 205) et bilan des mesures servies (EXA-214).
//!
//! La liste proposée à l'ouverture réunit les élèves qui ont un PAP ou un dossier MDPH en cours et ceux qui ont déjà eu une
//! décision d'aménagement. Jamais de diagnostic ni de pièce : seulement qui a été informé et qui a déclaré avoir déposé.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::examens_ex12::lien_avec_eleve;
use crate::notif_modules::{comptes_convoques, notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleCampagne {
    pub examen_code: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub consignes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampagneVue {
    pub id: Uuid,
    pub examen_code: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub vises: i64,
    pub informes: i64,
    pub deposes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EleveVise {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub informe_le: Option<DateTime<Utc>>,
    pub depose_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaDemande {
    pub campagne_id: Uuid,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub consignes: Option<String>,
    pub depose_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureServie {
    pub code: String,
    pub candidats: i64,
}

impl PgEnt {
    /// Ouvre une campagne et propose d'emblée les élèves concernés. Rend l'identifiant.
    pub async fn examens_campagne_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleCampagne,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let code = n.examen_code.trim().to_lowercase();
        let code_ok = code.len() >= 2
            && code.len() <= 40
            && code.starts_with(|c: char| c.is_ascii_lowercase())
            && code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        let libelle = n.libelle.trim();
        let consignes = n
            .consignes
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if !code_ok
            || libelle.is_empty()
            || libelle.chars().count() > 160
            || consignes.is_some_and(|c| c.chars().count() > 2000)
        {
            return Err(refus(RefusMetier::Invalide, "Indiquez l'examen (dnb, bac…), un titre et des consignes de 2 000 caractères au plus."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour: NaiveDate = crate::examens_ex12::aujourdhui(&mut tx, etab).await?;
        if n.date_limite < jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La date limite est déjà passée.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_campagne (id, etablissement_id, examen_code, libelle, date_limite, consignes, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(&code).bind(libelle).bind(n.date_limite).bind(consignes).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_exa_campagne_eleve (id, etablissement_id, campagne_id, eleve_id)
             SELECT gen_random_uuid(), $1, $2, x.eleve_id FROM (
                SELECT eleve_id FROM ent_inc_dossier WHERE etablissement_id = $1 AND piste IN ('pap', 'mdph') AND etape <> 'clos'
                UNION SELECT eleve_id FROM ent_exa_amenagement_decision WHERE etablissement_id = $1) x
              JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = x.eleve_id AND el.status = 'actif' AND el.fusionne_dans IS NULL
               AND (el.date_sortie IS NULL OR el.date_sortie > $4)
              LEFT JOIN LATERAL (
                 SELECT lower(COALESCE(n.code, c.niveau)) AS niveau FROM ent_affectation a
                   JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                   LEFT JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
                  WHERE a.etablissement_id = $1 AND a.eleve_id = x.eleve_id AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)
                  ORDER BY a.date_debut DESC LIMIT 1) niv ON true
             -- Niveau de l'examen quand il se déduit du code ; un niveau inconnu reste proposé (retirable avant l'information).
             WHERE $3::text IS NULL OR niv.niveau IS NULL OR niv.niveau ~ $3
             ON CONFLICT DO NOTHING")
            .bind(etab).bind(id).bind(niveaux_de(&code)).bind(jour).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire un élève proposé à tort, tant qu'il n'a pas été informé.
    pub async fn examens_campagne_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let informe: Option<bool> = sqlx::query_scalar(
            "SELECT informe_le IS NOT NULL FROM ent_exa_campagne_eleve WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 FOR UPDATE")
            .bind(etab).bind(campagne).bind(eleve).fetch_optional(&mut *tx).await.map_err(db)?;
        match informe {
            None => return Err(introuvable()),
            Some(true) => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "La famille a déjà été informée.",
                ))
            }
            Some(false) => {}
        }
        sqlx::query("DELETE FROM ent_exa_campagne_eleve WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND informe_le IS NULL")
            .bind(etab).bind(campagne).bind(eleve).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ajoute un élève signalé à la main.
    pub async fn examens_campagne_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_campagne WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab).bind(campagne).fetch_one(&mut *tx).await.map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_exa_campagne_eleve (id, etablissement_id, campagne_id, eleve_id)
                     SELECT $1, $2, c.id, $4 FROM ent_exa_campagne c WHERE c.etablissement_id = $2 AND c.id = $3 ON CONFLICT DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(eleve).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_campagnes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, NaiveDate, i64, i64, i64)> = sqlx::query_as(
            "SELECT c.id, c.examen_code, c.libelle, c.date_limite, count(e.id), count(e.informe_le), count(e.depose_le)
               FROM ent_exa_campagne c LEFT JOIN ent_exa_campagne_eleve e ON e.etablissement_id = c.etablissement_id AND e.campagne_id = c.id
              WHERE c.etablissement_id = $1 GROUP BY c.id, c.examen_code, c.libelle, c.date_limite ORDER BY c.date_limite DESC, c.id LIMIT 100")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, examen_code, libelle, date_limite, vises, informes, deposes)| CampagneVue {
                    id,
                    examen_code,
                    libelle,
                    date_limite,
                    vises,
                    informes,
                    deposes,
                },
            )
            .collect())
    }

    pub async fn examens_campagne_eleves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<EleveVise>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, Option<DateTime<Utc>>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT e.eleve_id, el.nom, el.prenom, e.informe_le, e.depose_le FROM ent_exa_campagne_eleve e
               JOIN ent_eleve el ON el.etablissement_id = e.etablissement_id AND el.id = e.eleve_id
              WHERE e.etablissement_id = $1 AND e.campagne_id = $2 ORDER BY el.nom, el.prenom, e.eleve_id LIMIT 2000")
            .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(eleve_id, nom, prenom, informe_le, depose_le)| EleveVise {
                eleve_id,
                nom,
                prenom,
                informe_le,
                depose_le,
            })
            .collect())
    }

    /// EXA-202 : informe les élèves et responsables pas encore prévenus. Rend le nombre d'élèves traités.
    pub async fn examens_campagne_informer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Une campagne inconnue dans cet établissement ne « réussit » pas avec zéro élève.
        let connue: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_campagne WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab).bind(campagne).fetch_one(&mut *tx).await.map_err(db)?;
        if !connue {
            return Err(introuvable());
        }
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_exa_campagne_eleve WHERE etablissement_id = $1 AND campagne_id = $2 AND informe_le IS NULL FOR UPDATE")
            .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
        for eleve in &eleves {
            avis_campagne(&mut tx, etab, campagne, *eleve, "ouverture", "Aménagements d'examen",
                "Une demande d'aménagement d'examen peut être déposée : la procédure et la date limite se lisent dans ScolIA.").await?;
        }
        sqlx::query("UPDATE ent_exa_campagne_eleve SET informe_le = now() WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = ANY($3)")
            .bind(etab).bind(campagne).bind(&eleves).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(eleves.len())
    }

    /// EXA-203 : « demande déposée », par la famille, l'élève majeur ou la gestion. Ce qui est déclaré ne s'efface pas.
    pub async fn examens_campagne_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => {}
            Err(EntDbError::Forbidden) => {
                let (est_eleve, majeur) =
                    lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
                if majeur != est_eleve {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "Un élève majeur déclare lui-même ; pour un mineur, c'est un responsable.",
                    ));
                }
            }
            Err(e) => return Err(e),
        }
        let jour = crate::examens_ex12::aujourdhui(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_exa_campagne_eleve SET depose_le = COALESCE(depose_le, $4), depose_par = COALESCE(depose_par, $5)
              WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3")
            .bind(etab).bind(campagne).bind(eleve).bind(jour).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les campagnes qui concernent cet élève, lues par lui ou ses responsables.
    pub async fn examens_mes_demandes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MaDemande>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        let l: Vec<(Uuid, String, NaiveDate, Option<String>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT c.id, c.libelle, c.date_limite, c.consignes, e.depose_le FROM ent_exa_campagne_eleve e
               JOIN ent_exa_campagne c ON c.etablissement_id = e.etablissement_id AND c.id = e.campagne_id
              WHERE e.etablissement_id = $1 AND e.eleve_id = $2 AND e.informe_le IS NOT NULL ORDER BY c.date_limite DESC, c.id LIMIT 50")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(campagne_id, libelle, date_limite, consignes, depose_le)| MaDemande {
                    campagne_id,
                    libelle,
                    date_limite,
                    consignes,
                    depose_le,
                },
            )
            .collect())
    }

    /// EXA-205 : relance à quinze jours puis à trois jours de la date limite, pour les demandes non déclarées.
    pub async fn examens_campagnes_relancer(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = crate::examens_ex12::aujourdhui(&mut tx, etab).await?;
        let l: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
            "SELECT e.campagne_id, e.eleve_id, (c.date_limite - $2::date)::int FROM ent_exa_campagne_eleve e
               JOIN ent_exa_campagne c ON c.etablissement_id = e.etablissement_id AND c.id = e.campagne_id
              WHERE e.etablissement_id = $1 AND e.informe_le IS NOT NULL AND e.depose_le IS NULL AND c.date_limite - $2::date BETWEEN 0 AND 15
                -- Pas de relance dans la foulée d'une information faite après le palier.
                AND (e.informe_le AT TIME ZONE COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris'))::date
                    < c.date_limite - CASE WHEN c.date_limite - $2::date <= 3 THEN 3 ELSE 15 END")
            .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let mut n = 0;
        for (campagne, eleve, reste) in l {
            let palier = if reste <= 3 { "j3" } else { "j15" };
            n += avis_campagne(&mut tx, etab, campagne, eleve, palier, "Aménagements d'examen : date limite proche",
                "La date limite de dépôt d'une demande d'aménagement approche : le détail se lit dans ScolIA.").await? as u64;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn examens_campagnes_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("examens_campagnes"),
            "SELECT DISTINCT etablissement_id FROM ent_exa_campagne WHERE date_limite BETWEEN now()::date - 1 AND now()::date + 16",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // Un établissement en erreur n'empêche pas les autres.
            match self.examens_campagnes_relancer(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, erreur = %e, "relance de campagne d'aménagement"),
            }
        }
        Ok(total)
    }

    /// EXA-214 : nombre de candidats par mesure appliquée, sur une session.
    pub async fn examens_bilan_mesures_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<MesureServie>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, i64)> = sqlx::query_as(
            "SELECT m.code, count(DISTINCT c.eleve_id) FROM ent_exa_mesure_application a
               JOIN ent_exa_candidat c ON c.etablissement_id = a.etablissement_id AND c.id = a.candidat_id
               JOIN ent_exa_epreuve ep ON ep.etablissement_id = c.etablissement_id AND ep.id = c.epreuve_id
               JOIN ent_exa_mesure_ref m ON m.etablissement_id = a.etablissement_id AND m.id = a.mesure_ref_id
              WHERE a.etablissement_id = $1 AND ep.session_id = $2 AND c.retire_le IS NULL GROUP BY m.code ORDER BY m.code")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(code, candidats)| MesureServie { code, candidats })
            .collect())
    }
}

/// Niveaux de classe d'un examen (expression régulière sur le code en minuscules), quand il se déduit.
fn niveaux_de(examen: &str) -> Option<&'static str> {
    match examen {
        "dnb" | "brevet" | "cfg" => Some("^(3|troisi)"),
        c if c.starts_with("bac") => Some("^(1|premi|t)"),
        _ => None,
    }
}

async fn avis_campagne(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    campagne: Uuid,
    eleve: Uuid,
    palier: &str,
    titre: &str,
    corps: &str,
) -> Result<usize, EntDbError> {
    let comptes = comptes_convoques(conn, etab, eleve).await?;
    let avis = Avis {
        etablissement_id: etab,
        kind: "examens.amenagement_campagne",
        titre,
        corps,
        eleve_id: Some(eleve),
        objet_id: campagne,
        cle: format!("exa:campagne:{campagne}:{eleve}:{palier}"),
    };
    notifier_comptes(conn, &avis, &comptes).await
}
