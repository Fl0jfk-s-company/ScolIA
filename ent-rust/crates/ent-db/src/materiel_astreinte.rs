//! Socle 44 (migration 7480) : astreinte technique, alerte de sécurité hors horaires, accusé et relais (R-RM36).
//! ScolIA ne remplace pas les secours : les numéros d'urgence sont affichés avant l'envoi.
//!
//! Le message ne porte que la nature et le lieu : ni nom d'élève ni description. Les envois passent par la file des
//! notifications (aucun envoi direct ici). Le numéro d'une personne n'est lisible que pendant sa semaine.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc, Weekday};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::notifications::{notifier_personne_cibles, EnvoiAPlanifier};
use crate::ref_commun::{db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_repo::{interdit, texte, texte_opt, tx};

pub const NUMEROS_URGENCE: &str = "Pompiers 18 ou 112 · SAMU 15 · Police 17";
pub const KIND_ALERTE: &str = "ressources.alerte_securite";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, PartialEq)]
pub struct Reglages {
    pub astreinte: bool,
    pub relais_minutes: i32,
    pub sms_astreinte: bool,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub numeros_utiles: Option<String>,
    /// RSM-133 : rappeler un prêt de matériel en retard à l'emprunteur (et à sa famille pour un élève).
    #[serde(default = "oui")]
    pub rappels_retard: bool,
}

fn oui() -> bool {
    true
}

impl Default for Reglages {
    fn default() -> Self {
        Self {
            astreinte: false,
            relais_minutes: 15,
            sms_astreinte: false,
            heure_debut: NaiveTime::from_hms_opt(7, 30, 0).unwrap_or_default(),
            heure_fin: NaiveTime::from_hms_opt(18, 0, 0).unwrap_or_default(),
            numeros_utiles: None,
            rappels_retard: true,
        }
    }
}

pub(crate) async fn reglages_de(c: &mut PgConnection, etab: Uuid) -> Result<Reglages, EntDbError> {
    Ok(sqlx::query_as::<_, Reglages>(
        "SELECT astreinte, relais_minutes, sms_astreinte, heure_debut, heure_fin, numeros_utiles, rappels_retard
           FROM ent_materiel_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .unwrap_or_default())
}

async fn tracer(
    c: &mut PgConnection,
    etab: Uuid,
    par: Option<Uuid>,
    action: &str,
    objet: Option<Uuid>,
    detail: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_astreinte_journal (id, etablissement_id, action, objet_id, detail, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(action)
        .bind(objet)
        .bind(detail)
        .bind(par)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

/// Hors des heures de service : week-end, avant l'ouverture ou à partir de la fermeture.
pub fn hors_horaires(local: NaiveDateTime, debut: NaiveTime, fin: NaiveTime) -> bool {
    matches!(local.weekday(), Weekday::Sat | Weekday::Sun)
        || local.time() < debut
        || local.time() >= fin
}

#[derive(Debug, Clone, Deserialize)]
pub struct SemaineSaisie {
    pub agent_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[serde(default)]
    pub telephone_service: Option<String>,
    /// Échange : remplace l'astreinte qui chevauche.
    #[serde(default)]
    pub remplacer: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SemaineVue {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    /// Présent seulement pendant la semaine d'astreinte.
    pub telephone: Option<String>,
    pub sans_numero: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AgentChoix {
    pub id: Uuid,
    pub nom: String,
    pub sans_numero: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Consignes {
    pub numeros_urgence: String,
    pub numeros_utiles: Option<String>,
    pub astreinte_active: bool,
    pub de_garde: bool,
    pub relais_minutes: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AppelVue {
    pub intervention_id: Uuid,
    pub lieu: Option<String>,
    pub nature: String,
    pub envoye_le: DateTime<Utc>,
    pub accuse_le: Option<DateTime<Utc>>,
    pub relais_le: Option<DateTime<Utc>>,
    pub pour_moi: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DemandeProche {
    pub id: Uuid,
    pub lieu: String,
    pub nature: String,
    pub cree_le: DateTime<Utc>,
}

const SELECT_SEMAINE: &str = "SELECT s.id, s.agent_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS agent_nom, s.debut, s.fin,
    CASE WHEN ent_aujourdhui_etab(s.etablissement_id) BETWEEN s.debut AND s.fin THEN coalesce(s.telephone_service, p.telephone) END AS telephone,
    (coalesce(s.telephone_service, p.telephone) IS NULL) AS sans_numero
    FROM ent_astreinte_semaine s
    JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id
    JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id";

async fn directions(c: &mut PgConnection, etab: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction'
            AND COALESCE(etat, 'ouvert') = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)
}

#[allow(clippy::too_many_arguments)]
async fn avertir(
    c: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    titre: &str,
    corps: &str,
    intervention: Uuid,
    etape: u128,
    sms: bool,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    // Envoi immédiat, sans heures calmes : une alerte de sécurité n'attend pas.
    let mut cibles = vec![
        ("push".to_string(), maintenant, false),
        ("email".to_string(), maintenant, false),
    ];
    if sms {
        cibles.push(("sms".to_string(), maintenant, false));
    }
    notifier_personne_cibles(
        c,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: KIND_ALERTE,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: intervention,
            cle_dedup: format!("astreinte:{intervention}:{etape}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &[],
        },
        Uuid::from_u128(intervention.as_u128() ^ etape),
        &cibles,
    )
    .await?;
    Ok(())
}

/// Lieu ou, à défaut, catégorie du bien : jamais la description.
async fn lieu_de(
    c: &mut PgConnection,
    etab: Uuid,
    intervention: Uuid,
) -> Result<String, EntDbError> {
    sqlx::query_scalar(
        "SELECT coalesce(i.lieu_libelle, b.lieu_libelle, b.categorie, 'lieu non précisé') FROM ent_materiel_intervention i
           LEFT JOIN ent_materiel_bien b ON b.etablissement_id = i.etablissement_id AND b.id = i.bien_id
          WHERE i.etablissement_id = $1 AND i.id = $2",
    )
    .bind(etab)
    .bind(intervention)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Prévient pour une demande de sécurité (une seule fois par demande). Hors horaires avec astreinte : l'agent, puis
/// relais s'il n'accuse pas. Sinon (heures ouvrées, ou personne d'astreinte) : la direction tout de suite.
pub(crate) async fn alerter(
    c: &mut PgConnection,
    etab: Uuid,
    intervention: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let securite: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2 AND nature = 'securite')")
        .bind(etab)
        .bind(intervention)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if !securite {
        return Ok(());
    }
    let r = reglages_de(c, etab).await?;
    let local: NaiveDateTime = sqlx::query_scalar(
        "SELECT $2::timestamptz AT TIME ZONE COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris')",
    )
    .bind(etab)
    .bind(maintenant)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let hors = hors_horaires(local, r.heure_debut, r.heure_fin);
    let de_garde: Option<Uuid> = if hors && r.astreinte {
        sqlx::query_scalar(
            "SELECT p.user_id FROM ent_astreinte_semaine s
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE s.etablissement_id = $1 AND s.annulee_le IS NULL AND $2::date BETWEEN s.debut AND s.fin AND p.user_id IS NOT NULL
                AND EXISTS (SELECT 1 FROM ent_membership m WHERE m.etablissement_id = s.etablissement_id AND m.user_id = p.user_id
                              AND COALESCE(m.etat, 'ouvert') = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1)))",
        )
        .bind(etab)
        .bind(local.date())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
    } else {
        None
    };
    let motif = if de_garde.is_some() {
        "astreinte"
    } else if hors {
        "sans_astreinte"
    } else {
        "heures_ouvrees"
    };
    let relais_apres =
        de_garde.map(|_| maintenant + chrono::Duration::minutes(i64::from(r.relais_minutes)));
    let ins = sqlx::query(
        "INSERT INTO ent_astreinte_appel (id, etablissement_id, intervention_id, agent_user_id, motif, envoye_le, relais_apres)
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id, intervention_id) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(intervention)
    .bind(de_garde)
    .bind(motif)
    .bind(maintenant)
    .bind(relais_apres)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    if ins.rows_affected() == 0 {
        return Ok(());
    }
    let lieu = lieu_de(c, etab, intervention).await?;
    match de_garde {
        Some(u) => {
            let corps =
                format!("Signalement de sécurité : {lieu}. Ouvrez ScolIA et accusez réception.");
            avertir(
                c,
                etab,
                u,
                "Astreinte : sécurité",
                &corps,
                intervention,
                1,
                r.sms_astreinte,
                maintenant,
            )
            .await?;
        }
        None => {
            let corps = format!("Signalement de sécurité : {lieu}. {NUMEROS_URGENCE}.");
            for u in directions(c, etab).await? {
                avertir(
                    c,
                    etab,
                    u,
                    "Signalement de sécurité",
                    &corps,
                    intervention,
                    2,
                    r.sms_astreinte,
                    maintenant,
                )
                .await?;
            }
        }
    }
    tracer(c, etab, None, "appel", Some(intervention), Some(motif)).await
}

impl PgEnt {
    /// Alerte (si la demande est de sécurité). Appelée à l'ouverture d'une demande et par la veille.
    pub async fn materiel_astreinte_alerter(
        &self,
        etab: Uuid,
        intervention: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        alerter(&mut t, etab, intervention, maintenant).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Relaie à la direction les appels restés sans accusé après le délai. Retourne leur nombre.
    pub async fn materiel_astreinte_relais(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u32, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let echus: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_astreinte_appel SET relais_le = $2 WHERE etablissement_id = $1 AND accuse_le IS NULL
                AND relais_le IS NULL AND relais_apres <= $2 RETURNING intervention_id",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        if !echus.is_empty() {
            let sms = reglages_de(&mut t, etab).await?.sms_astreinte;
            let dirs = directions(&mut t, etab).await?;
            for i in &echus {
                let lieu = lieu_de(&mut t, etab, *i).await?;
                let corps = format!("Sans réponse de l'astreinte : {lieu}. {NUMEROS_URGENCE}.");
                for u in &dirs {
                    avertir(
                        &mut t,
                        etab,
                        *u,
                        "Astreinte sans réponse",
                        &corps,
                        *i,
                        3,
                        sms,
                        maintenant,
                    )
                    .await?;
                }
                tracer(&mut t, etab, None, "relais", Some(*i), None).await?;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(echus.len() as u32)
    }

    /// Accusé de réception par l'agent appelé ou un gestionnaire : arrête le relais. Idempotent.
    pub async fn materiel_astreinte_accuser(
        &self,
        a: &Acteur<'_>,
        intervention: Uuid,
    ) -> Result<(), EntDbError> {
        let gerer = match self.materiel_gerer(a).await {
            Ok(()) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let mut t = tx(self, a).await?;
        let (agent, accuse): (Option<Uuid>, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT agent_user_id, accuse_le FROM ent_astreinte_appel WHERE etablissement_id = $1 AND intervention_id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(intervention)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !gerer && agent != Some(a.user_id) {
            return Err(interdit());
        }
        if accuse.is_none() {
            sqlx::query("UPDATE ent_astreinte_appel SET accuse_le = now(), accuse_par_user_id = $3 WHERE etablissement_id = $1 AND intervention_id = $2")
                .bind(a.etablissement_id)
                .bind(intervention)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            tracer(
                &mut t,
                a.etablissement_id,
                Some(a.user_id),
                "accuse",
                Some(intervention),
                None,
            )
            .await?;
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Appels récents : les miens (agent d'astreinte), tous pour un gestionnaire.
    pub async fn materiel_astreinte_appels(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<AppelVue>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, AppelVue>(
            "SELECT ap.intervention_id, coalesce(i.lieu_libelle, b.lieu_libelle) AS lieu, i.nature, ap.envoye_le, ap.accuse_le, ap.relais_le,
                    coalesce(ap.agent_user_id = $2, false) AS pour_moi
               FROM ent_astreinte_appel ap
               JOIN ent_materiel_intervention i ON i.etablissement_id = ap.etablissement_id AND i.id = ap.intervention_id
               LEFT JOIN ent_materiel_bien b ON b.etablissement_id = i.etablissement_id AND b.id = i.bien_id
              WHERE ap.etablissement_id = $1 AND ($3 OR ap.agent_user_id = $2) AND ap.envoye_le > now() - interval '30 days'
              ORDER BY ap.envoye_le DESC LIMIT 200",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(gerer)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Ce que l'écran affiche avant le bouton d'envoi.
    pub async fn materiel_astreinte_consignes(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Consignes, EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let r: Reglages = reglages_de(&mut t, a.etablissement_id).await?;
        let de_garde: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_astreinte_semaine WHERE etablissement_id = $1 AND annulee_le IS NULL
                AND ent_aujourdhui_etab($1) BETWEEN debut AND fin)",
        )
        .bind(a.etablissement_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(Consignes {
            numeros_urgence: NUMEROS_URGENCE.into(),
            numeros_utiles: r.numeros_utiles,
            astreinte_active: r.astreinte,
            de_garde: r.astreinte && de_garde,
            relais_minutes: r.relais_minutes,
        })
    }

    pub async fn materiel_astreinte_reglages(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Reglages, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let r = reglages_de(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    /// La direction règle tout ; un autre gestionnaire ne change que les numéros utiles.
    pub async fn materiel_astreinte_reglages_definir(
        &self,
        a: &Acteur<'_>,
        s: Reglages,
    ) -> Result<Reglages, EntDbError> {
        self.materiel_gerer(a).await?;
        if !(5..=60).contains(&s.relais_minutes) || s.heure_debut > s.heure_fin {
            return Err(invalide());
        }
        let numeros = texte_opt(s.numeros_utiles.as_deref(), 500)?;
        let mut t = tx(self, a).await?;
        let avant = reglages_de(&mut t, a.etablissement_id).await?;
        if a.role != "direction"
            && (Reglages {
                numeros_utiles: avant.numeros_utiles.clone(),
                ..s.clone()
            }) != avant
        {
            return Err(interdit());
        }
        sqlx::query(
            "INSERT INTO ent_materiel_reglage (etablissement_id, astreinte, relais_minutes, sms_astreinte, heure_debut, heure_fin, numeros_utiles, rappels_retard)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (etablissement_id) DO UPDATE SET astreinte = $2, relais_minutes = $3, sms_astreinte = $4,
                heure_debut = $5, heure_fin = $6, numeros_utiles = $7, rappels_retard = $8, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.astreinte)
        .bind(s.relais_minutes)
        .bind(s.sms_astreinte)
        .bind(s.heure_debut)
        .bind(s.heure_fin)
        .bind(&numeros)
        .bind(s.rappels_retard)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        tracer(
            &mut t,
            a.etablissement_id,
            Some(a.user_id),
            "reglage",
            None,
            None,
        )
        .await?;
        let r = reglages_de(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn materiel_astreintes(&self, a: &Acteur<'_>) -> Result<Vec<SemaineVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, SemaineVue>(&format!(
            "{SELECT_SEMAINE} WHERE s.etablissement_id = $1 AND s.annulee_le IS NULL AND s.fin >= ent_aujourdhui_etab($1) - 7 ORDER BY s.debut LIMIT 60"
        ))
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn materiel_astreinte_agents(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<AgentChoix>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, AgentChoix>(
            "SELECT a.id, btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS nom, (p.telephone IS NULL) AS sans_numero
               FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL AND p.user_id IS NOT NULL
              ORDER BY p.nom, p.prenom LIMIT 500",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn materiel_astreinte_declarer(
        &self,
        a: &Acteur<'_>,
        s: SemaineSaisie,
    ) -> Result<SemaineVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let tel = texte_opt(s.telephone_service.as_deref(), 40)?;
        if s.fin < s.debut || (s.fin - s.debut).num_days() > 13 {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        // L'agent doit avoir un compte : sans cela, aucun appel ne peut lui parvenir.
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.id = $2 AND p.user_id IS NOT NULL)",
        )
        .bind(a.etablissement_id)
        .bind(s.agent_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        // Un verrou par établissement : deux saisies simultanées se suivent.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('astreinte:' || $1::text, 0))")
            .bind(a.etablissement_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_astreinte_semaine WHERE etablissement_id = $1 AND annulee_le IS NULL AND debut <= $3 AND fin >= $2)",
        )
        .bind(a.etablissement_id)
        .bind(s.debut)
        .bind(s.fin)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if chevauche {
            if !s.remplacer {
                return Err(crate::personnels::conflit(
                    "Quelqu'un est déjà d'astreinte sur cette période.",
                ));
            }
            sqlx::query("UPDATE ent_astreinte_semaine SET annulee_le = now() WHERE etablissement_id = $1 AND annulee_le IS NULL AND debut <= $3 AND fin >= $2")
                .bind(a.etablissement_id)
                .bind(s.debut)
                .bind(s.fin)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_astreinte_semaine (id, etablissement_id, agent_id, debut, fin, telephone_service, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(s.agent_id)
            .bind(s.debut)
            .bind(s.fin)
            .bind(&tel)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        tracer(
            &mut t,
            a.etablissement_id,
            Some(a.user_id),
            "astreinte",
            Some(id),
            None,
        )
        .await?;
        let v = sqlx::query_as::<_, SemaineVue>(&format!(
            "{SELECT_SEMAINE} WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn materiel_astreinte_annuler(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let r = sqlx::query("UPDATE ent_astreinte_semaine SET annulee_le = now() WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut t,
            a.etablissement_id,
            Some(a.user_id),
            "astreinte",
            Some(id),
            Some("annulee"),
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// S-4419 : demandes ouvertes au même endroit depuis 7 jours (doublon probable). Jamais la description.
    pub async fn materiel_demandes_proches(
        &self,
        a: &Acteur<'_>,
        lieu: &str,
    ) -> Result<Vec<DemandeProche>, EntDbError> {
        self.materiel_signaler(a).await?;
        let lieu = texte(lieu, 120)?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, DemandeProche>(
            "SELECT i.id, coalesce(i.lieu_libelle, b.lieu_libelle) AS lieu, i.nature, i.cree_le FROM ent_materiel_intervention i
               LEFT JOIN ent_materiel_bien b ON b.etablissement_id = i.etablissement_id AND b.id = i.bien_id
              WHERE i.etablissement_id = $1 AND i.etat IN ('ouverte', 'en_cours') AND i.cree_le > now() - interval '7 days'
                AND lower(btrim(coalesce(i.lieu_libelle, b.lieu_libelle))) = lower($2)
              ORDER BY i.cree_le DESC LIMIT 10",
        )
        .bind(a.etablissement_id)
        .bind(&lieu)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Veille : alertes de sécurité oubliées et relais. Idempotente.
    pub async fn materiel_veille_tache(&self) -> Result<u32, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("materiel_veille"),
        )
        .await
        .map_err(crate::notifications::db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.materiel_veille_etab(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(error = %e, "veille du matériel non exécutée"),
            }
        }
        Ok(total)
    }

    async fn materiel_veille_etab(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u32, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let oubliees: Vec<Uuid> = sqlx::query_scalar(
            "SELECT i.id FROM ent_materiel_intervention i WHERE i.etablissement_id = $1 AND i.nature = 'securite' AND i.etat = 'ouverte'
                AND i.cree_le > $2 - interval '1 day'
                AND NOT EXISTS (SELECT 1 FROM ent_astreinte_appel a WHERE a.etablissement_id = $1 AND a.intervention_id = i.id)",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        for i in &oubliees {
            self.materiel_astreinte_alerter(etab, *i, maintenant)
                .await?;
        }
        let relais = self.materiel_astreinte_relais(etab, maintenant).await?;
        Ok(oubliees.len() as u32 + relais)
    }
}
