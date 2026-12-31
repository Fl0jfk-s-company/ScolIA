//! Socle 35, IN9 (INC-304, R-INC35) : la « personne de confiance ». Un titulaire de l'autorité parentale laisse une
//! personne **déjà rattachée à l'élève sans autorité parentale** lire les convocations et les mesures. Elle ne signe
//! rien, n'accuse rien, ne lit ni relevé, ni notification, ni avis de l'élève. La délégation tombe d'elle-même dès que
//! le lien, l'autorité du délégant, la minorité de l'élève ou le réglage de l'établissement manquent : tout est relu à
//! chaque lecture.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::inc_tracer;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::{ContexteSysteme, TenantTx};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PersonneConfiance {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Delegation {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: String,
    pub cree_le: DateTime<Utc>,
    pub fin: NaiveDate,
    /// La famille a-t-elle accepté que la nature exacte des réunions soit montrée ?
    pub nature_visible: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DelegationsEleve {
    /// L'établissement permet-il la délégation ?
    pub active: bool,
    pub candidats: Vec<PersonneConfiance>,
    pub delegations: Vec<Delegation>,
    /// Fin proposée : celle de l'année scolaire en cours.
    pub fin_proposee: NaiveDate,
}

#[derive(Debug, Deserialize)]
pub struct Deleguer {
    pub eleve_id: Uuid,
    pub user_id: Uuid,
    pub fin: Option<NaiveDate>,
    #[serde(default)]
    pub nature_visible: bool,
}

#[derive(Debug, Deserialize)]
pub struct ModifierDelegation {
    pub fin: NaiveDate,
    pub nature_visible: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ConvocationDeleguee {
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EleveDelegue {
    pub eleve_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub convocations: Vec<ConvocationDeleguee>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReglageDelegation {
    pub active: bool,
}

const NOM: &str = "coalesce((SELECT nullif(concat_ws(' ', p.prenom, p.nom), '') FROM ent_personne p
                             WHERE p.etablissement_id = $1 AND p.user_id = x.user_id LIMIT 1),
                            (SELECT coalesce(nullif(u.display_name, ''), 'Personne de confiance') FROM ent_user u WHERE u.id = x.user_id),
                            'Personne de confiance')";

/// Libellé montré à la personne de confiance : « ESS » et consorts peuvent révéler un handicap.
fn libelle_nature(code: &str, visible: bool) -> &'static str {
    match code {
        "equipe_educative" if visible => "Réunion d'équipe éducative",
        "ess" if visible => "Équipe de suivi de la scolarisation (ESS)",
        "bilan" if visible => "Réunion de bilan",
        _ => "Réunion de suivi",
    }
}

/// Fin de l'année scolaire en cours ; à défaut, le 31 août qui vient.
async fn fin_par_defaut(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar(
        "SELECT coalesce(
           (SELECT max(date_fin) FROM ent_annee_scolaire
             WHERE etablissement_id = $1 AND date_debut <= ent_aujourdhui_etab($1) AND date_fin >= ent_aujourdhui_etab($1)),
           make_date(extract(year FROM ent_aujourdhui_etab($1) + interval '4 months')::int, 8, 31))")
        .bind(etab).fetch_one(conn).await.map_err(db)
}

async fn exiger_fin(conn: &mut PgConnection, etab: Uuid, fin: NaiveDate) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT $2 >= ent_aujourdhui_etab($1) AND $2 <= ent_aujourdhui_etab($1) + 730")
        .bind(etab).bind(fin).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus(RefusMetier::Invalide, "La date de fin va d'aujourd'hui à deux ans au plus."))
    }
}

async fn active(conn: &mut PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
    let v: Option<bool> = sqlx::query_scalar("SELECT delegation_lecture FROM ent_inc_parametre WHERE etablissement_id = $1")
        .bind(etab).fetch_optional(conn).await.map_err(db)?;
    Ok(v.unwrap_or(true))
}

impl PgEnt {
    async fn exiger_titulaire(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<(), EntDbError> {
        if Role::parse(role) == Some(Role::Parent) && self.parent_titulaire_eleve_mineur(etab, acteur, eleve).await? {
            return Ok(());
        }
        Err(EntDbError::Forbidden)
    }

    /// L'acteur lit-il les mesures et convocations de cet élève comme personne de confiance, aujourd'hui ?
    pub(crate) async fn inclusion_lecteur_delegue(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<bool, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !active(&mut tx, etab).await? {
            return Ok(false);
        }
        let delegants: Vec<Uuid> = sqlx::query_scalar(
            "SELECT d.delegant_user_id FROM ent_inc_delegation d
              WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.delegue_user_id = $3 AND d.revoquee_le IS NULL
                AND d.fin >= ent_aujourdhui_etab($1)
                AND EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                             WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id AND l.user_id = d.delegue_user_id)")
            .bind(etab).bind(eleve).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        for d in delegants {
            if self.parent_titulaire_eleve_mineur(etab, d, eleve).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Ce qu'un titulaire voit pour son enfant : qui peut recevoir la délégation, et qui l'a.
    pub async fn inclusion_delegations_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<DelegationsEleve, EntDbError> {
        self.exiger_titulaire(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let active = active(&mut tx, etab).await?;
        let candidats = sqlx::query_as::<_, PersonneConfiance>(&format!(
            "SELECT x.user_id, {NOM} AS nom
               FROM (SELECT DISTINCT l.user_id FROM ent_eleve_lien_famille l
                      WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL AND NOT l.autorite_parentale
                        AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_famille t
                                         WHERE t.etablissement_id = $1 AND t.eleve_id = $2 AND t.user_id = l.user_id AND t.autorite_parentale)
                        AND NOT EXISTS (SELECT 1 FROM ent_inc_delegation d
                                         WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.delegue_user_id = l.user_id AND d.revoquee_le IS NULL
                                           AND d.fin >= ent_aujourdhui_etab($1))) x
              ORDER BY 2"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        // Toute délégation de l'enfant, qu'elle vienne de cet adulte ou de l'autre titulaire.
        let delegations = sqlx::query_as::<_, Delegation>(&format!(
            "SELECT x.id, x.user_id, {NOM} AS nom, x.cree_le, x.fin, x.nature_visible
               FROM (SELECT id, delegue_user_id AS user_id, cree_le, fin, nature_visible FROM ent_inc_delegation
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND revoquee_le IS NULL
                        AND fin >= ent_aujourdhui_etab($1)) x
              ORDER BY x.cree_le"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let fin_proposee = fin_par_defaut(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(DelegationsEleve { active, candidats: if active { candidats } else { Vec::new() }, delegations, fin_proposee })
    }

    pub async fn inclusion_deleguer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, d: Deleguer) -> Result<Uuid, EntDbError> {
        let vue = self.inclusion_delegations_for_actor(etab, acteur, role, d.eleve_id).await?;
        if !vue.active {
            return Err(refus(RefusMetier::Conflit, "L'établissement ne propose pas la personne de confiance."));
        }
        if let Some(e) = vue.delegations.iter().find(|x| x.user_id == d.user_id) {
            return Ok(e.id);
        }
        if !vue.candidats.iter().any(|c| c.user_id == d.user_id) {
            return Err(refus(RefusMetier::Invalide, "Cette personne doit d'abord être rattachée à l'enfant par l'établissement, et avoir un compte."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let fin = d.fin.unwrap_or(vue.fin_proposee);
        exiger_fin(&mut tx, etab, fin).await?;
        // Une délégation échue libère la place : elle est close avant d'en ouvrir une autre.
        sqlx::query("UPDATE ent_inc_delegation SET revoquee_le = now()
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND delegue_user_id = $3 AND revoquee_le IS NULL
                        AND fin < ent_aujourdhui_etab($1)")
            .bind(etab).bind(d.eleve_id).bind(d.user_id).execute(&mut *tx).await.map_err(db)?;
        let pose: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO ent_inc_delegation (id, etablissement_id, eleve_id, delegant_user_id, delegue_user_id, fin, nature_visible)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING RETURNING id")
            .bind(id).bind(etab).bind(d.eleve_id).bind(acteur).bind(d.user_id).bind(fin).bind(d.nature_visible)
            .fetch_optional(&mut *tx).await.map_err(db)?;
        if pose.is_some() {
            // Chaque titulaire est prévenu (PERSONAS_35 P15), sans nom d'élève sur un écran verrouillé.
            let titulaires: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_eleve_lien_famille
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale AND user_id IS NOT NULL")
                .bind(etab).bind(d.eleve_id).fetch_all(&mut *tx).await.map_err(db)?;
            let avis = Avis {
                etablissement_id: etab, kind: "inclusion.delegation", titre: "Une personne de confiance a été désignée",
                corps: "Elle peut lire les convocations et les mesures. Ouvrez ScolIA pour vérifier ou retirer cet accès.",
                eleve_id: None, objet_id: id, cle: format!("inclusion.delegation:{id}"),
            };
            notifier_comptes(&mut tx, &avis, &titulaires).await?;
        }
        tx.commit().await.map_err(db)?;
        pose.ok_or_else(|| refus(RefusMetier::Conflit, "La délégation vient d'être créée : actualisez."))
    }

    /// Changer la fin ou l'accord sur la nature des réunions.
    pub async fn inclusion_delegation_modifier_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, m: ModifierDelegation) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_inc_delegation WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some(eleve) = eleve else { return Err(introuvable()) };
        self.exiger_titulaire(etab, acteur, role, eleve).await.map_err(|_| introuvable())?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_fin(&mut tx, etab, m.fin).await?;
        sqlx::query("UPDATE ent_inc_delegation SET fin = $3, nature_visible = $4,
                            rappel_le = CASE WHEN fin = $3 THEN rappel_le END
                      WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL")
            .bind(etab).bind(id).bind(m.fin).bind(m.nature_visible).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Rappel aux titulaires quinze jours avant la fin d'une délégation (une fois par échéance).
    pub async fn inclusion_delegations_rappel_tache(&self) -> Result<usize, EntDbError> {
        let mut n = 0;
        for etab in crate::tenant_tx::etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("inclusion.delegations")).await.map_err(db)? {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let echeances: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
                "UPDATE ent_inc_delegation SET rappel_le = now()
                  WHERE etablissement_id = $1 AND revoquee_le IS NULL AND rappel_le IS NULL
                    AND fin BETWEEN ent_aujourdhui_etab($1) AND ent_aujourdhui_etab($1) + 15
                  RETURNING id, eleve_id, fin")
                .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
            for (id, eleve, fin) in echeances {
                let titulaires: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT DISTINCT user_id FROM ent_eleve_lien_famille
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale AND user_id IS NOT NULL")
                    .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
                let avis = Avis {
                    etablissement_id: etab, kind: "inclusion.delegation", titre: "Un accès de confiance se termine bientôt",
                    corps: "Ouvrez ScolIA pour le prolonger, ou laissez-le s'arrêter.",
                    eleve_id: None, objet_id: id, cle: format!("inclusion.delegation.fin:{id}:{fin}"),
                };
                notifier_comptes(&mut tx, &avis, &titulaires).await?;
                n += 1;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(n)
    }

    pub async fn inclusion_delegation_revoquer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_inc_delegation WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some(eleve) = eleve else { return Err(introuvable()) };
        // Même réponse qu'un identifiant inconnu : rien ne dit qu'une délégation existe chez un autre.
        self.exiger_titulaire(etab, acteur, role, eleve).await.map_err(|_| introuvable())?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_inc_delegation SET revoquee_le = now(), revoquee_par = $3
                      WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// La personne de confiance : les enfants qu'on lui a confiés et leurs convocations de famille.
    pub async fn inclusion_delegations_recues_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<EleveDelegue>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT DISTINCT e.id, e.prenom, e.nom FROM ent_inc_delegation d
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.delegue_user_id = $2 AND d.revoquee_le IS NULL ORDER BY 2, 3")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut v = Vec::new();
        for (eleve_id, prenom, nom) in eleves {
            if !self.inclusion_lecteur_delegue(etab, acteur, role, eleve_id).await? {
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let visible: bool = sqlx::query_scalar(
                "SELECT coalesce(bool_or(nature_visible), false) FROM ent_inc_delegation
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND delegue_user_id = $3 AND revoquee_le IS NULL
                    AND fin >= ent_aujourdhui_etab($1)")
                .bind(etab).bind(eleve_id).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            let mut convocations = sqlx::query_as::<_, ConvocationDeleguee>(
                "SELECT r.nature, r.jour, r.heure, r.lieu, r.statut FROM ent_inc_reunion r
                  WHERE r.etablissement_id = $1 AND r.eleve_id = $2
                    AND EXISTS (SELECT 1 FROM ent_inc_reunion_participant p
                                 WHERE p.etablissement_id = r.etablissement_id AND p.reunion_id = r.id
                                   AND p.retire_le IS NULL AND p.qualite = 'famille')
                  ORDER BY r.jour DESC LIMIT 50")
                .bind(etab).bind(eleve_id).fetch_all(&mut *tx).await.map_err(db)?;
            for c in &mut convocations {
                c.nature = libelle_nature(&c.nature, visible).to_string();
            }
            inc_tracer(&mut tx, etab, acteur, role, Some(eleve_id), "reunion", "lire").await?;
            tx.commit().await.map_err(db)?;
            v.push(EleveDelegue { eleve_id, prenom, nom, convocations });
        }
        Ok(v)
    }

    pub async fn inclusion_delegation_reglage_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<ReglageDelegation, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let active = active(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(ReglageDelegation { active })
    }

    pub async fn inclusion_delegation_regler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, r: ReglageDelegation) -> Result<ReglageDelegation, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        sqlx::query("INSERT INTO ent_inc_parametre (id, etablissement_id, delegation_lecture, modifie_par) VALUES ($1, $2, $3, $4)
                     ON CONFLICT (etablissement_id) DO UPDATE SET delegation_lecture = $3, modifie_le = now(), modifie_par = $4")
            .bind(Uuid::new_v4()).bind(etab).bind(r.active).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "parametre", "modifier").await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}
