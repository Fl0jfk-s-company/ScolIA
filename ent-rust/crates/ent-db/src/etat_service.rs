//! Socle 28, lot MS9 : incidents, maintenances, exercices de restauration, et surveillance des avis d'absence.
//!
//! La console de l'opérateur écrit ; l'ENT montre à chaque établissement ce qui le touche. Un avis d'absence qui n'est pas parti
//! se voit le jour même, avec la liste des familles à appeler (R-MSE7).

use crate::internat_nuit::{db, refus};
use crate::portes::journal_mes;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_mail::OutgoingMail;
use ent_types::etat_service::*;
use sqlx::PgConnection;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;
use uuid::Uuid;

/// Délai au bout duquel un avis encore en file est tenu pour non parti.
const RETARD_MIN: i32 = 15;

type CacheBandeau = Mutex<HashMap<Uuid, (Instant, Option<BandeauService>)>>;
static BANDEAUX: LazyLock<CacheBandeau> = LazyLock::new(CacheBandeau::default);

/// « 12/12 à 21 h 30 », à l'heure de Paris.
pub fn heure_lisible(t: DateTime<Utc>, decalage: i32) -> String {
    let f =
        FixedOffset::east_opt(decalage).unwrap_or_else(|| FixedOffset::east_opt(0).expect("zéro"));
    t.with_timezone(&f).format("%d/%m à %H h %M").to_string()
}

async fn decalage(conn: &mut PgConnection) -> Result<i32, EntDbError> {
    sqlx::query_scalar("SELECT extract(epoch FROM (now() AT TIME ZONE 'Europe/Paris') - (now() AT TIME ZONE 'UTC'))::int")
        .fetch_one(conn)
        .await
        .map_err(db)
}

#[derive(sqlx::FromRow)]
struct LigneIncident {
    id: Uuid,
    titre: String,
    composant: String,
    gravite: String,
    debut_le: DateTime<Utc>,
    fin_le: Option<DateTime<Utc>>,
    compte_rendu: Option<String>,
    donnees_touchees: bool,
}

/// Incidents en cours ou clos depuis moins de 90 jours. `etab` vide : ceux de toute la plateforme (page publique).
async fn incidents(
    conn: &mut PgConnection,
    etab: Option<Uuid>,
) -> Result<Vec<Incident>, EntDbError> {
    let l: Vec<LigneIncident> = sqlx::query_as(
        "SELECT i.id, i.titre, i.composant, i.gravite, i.debut_le, i.fin_le, i.compte_rendu, i.donnees_touchees
           FROM plt_incident i
          WHERE (i.fin_le IS NULL OR i.fin_le > now() - interval '90 days')
            AND (i.pour_tous OR ($1::uuid IS NOT NULL
                 AND EXISTS (SELECT 1 FROM plt_incident_etab x WHERE x.incident_id = i.id AND x.etablissement_id = $1)))
          ORDER BY i.debut_le DESC, i.id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = l.iter().map(|x| x.id).collect();
    let mut points: HashMap<Uuid, Vec<PointIncident>> = HashMap::new();
    for (i, texte, le) in sqlx::query_as::<_, (Uuid, String, DateTime<Utc>)>(
        "SELECT incident_id, texte, le FROM plt_incident_point WHERE incident_id = ANY($1) ORDER BY le, id",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    {
        points.entry(i).or_default().push(PointIncident { texte, le });
    }
    Ok(l.into_iter()
        .map(|x| Incident {
            points: points.remove(&x.id).unwrap_or_default(),
            id: x.id,
            titre: x.titre,
            composant: x.composant,
            gravite: x.gravite,
            debut_le: x.debut_le,
            fin_le: x.fin_le,
            compte_rendu: x.compte_rendu,
            donnees_touchees: x.donnees_touchees,
        })
        .collect())
}

async fn maintenances(conn: &mut PgConnection) -> Result<Vec<Maintenance>, EntDbError> {
    Ok(sqlx::query_as::<_, (Uuid, String, DateTime<Utc>, DateTime<Utc>)>(
        "SELECT id, description, debut_le, fin_le FROM plt_maintenance WHERE annulee_le IS NULL AND fin_le > now() ORDER BY debut_le, id",
    )
    .fetch_all(conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|(id, description, debut_le, fin_le)| Maintenance { id, description, debut_le, fin_le })
    .collect())
}

/// Avis d'absence du jour qu'aucune famille n'a reçus hors de l'ENT, faute d'envoi. Un avis annulé, ou gardé pour les heures calmes, n'y est pas.
async fn avis_non_partis(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Option<Uuid>,
) -> Result<AvisNonPartis, EntDbError> {
    let l: Vec<(Uuid, String, Option<String>, DateTime<Utc>, bool)> = sqlx::query_as(
        "SELECT e.id, e.nom || ' ' || e.prenom, e.classe, a.effet_le,
                NOT EXISTS (SELECT 1 FROM ent_ntf_destinataire d JOIN ent_ntf_remise r
                                    ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
                             WHERE d.etablissement_id = a.etablissement_id AND d.avis_id = a.id AND r.canal <> 'inapp'
                               AND r.statut IN ('transmise', 'remise'))
                AND (NOT EXISTS (SELECT 1 FROM ent_ntf_destinataire d WHERE d.etablissement_id = a.etablissement_id AND d.avis_id = a.id AND d.retenu)
                     OR EXISTS (SELECT 1 FROM ent_ntf_destinataire d JOIN ent_ntf_remise r
                                    ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
                             WHERE d.etablissement_id = a.etablissement_id AND d.avis_id = a.id AND r.canal <> 'inapp'
                               AND (r.statut IN ('echec_temporaire', 'echec_definitif')
                                    OR (r.statut IN ('planifiee', 'reservee') AND r.planifiee_pour < now() - make_interval(mins => $2)))))
                -- Famille déjà jointe depuis l'absence (MSE-133) : plus personne à appeler.
                AND NOT EXISTS (SELECT 1 FROM ent_asd_contact k WHERE k.etablissement_id = a.etablissement_id AND k.eleve_id = a.eleve_id
                                   AND k.issue IN ('joint', 'message_laisse') AND k.cree_le >= a.effet_le)
           FROM ent_ntf_avis a JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
          WHERE a.etablissement_id = $1 AND a.nature = 'vie_scolaire.absence_constatee' AND a.statut <> 'annule' AND a.statut <> 'gele'
            AND a.confirme_apres < now() - make_interval(mins => $2)
            AND ent_aujourdhui_etab($1, a.effet_le) = ent_aujourdhui_etab($1)
          ORDER BY a.effet_le, a.id",
    )
    .bind(etab)
    .bind(RETARD_MIN)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let avis_du_jour = l.len() as i64;
    let mut eleves: Vec<AvisNonParti> = Vec::new();
    for (eleve_id, eleve, classe, le, manque) in l {
        if manque && !eleves.iter().any(|x| x.eleve_id == eleve_id) {
            eleves.push(AvisNonParti {
                eleve_id,
                eleve,
                classe,
                le,
            });
        }
    }
    let total = eleves.len() as i64;
    // CPE référent : ses classes sont listées, les autres restent comptées pour que personne ne les croie réglées.
    let classes = match acteur {
        Some(a) => crate::assiduite_as3::classes_cpe_referent(conn, etab, a).await?,
        None => Vec::new(),
    };
    if !classes.is_empty() {
        eleves.retain(|e| {
            e.classe.as_deref().is_some_and(|c| {
                classes
                    .iter()
                    .any(|(code, libelle)| c == code || c == libelle)
            })
        });
    }
    let autres = total - eleves.len() as i64;
    Ok(AvisNonPartis {
        total,
        avis_du_jour,
        eleves,
        autres,
    })
}

impl PgEnt {
    /// Bandeau à montrer en tête de l'ENT, relu au plus toutes les trente secondes.
    pub async fn bandeau_service(&self, etab: Uuid) -> Result<Option<BandeauService>, EntDbError> {
        if let Some((t, b)) = BANDEAUX
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&etab)
        {
            if t.elapsed() < std::time::Duration::from_secs(30) {
                return Ok(b.clone());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = decalage(&mut tx).await?;
        let en_cours: Vec<Incident> = incidents(&mut tx, Some(etab))
            .await?
            .into_iter()
            .filter(|i| i.fin_le.is_none())
            .collect();
        let b = bandeau(&en_cours, &maintenances(&mut tx).await?, Utc::now(), |t| {
            heure_lisible(t, d)
        });
        BANDEAUX
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(etab, (Instant::now(), b.clone()));
        Ok(b)
    }

    /// « État du service » : ouvert à tous ; les avis non partis, à qui suit les absences.
    pub async fn etat_service(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EtatService, EntDbError> {
        let suit_absences = self
            .a_action_etablissement(etab, acteur, role, Action::NotificationsAvisVoir)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::MiseEnServiceGerer)
                .await?;
        let peut_alerter = self
            .a_action_etablissement(etab, acteur, role, Action::MiseEnServiceLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (en_cours, passes): (Vec<_>, Vec<_>) = incidents(&mut tx, Some(etab))
            .await?
            .into_iter()
            .partition(|i| i.fin_le.is_none());
        let alerte: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mes_alerte_service WHERE etablissement_id = $1 AND user_id = $2)")
            .bind(etab)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        Ok(EtatService {
            en_cours,
            passes,
            maintenances: maintenances(&mut tx).await?,
            alerte,
            peut_alerter,
            avis: if suit_absences {
                Some(avis_non_partis(&mut tx, etab, Some(acteur)).await?)
            } else {
                None
            },
        })
    }

    pub async fn alerte_service_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        oui: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if oui {
            "INSERT INTO mes_alerte_service (etablissement_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM mes_alerte_service WHERE etablissement_id = $1 AND user_id = $2"
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Console de l'opérateur ──────────────────────────────────────────────────────────────────────────────────────

    async fn etablissements(&self) -> Result<Vec<Uuid>, EntDbError> {
        etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("console_etat_service"),
        )
        .await
        .map_err(db)
    }

    /// Courriel aux personnes abonnées, à défaut au référent numérique, à défaut à la direction. Rend le nombre de courriels partis.
    async fn alerter(&self, etabs: &[Uuid], sujet: &str, corps: &str) -> Result<i64, EntDbError> {
        if !self.mailer().is_ready() {
            return Ok(0);
        }
        let mut n = 0;
        for etab in etabs {
            let mut tx = TenantTx::begin(self.pool(), *etab).await.map_err(db)?;
            let adresses: Vec<String> = sqlx::query_scalar(
                "WITH abonnes AS (SELECT user_id FROM mes_alerte_service WHERE etablissement_id = $1),
                      referent AS (SELECT referent_numerique AS user_id FROM mes_reglage WHERE etablissement_id = $1 AND referent_numerique IS NOT NULL),
                      choisis AS (SELECT user_id FROM abonnes
                                  UNION SELECT user_id FROM referent
                                  UNION SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction'
                                         AND NOT EXISTS (SELECT 1 FROM abonnes) AND NOT EXISTS (SELECT 1 FROM referent))
                 SELECT DISTINCT u.email FROM choisis c JOIN ent_membership m ON m.user_id = c.user_id AND m.etablissement_id = $1 AND m.etat = 'ouvert'
                   JOIN ent_user u ON u.id = c.user_id ORDER BY 1",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            journal_mes(&mut tx, *etab, None, "incident", sujet).await?;
            tx.commit().await.map_err(db)?;
            for to in adresses {
                let envoi = OutgoingMail {
                    to,
                    subject: sujet.into(),
                    body_text: corps.into(),
                    attachments: vec![],
                };
                n += i64::from(
                    self.mailer()
                        .send(envoi)
                        .await
                        .is_ok_and(|r| self.envoi_reussi(&r)),
                );
            }
        }
        Ok(n)
    }

    /// Ouvre un incident et prévient les établissements touchés (`etabs` vide : tous). Rend l'incident et le nombre de courriels.
    pub async fn plateforme_incident_ouvrir(
        &self,
        titre: &str,
        composant: &str,
        gravite: &str,
        texte: &str,
        etabs: &[Uuid],
    ) -> Result<(Uuid, i64), EntDbError> {
        if !COMPOSANTS.iter().any(|c| c.0 == composant) {
            return Err(refus(
                "composant : web, mobile, avis_absence, courriels, sms, documents, sauvegardes",
            ));
        }
        if !["panne", "degrade", "information"].contains(&gravite) {
            return Err(refus("gravité : panne, degrade ou information"));
        }
        let (titre, texte) = (titre.trim(), texte.trim());
        if !(5..=160).contains(&titre.chars().count())
            || !(5..=1000).contains(&texte.chars().count())
        {
            return Err(refus(
                "titre de 5 à 160 caractères, message de 5 à 1 000 caractères",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = self.pool().begin().await.map_err(db)?;
        sqlx::query("INSERT INTO plt_incident (id, titre, composant, gravite, pour_tous) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(titre)
            .bind(composant)
            .bind(gravite)
            .bind(etabs.is_empty())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for e in etabs {
            sqlx::query("INSERT INTO plt_incident_etab (incident_id, etablissement_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
                .bind(id)
                .bind(e)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        point(&mut tx, id, texte).await?;
        tx.commit().await.map_err(db)?;
        let cibles = if etabs.is_empty() {
            self.etablissements().await?
        } else {
            etabs.to_vec()
        };
        let sujet = format!("ScolIA : {}", titre);
        let secours = if composant == "avis_absence" {
            "\nEn attendant : ouvrez « État du service », la liste des familles à appeler y est tenue à jour.\n"
        } else {
            ""
        };
        let n = self
            .alerter(
                &cibles,
                &sujet,
                &format!(
                    "Bonjour,\n\n{texte}\n{secours}\nSuivi dans l'ENT, page « État du service ».\n"
                ),
            )
            .await?;
        Ok((id, n))
    }

    pub async fn plateforme_incident_point(&self, id: Uuid, texte: &str) -> Result<(), EntDbError> {
        let texte = texte.trim();
        if !(5..=1000).contains(&texte.chars().count()) {
            return Err(refus("message de 5 à 1 000 caractères"));
        }
        let mut tx = self.pool().begin().await.map_err(db)?;
        let ouvert: Option<(bool,)> =
            sqlx::query_as("SELECT fin_le IS NULL FROM plt_incident WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if !ouvert.ok_or(DomainError::NotFound)?.0 {
            return Err(refus("cet incident est clos"));
        }
        point(&mut tx, id, texte).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt avec un compte rendu. Si des données ont pu être touchées, l'établissement est invité à ouvrir une violation (27).
    pub async fn plateforme_incident_clore(
        &self,
        id: Uuid,
        compte_rendu: &str,
        donnees_touchees: bool,
    ) -> Result<i64, EntDbError> {
        let compte_rendu = compte_rendu.trim();
        if !(10..=4000).contains(&compte_rendu.chars().count()) {
            return Err(refus(
                "compte rendu de 10 à 4 000 caractères : ce qui s'est passé, ce qui change",
            ));
        }
        let l: Option<(String, bool)> = sqlx::query_as(
            "UPDATE plt_incident SET fin_le = now(), compte_rendu = $2, donnees_touchees = $3 WHERE id = $1 AND fin_le IS NULL
              RETURNING titre, pour_tous",
        )
        .bind(id)
        .bind(compte_rendu)
        .bind(donnees_touchees)
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        let (titre, tous) = l.ok_or(refus("incident inconnu ou déjà clos"))?;
        let cibles = if tous {
            self.etablissements().await?
        } else {
            sqlx::query_scalar(
                "SELECT etablissement_id FROM plt_incident_etab WHERE incident_id = $1 ORDER BY 1",
            )
            .bind(id)
            .fetch_all(self.pool())
            .await
            .map_err(db)?
        };
        let suite = if donnees_touchees {
            "\nDes données ont pu être touchées : ouvrez une violation dans « Protection des données ». Le délai de 72 heures court dès maintenant.\n"
        } else {
            ""
        };
        self.alerter(
            &cibles,
            &format!("ScolIA : rétabli, {titre}"),
            &format!("Bonjour,\n\n{compte_rendu}\n{suite}"),
        )
        .await
    }

    /// Annonce une maintenance : 48 heures avant au moins, hors des heures de cours, sauf urgence déclarée (`forcer`).
    pub async fn plateforme_maintenance_annoncer(
        &self,
        description: &str,
        debut: NaiveDateTime,
        fin: NaiveDateTime,
        forcer: bool,
    ) -> Result<(Uuid, i64), EntDbError> {
        let description = description.trim();
        if !(5..=500).contains(&description.chars().count()) {
            return Err(refus("description de 5 à 500 caractères"));
        }
        let mut tx = self.pool().begin().await.map_err(db)?;
        let ici: NaiveDateTime = sqlx::query_scalar("SELECT now() AT TIME ZONE 'Europe/Paris'")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if fin <= debut || fin - debut > Duration::hours(24) || fin <= ici {
            return Err(refus(
                "une maintenance dure 24 heures au plus et se termine dans le futur",
            ));
        }
        if let Some(m) = maintenance_mal_placee(debut, fin, ici).filter(|_| !forcer) {
            return Err(refus(m));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO plt_maintenance (id, description, debut_le, fin_le)
             VALUES ($1, $2, $3::timestamp AT TIME ZONE 'Europe/Paris', $4::timestamp AT TIME ZONE 'Europe/Paris')",
        )
        .bind(id)
        .bind(description)
        .bind(debut)
        .bind(fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let corps = format!(
            "Bonjour,\n\nMaintenance du {} au {}.\n{description}\nL'ENT peut être coupé quelques instants. Rien n'est à faire de votre côté.\n",
            debut.format("%d/%m à %H h %M"),
            fin.format("%d/%m à %H h %M")
        );
        let n = self
            .alerter(
                &self.etablissements().await?,
                "ScolIA : maintenance prévue",
                &corps,
            )
            .await?;
        Ok((id, n))
    }

    pub async fn plateforme_maintenance_annuler(&self, id: Uuid) -> Result<(), EntDbError> {
        let n = sqlx::query("UPDATE plt_maintenance SET annulee_le = now() WHERE id = $1 AND annulee_le IS NULL AND fin_le > now()")
            .bind(id)
            .execute(self.pool())
            .await
            .map_err(db)?
            .rows_affected();
        (n == 1).then_some(()).ok_or(DomainError::NotFound.into())
    }

    /// Consigne un exercice. Une restauration réussie remplit le point « Restauration testée » de chaque établissement (douze mois).
    pub async fn plateforme_exercice_pra(
        &self,
        qui: Uuid,
        fait_le: NaiveDate,
        nature: &str,
        reussi: bool,
        minutes: i32,
        constat: &str,
    ) -> Result<Uuid, EntDbError> {
        let constat = constat.trim();
        if !["restauration", "bascule", "papier"].contains(&nature)
            || !(10..=2000).contains(&constat.chars().count())
            || !(1..=10_080).contains(&minutes)
        {
            return Err(refus("nature : restauration, bascule ou papier ; constat de 10 à 2 000 caractères ; durée en minutes"));
        }
        if fait_le > domain_eleve::horloge::jour_paris() {
            return Err(refus("un exercice se consigne une fois fait"));
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO plt_exercice_pra (id, fait_le, nature, reussi, duree_minutes, constat, operateur_id)
             SELECT $1,$2,$3,$4,$5,$6, o.user_id FROM plt_operateur o WHERE o.user_id = $7 AND o.actif AND o.role = 'operateur'",
        )
        .bind(id)
        .bind(fait_le)
        .bind(nature)
        .bind(reussi)
        .bind(minutes)
        .bind(constat)
        .bind(qui)
        .execute(self.pool())
        .await
        .map_err(db)?
        .rows_affected();
        (n == 1).then_some(id).ok_or(refus(
            "intervenant inconnu ou non habilité à l'exploitation",
        ))
    }

    /// Page d'état publique, à déposer chez un autre hébergeur (R-MSE31).
    pub async fn plateforme_page_etat(&self) -> Result<String, EntDbError> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        let d = decalage(&mut tx).await?;
        let (en_cours, passes): (Vec<_>, Vec<_>) = incidents(&mut tx, None)
            .await?
            .into_iter()
            .partition(|i| i.fin_le.is_none());
        let m = maintenances(&mut tx).await?;
        Ok(page_publique(
            &en_cours,
            &m,
            &passes,
            &heure_lisible(Utc::now(), d),
            |t| heure_lisible(t, d),
        ))
    }

    /// Tableau de surveillance de l'opérateur : des nombres par établissement, jamais une personne (R-MSE28).
    pub async fn plateforme_surveiller(&self) -> Result<Vec<Surveillance>, EntDbError> {
        let mut out = Vec::new();
        for etab in self.etablissements().await? {
            // Une fiche d'établissement incomplète ne cache pas l'état des autres.
            let slug = match self.slug_etablissement(etab).await {
                Err(EntDbError::Domain(DomainError::NotFound)) => etab.to_string(),
                r => r?,
            };
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let a = avis_non_partis(&mut tx, etab, None).await?;
            let (retard, echecs): (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE statut = 'planifiee' AND planifiee_pour < now() - make_interval(mins => $2)),
                        count(*) FILTER (WHERE statut = 'echec_definitif' AND created_at > now() - interval '1 day')
                   FROM ent_ntf_remise WHERE etablissement_id = $1",
            )
            .bind(etab)
            .bind(RETARD_MIN)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            // Bascule passkey d'un établissement (MSE-224) : où en sont les comptes, sans en nommer aucun.
            let (comptes, actives, avec_passkey): (i64, i64, i64) = sqlx::query_as(&format!(
                "SELECT count(*), count(*) FILTER (WHERE {}),
                        count(*) FILTER (WHERE EXISTS (SELECT 1 FROM ent_passkey_credential k2 WHERE k2.user_id = u.id))
                   FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                  WHERE m.etablissement_id = $1 AND ent_acces_ouvert(u.id, $1)",
                crate::portes::COMPTE_ACTIVE
            ))
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            out.push(Surveillance {
                etab,
                slug,
                avis_du_jour: a.avis_du_jour,
                avis_non_partis: a.total,
                envois_en_retard: retard,
                envois_en_echec: echecs,
                comptes,
                actives,
                avec_passkey,
            });
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surveillance {
    pub etab: Uuid,
    pub slug: String,
    pub avis_du_jour: i64,
    pub avis_non_partis: i64,
    pub envois_en_retard: i64,
    pub envois_en_echec: i64,
    pub comptes: i64,
    pub actives: i64,
    pub avec_passkey: i64,
}

async fn point(conn: &mut PgConnection, incident: Uuid, texte: &str) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO plt_incident_point (id, incident_id, texte) VALUES ($1,$2,$3)")
        .bind(Uuid::new_v4())
        .bind(incident)
        .bind(texte)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heure_de_paris_ete_comme_hiver() {
        let t = DateTime::from_timestamp(1_781_000_000, 0).unwrap();
        assert_eq!(
            heure_lisible(t, 7200),
            t.with_timezone(&FixedOffset::east_opt(7200).unwrap())
                .format("%d/%m à %H h %M")
                .to_string()
        );
        assert_ne!(heure_lisible(t, 3600), heure_lisible(t, 7200));
    }
}
