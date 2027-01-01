//! Socle 37, OR7 compléments : délégation de la fiche Avenir (ORI-381), journal de lecture (ORI-386), demande de correction par
//! l'élève (ORI-387), appréciations validées proposées à la reprise avec leur origine (ORI-244, 382). Migration 8653.
//!
//! La reprise d'une appréciation est un geste du rédacteur : rien n'est écrit d'office dans la fiche.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or2::{annee_ou_courante, texte_libre};
use crate::orientation_or7::{controle_contenu, Lecteur};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct SourceFiche {
    pub id: Uuid,
    pub periode: String,
    /// Matière pour une appréciation de cours ; rien pour l'appréciation générale.
    pub matiere: Option<String>,
    pub texte: String,
    /// Termes à reprendre avant de l'utiliser (R-OR19).
    pub alertes: Vec<String>,
    /// Ce que le rédacteur en a fait : `reprise`, `ecartee`, ou rien.
    pub choix: Option<String>,
    /// Le texte vu lors du choix, quand l'appréciation a changé depuis.
    pub texte_vu: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChoixSource {
    /// `reprise`, `ecartee`, ou rien pour annuler.
    pub choix: Option<String>,
}

/// L'avis porté par le dernier conseil de classe de l'année, et la valeur du référentiel qu'il suggère.
#[derive(Debug, Clone, Serialize)]
pub struct AvisSuggere {
    pub texte_conseil: String,
    pub conseil_du: NaiveDate,
    pub valeur_id: Option<Uuid>,
}

/// La valeur dont le libellé figure dans l'avis du conseil, mot entier ; la plus longue l'emporte, et une négation juste
/// devant (« peu favorable ») ne suggère rien.
fn valeur_suggeree(texte: &str, valeurs: &[(Uuid, String)]) -> Option<Uuid> {
    let mots = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|m| !m.is_empty())
            .map(str::to_string)
            .collect()
    };
    let texte = mots(texte);
    let mut meilleure: Option<(usize, Uuid)> = None;
    for (id, libelle) in valeurs {
        let l = mots(libelle);
        if l.is_empty() || meilleure.is_some_and(|(n, _)| n >= l.len()) {
            continue;
        }
        let trouve = texte.windows(l.len()).enumerate().any(|(i, f)| {
            f == l.as_slice() && !(i > 0 && ["peu", "pas", "non"].contains(&texte[i - 1].as_str()))
        });
        if trouve {
            meilleure = Some((l.len(), *id));
        }
    }
    meilleure.map(|(_, id)| id)
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDelegation {
    pub delegue_user_id: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct DelegationVue {
    pub id: Uuid,
    pub delegue: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LectureVue {
    pub lecteur: String,
    pub dernier_le: DateTime<Utc>,
    pub nombre: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDemandeCorrection {
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DemandeCorrectionVue {
    pub id: Uuid,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
    pub reponse: Option<String>,
    pub traite_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseCorrection {
    pub reponse: String,
}

/// L'acteur est-il délégué pour la fiche de cet élève cette année ?
pub(crate) async fn est_delegue(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    let annee = annee_ou_courante(conn, etab, None).await?;
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_fiche_delegation d JOIN ent_membership m ON m.etablissement_id = d.etablissement_id AND m.user_id = d.delegue_user_id AND m.role NOT IN ('parent', 'eleve') AND m.etat = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1))
                           WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.annee_id = $3 AND d.delegue_user_id = $4 AND d.retire_le IS NULL)")
        .bind(etab).bind(eleve).bind(annee).bind(acteur).fetch_one(conn).await.map_err(db)
}

/// Note l'ouverture d'une fiche (ORI-386) : une ligne par personne et par jour.
pub(crate) async fn noter_lecture(
    conn: &mut PgConnection,
    etab: Uuid,
    fiche: Uuid,
    lecteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_ori_fiche_lecture (etablissement_id, fiche_id, lecteur_user_id, jour) VALUES ($1, $2, $3, ent_aujourdhui_etab($1))
                 ON CONFLICT (etablissement_id, fiche_id, lecteur_user_id, jour) DO UPDATE SET dernier_le = now(), nombre = ent_ori_fiche_lecture.nombre + 1")
        .bind(etab).bind(fiche).bind(lecteur).execute(conn).await.map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Le rédacteur d'une fiche Avenir : professeur principal ou gestionnaire, ou le délégué désigné par la direction.
    pub(crate) async fn fiche_redacteur(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Eleve | Role::Parent))
            && est_delegue(conn, etab, acteur, eleve).await?
        {
            return Ok(());
        }
        self.psup_redacteur(conn, etab, acteur, role, eleve).await
    }

    /// Les appréciations **validées** de l'année, proposées à la reprise, avec leur origine.
    pub async fn orientation_fiche_sources_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<SourceFiche>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        type L = (Uuid, String, Option<String>, String, Option<String>, Option<String>);
        let l: Vec<L> = sqlx::query_as(
            "SELECT a.id, p.libelle, m.libelle, a.texte, x.choix, x.texte_vu FROM eva_appreciation a
               JOIN ent_periode p ON p.etablissement_id = a.etablissement_id AND p.id = a.periode_id AND p.annee_id = $2
               LEFT JOIN ent_cours c ON c.etablissement_id = a.etablissement_id AND c.id = a.cours_id
               LEFT JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id
               LEFT JOIN ent_ori_fiche_source_choix x ON x.etablissement_id = a.etablissement_id AND x.eleve_id = a.eleve_id AND x.annee_id = $2 AND x.appreciation_id = a.id
              WHERE a.etablissement_id = $1 AND a.eleve_id = $3 AND a.etat = 'validee' AND a.type IN ('generale', 'cours')
              ORDER BY p.ordre, m.libelle NULLS FIRST, a.id LIMIT 100")
            .bind(etab).bind(annee).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, periode, matiere, texte, choix, texte_vu)| {
                let alertes = controle_contenu(&texte);
                SourceFiche {
                    id,
                    periode,
                    matiere,
                    texte_vu: texte_vu.filter(|v| *v != texte),
                    texte,
                    alertes,
                    choix,
                }
            })
            .collect())
    }

    /// Retient le sort d'une appréciation proposée (reprise, écartée) avec le texte vu ; rien annule.
    pub async fn orientation_fiche_source_choisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        appreciation: Uuid,
        c: ChoixSource,
    ) -> Result<(), EntDbError> {
        if !matches!(c.choix.as_deref(), None | Some("reprise") | Some("ecartee")) {
            return Err(refus(RefusMetier::Invalide, "Choix inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let texte: String = sqlx::query_scalar("SELECT texte FROM eva_appreciation WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND etat = 'validee' AND type IN ('generale', 'cours')")
            .bind(etab).bind(appreciation).bind(eleve).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        match c.choix {
            Some(choix) => {
                sqlx::query("INSERT INTO ent_ori_fiche_source_choix (etablissement_id, eleve_id, annee_id, appreciation_id, choix, texte_vu, choisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7)
                             ON CONFLICT (etablissement_id, eleve_id, annee_id, appreciation_id) DO UPDATE SET choix = EXCLUDED.choix, texte_vu = EXCLUDED.texte_vu, choisi_par = EXCLUDED.choisi_par, choisi_le = now()")
                    .bind(etab).bind(eleve).bind(annee).bind(appreciation).bind(choix).bind(texte).bind(acteur).execute(&mut *tx).await.map_err(db)?;
            }
            None => {
                sqlx::query("DELETE FROM ent_ori_fiche_source_choix WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND appreciation_id = $4")
                    .bind(etab).bind(eleve).bind(annee).bind(appreciation).execute(&mut *tx).await.map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Avis du chef pré-rempli : l'avis d'orientation du dernier conseil de classe de l'année, pour qui propose l'avis.
    pub async fn orientation_avis_suggestion_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Option<AvisSuggere>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.psup_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let dernier: Option<(String, NaiveDate)> = sqlx::query_as(
            "SELECT d.avis_orientation, c.jour FROM ent_conseil_classe_dossier d
               JOIN ent_conseil_classe c ON c.etablissement_id = d.etablissement_id AND c.id = d.conseil_id AND c.statut <> 'annule'
               JOIN ent_annee_scolaire a ON a.etablissement_id = c.etablissement_id AND a.id = $3 AND c.jour BETWEEN a.date_debut AND a.date_fin
              WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND btrim(coalesce(d.avis_orientation, '')) <> ''
              ORDER BY c.jour DESC, c.id LIMIT 1")
            .bind(etab).bind(eleve).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        let Some((texte_conseil, conseil_du)) = dernier else {
            return Ok(None);
        };
        let valeurs: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, libelle FROM ent_ori_avis_chef_valeur WHERE etablissement_id = $1 AND annee_id = $2 AND archive_le IS NULL ORDER BY code, id")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let valeur_id = valeur_suggeree(&texte_conseil, &valeurs);
        Ok(Some(AvisSuggere {
            texte_conseil,
            conseil_du,
            valeur_id,
        }))
    }

    // ── Délégation (ORI-381) : la direction ──

    pub async fn orientation_fiche_deleguer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        n: NouvelleDelegation,
    ) -> Result<(), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let agent: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve')
                                                         AND etat = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))")
            .bind(etab).bind(n.delegue_user_id).fetch_one(&mut *tx).await.map_err(db)?;
        let connu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !agent || !connu {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_ori_fiche_delegation (id, etablissement_id, eleve_id, annee_id, delegue_user_id, par) VALUES ($1, $2, $3, $4, $5, $6)
                     ON CONFLICT (etablissement_id, eleve_id, annee_id, delegue_user_id) WHERE retire_le IS NULL DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(annee).bind(n.delegue_user_id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_fiche_delegations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<DelegationVue>, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT d.id, COALESCE(u.display_name, ''), d.cree_le FROM ent_ori_fiche_delegation d JOIN ent_user u ON u.id = d.delegue_user_id
              WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.annee_id = $3 AND d.retire_le IS NULL ORDER BY d.cree_le LIMIT 20")
            .bind(etab).bind(eleve).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, delegue, cree_le)| DelegationVue {
                id,
                delegue,
                cree_le,
            })
            .collect())
    }

    pub async fn orientation_fiche_delegation_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_fiche_delegation SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Qui a ouvert la fiche (direction).
    pub async fn orientation_fiche_lectures_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<LectureVue>, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(String, DateTime<Utc>, i32)> = sqlx::query_as(
            "SELECT COALESCE(u.display_name, ''), l.dernier_le, l.nombre FROM ent_ori_fiche_lecture l
               JOIN ent_ori_fiche_avenir f ON f.etablissement_id = l.etablissement_id AND f.id = l.fiche_id
               JOIN ent_user u ON u.id = l.lecteur_user_id
              WHERE l.etablissement_id = $1 AND f.eleve_id = $2 AND f.annee_id = $3 ORDER BY l.dernier_le DESC LIMIT 200")
            .bind(etab).bind(eleve).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(lecteur, dernier_le, nombre)| LectureVue {
                lecteur,
                dernier_le,
                nombre,
            })
            .collect())
    }

    // ── Demande de correction (ORI-387) ──

    /// L'élève, après consultation (fiche validée et date nationale atteinte), demande une correction.
    pub async fn orientation_fiche_correction_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleDemandeCorrection,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        if !texte_libre(&n.texte, 1000) {
            return Err(refus(
                RefusMetier::Invalide,
                "Expliquez la correction attendue (1000 caractères au plus).",
            ));
        }
        // La lecture applique les conditions de consultation : rien à corriger tant que la fiche n'est pas visible.
        let fiche = self
            .orientation_fiche_for_actor(etab, acteur, role, None)
            .await?
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "La fiche n'est pas encore consultable.",
                )
            })?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvertes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_fiche_demande WHERE etablissement_id = $1 AND fiche_id = $2 AND traite_le IS NULL")
            .bind(etab).bind(fiche.id).fetch_one(&mut *tx).await.map_err(db)?;
        if ouvertes >= 3 {
            return Err(refus(
                RefusMetier::Conflit,
                "Trois demandes attendent déjà une réponse.",
            ));
        }
        sqlx::query("INSERT INTO ent_ori_fiche_demande (id, etablissement_id, fiche_id, texte, demande_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(fiche.id).bind(n.texte.trim()).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les demandes d'une fiche : l'élève les siennes, le rédacteur celles de l'élève ; jamais la famille.
    pub async fn orientation_fiche_corrections_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeCorrectionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cible = if Role::parse(role) == Some(Role::Eleve) {
            let (cible, lecteur) = self
                .psup_lecteur(&mut tx, etab, acteur, role, eleve)
                .await?;
            if lecteur != Lecteur::Eleve {
                return Err(EntDbError::Forbidden);
            }
            cible
        } else {
            let e = eleve.ok_or_else(introuvable)?;
            self.fiche_redacteur(&mut tx, etab, acteur, role, e).await?;
            e
        };
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(Uuid, String, DateTime<Utc>, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT d.id, d.texte, d.cree_le, d.reponse, d.traite_le FROM ent_ori_fiche_demande d
               JOIN ent_ori_fiche_avenir f ON f.etablissement_id = d.etablissement_id AND f.id = d.fiche_id
              WHERE d.etablissement_id = $1 AND f.eleve_id = $2 AND f.annee_id = $3 ORDER BY d.cree_le DESC LIMIT 50")
            .bind(etab).bind(cible).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, texte, cree_le, reponse, traite_le)| DemandeCorrectionVue {
                    id,
                    texte,
                    cree_le,
                    reponse,
                    traite_le,
                },
            )
            .collect())
    }

    pub async fn orientation_fiche_correction_repondre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: ReponseCorrection,
    ) -> Result<(), EntDbError> {
        if !texte_libre(&r.reponse, 1000) {
            return Err(refus(
                RefusMetier::Invalide,
                "La réponse est obligatoire (1000 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar("SELECT f.eleve_id FROM ent_ori_fiche_demande d JOIN ent_ori_fiche_avenir f ON f.etablissement_id = d.etablissement_id AND f.id = d.fiche_id
                                                WHERE d.etablissement_id = $1 AND d.id = $2 AND d.traite_le IS NULL")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        sqlx::query("UPDATE ent_ori_fiche_demande SET reponse = $3, traite_par = $4, traite_le = now() WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL")
            .bind(etab).bind(id).bind(r.reponse.trim()).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests_suggestion {
    use super::*;

    #[test]
    fn la_suggestion_suit_le_mot_entier_le_plus_long_et_ignore_les_negations() {
        let (f, t, d) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let v = vec![
            (f, "Favorable".to_string()),
            (t, "Très favorable".to_string()),
            (d, "Défavorable".to_string()),
        ];
        assert_eq!(valeur_suggeree("Avis très favorable à la poursuite.", &v), Some(t));
        assert_eq!(valeur_suggeree("favorable", &v), Some(f));
        assert_eq!(valeur_suggeree("Défavorable en l'état.", &v), Some(d));
        assert_eq!(valeur_suggeree("Peu favorable.", &v), None);
        assert_eq!(valeur_suggeree("À revoir en fin d'année.", &v), None);
    }
}
