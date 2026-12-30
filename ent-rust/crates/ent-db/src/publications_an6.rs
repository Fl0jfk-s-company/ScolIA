//! Publications, lot AN6 (§10.3, §10.4, §14.1) : budget d'attention, avis groupé du soir, résumé hebdomadaire,
//! lettre d'information assemblée à partir des publications (puis publiée par le circuit normal : aperçu, confirmation,
//! validation, suivi).
use std::collections::BTreeSet;

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::publication::{CreerPublication, CritereAudience, PublicVise};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::publications::{charger, introuvable, PublicationVue, LU_A_JOUR};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;

const CORPS_LETTRE_MAX: usize = 8000;

/// Personnes qui ont déjà reçu leur part d'avis sur 7 jours glissants : une publication « normale » ne les dérange pas
/// (elle reste dans le fil et le résumé). Les publications importantes et les informations dues passent hors budget.
pub(crate) async fn hors_budget(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
    users: &[Uuid],
) -> Result<BTreeSet<Uuid>, EntDbError> {
    let seuil = structure::entier(conn, etab, "publications.budget_attention").await?;
    if seuil <= 0 {
        return Ok(BTreeSet::new());
    }
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT destinataire_user_id FROM ent_notification_envoi
          WHERE etablissement_id = $1 AND destinataire_user_id = ANY($2) AND source_type = 'systeme'
            AND source_id <> $3 AND cle_dedup LIKE 'pub:%' AND statut <> 'annule'
            AND created_at > now() - interval '7 days'
          GROUP BY destinataire_user_id HAVING count(DISTINCT source_id) >= $4",
    )
    .bind(etab)
    .bind(users)
    .bind(publication)
    .bind(seuil)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(u,)| u).collect())
}

/// Publication ordinaire (ni importante, ni due) : ses avis partent groupés à l'heure du soir réglée.
pub(crate) async fn regrouper_au_soir(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    if !structure::booleen(conn, etab, "publications.avis_groupe_soir").await? {
        return Ok(());
    }
    let heure = structure::parametre(conn, etab, "publications.avis_soir_heure").await?;
    let heure = heure.as_str().unwrap_or("18:00").to_string();
    sqlx::query(
        "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                    'Europe/Paris') AS tz),
              l AS (SELECT tz, ($3::timestamptz AT TIME ZONE tz) AS local FROM f),
              s AS (SELECT ((local::date + CASE WHEN local::time < $4::text::time THEN 0 ELSE 1 END)
                            + $4::text::time) AT TIME ZONE tz AS soir FROM l)
         UPDATE ent_notification_envoi e SET planifie_pour = GREATEST(e.planifie_pour, s.soir), regroupable = true
           FROM s, ent_pub_publication p
          WHERE p.etablissement_id = $1 AND p.id = $2 AND p.importance = 'normale' AND NOT p.information_due
            AND p.public_vise <> 'personnels'
            AND e.etablissement_id = $1 AND e.source_type = 'systeme' AND e.source_id = $2
            AND e.cle_dedup LIKE 'pub:%' AND e.canal <> 'sms' AND e.statut = 'en_attente'",
    )
    .bind(etab)
    .bind(publication)
    .bind(maintenant)
    .bind(&heure)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct BudgetAttention {
    pub seuil: i64,
    pub nb_destinataires: usize,
    pub nb_au_dela: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatLettre {
    pub id: Uuid,
    pub titre: String,
    pub publiee_le: DateTime<Utc>,
    pub public_vise: String,
    /// Adressée à tout l'établissement : reprise d'office. Les autres se choisissent une à une.
    pub tout_public: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssemblerLettre {
    pub titre: String,
    #[serde(default)]
    pub editorial: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Vide : toutes les publications de la période adressées à tout l'établissement.
    #[serde(default)]
    pub publications: Vec<Uuid>,
    pub public_vise: String,
    pub criteres: Vec<CritereAudience>,
}

impl PgEnt {
    /// Avant de publier : combien de destinataires ont déjà reçu leur part d'avis cette semaine.
    pub async fn pub_budget_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<BudgetAttention, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, false).await?;
        if b.auteur != user && (limite.is_some() || b.statut != "soumise") {
            return Err(introuvable());
        }
        let (a, _) = self
            .calculer_audience_pub(etab, &limite, id, b.public, &mut tx)
            .await?;
        let users: Vec<Uuid> = a
            .destinataires
            .iter()
            .map(|(u, _)| *u)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let nb_au_dela = hors_budget(&mut tx, etab, id, &users).await?.len();
        let seuil = structure::entier(&mut tx, etab, "publications.budget_attention").await?;
        Ok(BudgetAttention {
            seuil,
            nb_destinataires: users.len(),
            nb_au_dela,
        })
    }

    pub async fn pub_lettre_candidats_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CandidatLettre>, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        if au < du || (au - du).num_days() > 186 {
            return Err(EntDbError::SaisieInvalide(
                "période de la lettre : six mois au plus",
            ));
        }
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, String, DateTime<Utc>, String, bool)> = sqlx::query_as(
            "SELECT p.id, v.titre, p.publiee_le, p.public_vise,
                    EXISTS (SELECT 1 FROM ent_pub_audience_critere c WHERE c.etablissement_id = p.etablissement_id
                             AND c.publication_id = p.id AND c.sens = 'inclure' AND c.type = 'etablissement')
               FROM ent_pub_publication p
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                     AND v.numero = p.version_courante
              WHERE p.etablissement_id = $1 AND p.statut IN ('publiee', 'expiree') AND p.public_vise <> 'personnels'
                AND p.nature IN ('annonce', 'actualite', 'avis_organisation')
                AND (p.publiee_le AT TIME ZONE COALESCE((SELECT fuseau FROM ent_etablissement_parametre
                      WHERE etablissement_id = $1), 'Europe/Paris'))::date BETWEEN $2 AND $3
                AND ($4::boolean = false OR p.auteur_user_id = $5)
              ORDER BY p.publiee_le, p.id LIMIT 100",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(limite.is_some())
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, titre, publiee_le, public_vise, tout_public)| CandidatLettre {
                    id,
                    titre,
                    publiee_le,
                    public_vise,
                    tout_public,
                },
            )
            .collect())
    }

    /// Assemble un **brouillon** de lettre : rien ne part sans l'aperçu et la confirmation habituels.
    pub async fn pub_lettre_assembler_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        l: AssemblerLettre,
    ) -> Result<PublicationVue, EntDbError> {
        let public = PublicVise::parse(&l.public_vise)
            .ok_or(EntDbError::SaisieInvalide("public inconnu"))?;
        if public == PublicVise::Personnels {
            return Err(EntDbError::SaisieInvalide(
                "la lettre s'adresse aux familles ou aux élèves",
            ));
        }
        let candidats = self
            .pub_lettre_candidats_for_actor(etab, user, role, l.du, l.au)
            .await?;
        let choisies: Vec<&CandidatLettre> = candidats
            .iter()
            .filter(|c| {
                if l.publications.is_empty() {
                    c.tout_public
                } else {
                    l.publications.contains(&c.id)
                }
            })
            // La lettre ne montre à personne ce qui ne lui était pas destiné (élèves : jamais un texte « responsables »).
            .filter(|c| {
                PublicVise::parse(&c.public_vise).is_some_and(|p| {
                    (!public.touche_eleves() || p.touche_eleves())
                        && (!public.touche_responsables() || p.touche_responsables())
                })
            })
            .collect();
        if choisies.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "aucune publication de la période ne convient à ce public",
            ));
        }
        let mut corps = l
            .editorial
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        for c in choisies {
            let (texte,): (String,) = sqlx::query_as(
                "SELECT COALESCE(NULLIF(btrim(v.chapeau), ''), v.corps) FROM ent_pub_publication p
                   JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                         AND v.numero = p.version_courante
                  WHERE p.etablissement_id = $1 AND p.id = $2",
            )
            .bind(etab)
            .bind(c.id)
            .fetch_one(&mut *conn)
            .await?;
            let mut extrait: String = texte.chars().take(300).collect();
            if texte.chars().count() > 300 {
                extrait.push('…');
            }
            if !corps.is_empty() {
                corps.push_str("\n\n");
            }
            corps.push_str(&format!("— {}\n{extrait}", c.titre));
        }
        drop(conn);
        if corps.chars().count() > CORPS_LETTRE_MAX {
            return Err(EntDbError::SaisieInvalide(
                "lettre trop longue : retirer des publications ou raccourcir la période",
            ));
        }
        self.pub_creer_for_actor(
            etab,
            user,
            role,
            CreerPublication {
                etablissement_id: etab,
                auteur_user_id: user,
                nature: "lettre".into(),
                rubrique_code: None,
                titre: l.titre,
                chapeau: None,
                corps,
                public_vise: l.public_vise,
                importance: "normale".into(),
                justification_importance: None,
                criteres: l.criteres,
            },
        )
        .await
    }

    // ───────────────────────────── Résumé hebdomadaire ─────────────────────────────

    pub async fn pub_resume_preference_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let r: Option<(bool,)> =
            sqlx::query_as("SELECT desactive FROM ent_pub_resume_preference WHERE etablissement_id = $1 AND user_id = $2")
                .bind(etab)
                .bind(user)
                .fetch_optional(&mut *conn)
                .await?;
        Ok(!r.is_some_and(|(d,)| d))
    }

    /// Chacun choisit pour lui seul ; les informations dues non lues restent signalées.
    pub async fn pub_resume_preference_definir_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        recevoir: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_pub_resume_preference (etablissement_id, user_id, desactive) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET desactive = EXCLUDED.desactive, modifie_le = now()",
        )
        .bind(etab)
        .bind(user)
        .bind(!recevoir)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn pub_resume_tache(&self) -> Result<usize, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("publications_resume"),
        )
        .await?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.pub_resume_executer(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(error = %e, "résumé hebdomadaire non envoyé pour un établissement")
                }
            }
        }
        Ok(total)
    }

    /// À partir du jour et de l'heure réglés (fuseau de l'établissement) : un avis neutre par personne ayant des
    /// publications non lues de la semaine, une seule fois par semaine, jamais de résumé vide.
    pub async fn pub_resume_executer(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if !structure::booleen(&mut tx, etab, "publications.resume_actif").await? {
            return Ok(0);
        }
        let jour = structure::entier(&mut tx, etab, "publications.resume_jour").await? as i32;
        let heure = structure::parametre(&mut tx, etab, "publications.resume_heure").await?;
        let local = structure::heure_locale(&mut tx, etab, maintenant).await?;
        let heure = chrono::NaiveTime::parse_from_str(heure.as_str().unwrap_or("17:00"), "%H:%M")
            .map_err(|_| EntDbError::SaisieInvalide("heure du résumé illisible"))?;
        use chrono::Datelike;
        let isodow = local.date().weekday().number_from_monday() as i32;
        if (isodow, local.time()) < (jour, heure) {
            return Ok(0);
        }
        let semaine = local.date() - chrono::Duration::days(i64::from(isodow - 1));
        // Borné à l'heure réglée : ce qui paraît ensuite attend le résumé suivant, sans avis immédiat le week-end.
        let echeance = maintenant
            - (local - (semaine + chrono::Duration::days(i64::from(jour - 1))).and_time(heure));
        let cibles: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
            "SELECT d.user_id, count(DISTINCT p.id)
               FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                                         AND p.statut = 'publiee' AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
                                         AND p.publiee_le > $2::timestamptz - interval '7 days' AND p.publiee_le <= $2
               JOIN ent_membership m ON m.etablissement_id = d.etablissement_id AND m.user_id = d.user_id
               LEFT JOIN ent_pub_lecture l ON l.etablissement_id = p.etablissement_id AND l.publication_id = p.id
                                          AND l.user_id = d.user_id
               LEFT JOIN ent_pub_resume_preference pr ON pr.etablissement_id = d.etablissement_id AND pr.user_id = d.user_id
              WHERE d.etablissement_id = $1 AND d.retire_le IS NULL AND NOT {LU_A_JOUR}
                AND (NOT COALESCE(pr.desactive, false) OR p.information_due)
                AND (d.eleve_id IS NULL OR m.role <> 'parent' OR EXISTS (
                     SELECT 1 FROM ent_eleve_lien_annonces_sollicitable c
                      WHERE c.etablissement_id = d.etablissement_id AND c.eleve_id = d.eleve_id AND c.user_id = d.user_id))
              GROUP BY d.user_id"
        ))
        .bind(etab)
        .bind(echeance)
        .fetch_all(&mut *tx)
        .await?;
        let mut envoyes = 0;
        for (user, nb) in cibles {
            let id = Uuid::new_v4();
            let neuf = sqlx::query(
                "INSERT INTO ent_pub_resume (id, etablissement_id, user_id, semaine, nb_non_lues) VALUES ($1,$2,$3,$4,$5)
                 ON CONFLICT (etablissement_id, user_id, semaine) DO NOTHING",
            )
            .bind(id)
            .bind(etab)
            .bind(user)
            .bind(semaine)
            .bind(nb as i32)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if neuf == 0 {
                continue;
            }
            let corps = format!("{nb} information(s) de la semaine vous attendent dans l'ENT.");
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: user,
                    kind: "annonce",
                    titre: "Votre résumé de la semaine",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("pubresume:{semaine}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                id,
                maintenant,
            )
            .await?;
            envoyes += 1;
        }
        tx.commit().await?;
        Ok(envoyes)
    }
}
