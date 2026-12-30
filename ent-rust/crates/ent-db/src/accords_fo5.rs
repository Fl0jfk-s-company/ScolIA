//! Socle 18, lot FO5 — cohérence accord ↔ usage (`docs/socles/18_FORMULAIRES.md` §14, FRM-211 à FRM-217).
//!
//! * **Déclarer** : les socles consommateurs appellent [`PgEnt::accords_declarer_usage`] pour chaque usage effectif ; le
//!   secrétariat peut aussi en saisir un à la main pour une classe (liste transmise à une association, publication…). La
//!   saisie à la main **n'enregistre pas** un usage que le verdict ne permet pas : elle rend la liste des élèves écartés.
//! * **Contrôler** : chaque usage en cours est comparé au verdict du port `verifier` (`autorise` ou `non_requis`, rien
//!   d'autre). Contrôle après une décision ou un retrait, au passage quotidien, et à la demande.
//! * **Traiter** : retirer l'usage, ou le justifier quand l'accord manque sans avoir été refusé (jamais pour un refus, un
//!   désaccord ou un élève protégé). Une incohérence se ferme seule quand l'accord est régularisé.
//!
//! Limites : aucun socle consommateur n'appelle encore le port ; les fiches fusionnées ne déplacent pas les usages (le
//! contrôle les signale alors en `inconnu`).

use crate::accords::{usage_d_image, DemandeVerification, Sujet, Verdict};
use crate::accords_service::introuvable;
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::accords_coherence::*;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub const CONTEXTES: [&str; 6] = [
    "publication_image",
    "sortie_participant",
    "transmission_association",
    "trombinoscope_famille",
    "enregistrement_visio",
    "production_publiee",
];

/// Une justification ne couvre qu'un accord **manquant** : jamais un refus, un désaccord ni une protection.
pub fn justifiable(verdict: &str) -> bool {
    matches!(
        verdict,
        "en_attente" | "expire" | "a_renouveler" | "inconnu"
    )
}

/// Usage effectif déclaré par un socle consommateur (port `declarer_usage`, §5.2).
#[derive(Debug, Clone)]
pub struct UsageEffectif {
    pub objet_code: String,
    pub usage_code: String,
    pub sujet: Sujet,
    pub contexte_type: String,
    pub contexte_id: Uuid,
    pub intitule: String,
    pub au: Option<NaiveDate>,
}

const NOM_PROTEGE: &str = "Élève protégé";

#[allow(clippy::too_many_arguments)]
async fn inserer_usage(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    (objet_id, usage_id): (Uuid, Uuid),
    sujet: Sujet,
    contexte: (&str, Uuid),
    intitule: &str,
    du: NaiveDate,
    au: Option<NaiveDate>,
) -> Result<bool, EntDbError> {
    let (eleve, personne) = match sujet {
        Sujet::Eleve(e) => (Some(e), None),
        Sujet::Personne(p) => (None, Some(p)),
    };
    let n = sqlx::query(
        "INSERT INTO ent_acc_usage_declare
            (id, etablissement_id, objet_id, usage_id, sujet_eleve_id, sujet_personne_id, contexte_type, contexte_id,
             intitule, du, au, declare_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
         ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(objet_id)
    .bind(usage_id)
    .bind(eleve)
    .bind(personne)
    .bind(contexte.0)
    .bind(contexte.1)
    .bind(intitule)
    .bind(du)
    .bind(au)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected();
    Ok(n > 0)
}

async fn usage_de(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: &str,
    usage: &str,
) -> Result<(Uuid, Uuid), EntDbError> {
    sqlx::query_as(
        "SELECT o.id, u.id FROM ent_acc_objet o
           JOIN ent_acc_usage u ON u.etablissement_id = o.etablissement_id AND u.objet_id = o.id
          WHERE o.etablissement_id = $1 AND o.code = $2 AND u.code = $3",
    )
    .bind(etab)
    .bind(objet)
    .bind(usage)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

fn valider_saisie(
    contexte_type: &str,
    intitule: &str,
    au: Option<NaiveDate>,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    if !CONTEXTES.contains(&contexte_type) {
        return Err(EntDbError::SaisieInvalide("type d'usage inconnu"));
    }
    if intitule.trim().is_empty() || intitule.trim().chars().count() > 200 {
        return Err(EntDbError::SaisieInvalide(
            "intitulé requis (200 caractères au plus)",
        ));
    }
    if au.is_some_and(|a| a < jour) {
        return Err(EntDbError::SaisieInvalide("la date de fin est passée"));
    }
    Ok(())
}

async fn publier_usage(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    usage_declare_id: Uuid,
    eleve: Option<Uuid>,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    Ok(conn
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: type_name.to_string(),
            aggregate: AggregateKind::Annonce,
            aggregate_id: usage_declare_id,
            eleve_id: eleve,
            payload: serde_json::json!({ "usage_declare_id": usage_declare_id }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?
        .id)
}

impl PgEnt {
    /// Port `declarer_usage` (FRM-211), pour les socles consommateurs après leur propre contrôle de droits : l'usage a
    /// lieu, il est enregistré même s'il n'est pas permis, et le contrôle ouvre aussitôt l'incohérence (CK-67).
    pub async fn accords_declarer_usage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        u: UsageEffectif,
    ) -> Result<(), EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        valider_saisie(&u.contexte_type, &u.intitule, u.au, jour)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids = usage_de(&mut tx, etab, &u.objet_code, &u.usage_code).await?;
        inserer_usage(
            &mut tx,
            etab,
            acteur,
            ids,
            u.sujet,
            (&u.contexte_type, u.contexte_id),
            u.intitule.trim(),
            jour,
            u.au,
        )
        .await?;
        let sujet = match u.sujet {
            Sujet::Eleve(i) | Sujet::Personne(i) => i,
        };
        self.accords_controler_conn(&mut tx, etab, Some(&u.objet_code), Some(sujet), jour)
            .await?;
        tx.commit().await.map_err(db)
    }

    /// Saisie à la main pour une classe (`autorisations.gerer`) : seuls les élèves pour qui l'usage est permis sont
    /// enregistrés ; les autres sont rendus, avec leur verdict, pour être retirés de la liste.
    pub async fn accords_declarer_classe(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DeclarerUsagesBody,
    ) -> Result<BilanDeclaration, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        valider_saisie(&d.contexte_type, &d.intitule, d.au, jour)?;
        let intitule = d.intitule.trim().to_string();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids = usage_de(&mut tx, etab, &d.objet_code, &d.usage_code).await?;
        let eleves: Vec<Uuid> =
            crate::campagnes::eleves_de_audience(&mut tx, etab, "classe", &[d.classe_id], jour)
                .await?
                .into_iter()
                .collect();
        if eleves.is_empty() {
            return Err(EntDbError::ConflitDossier("aucun élève dans cette classe"));
        }
        // Un même intitulé déjà en cours ne se double pas.
        let deja: HashSet<Uuid> = sqlx::query_scalar(
            "SELECT sujet_eleve_id FROM ent_acc_usage_declare
              WHERE etablissement_id = $1 AND usage_id = $2 AND contexte_type = $3 AND intitule = $4
                AND retire_le IS NULL AND sujet_eleve_id = ANY($5)",
        )
        .bind(etab)
        .bind(ids.1)
        .bind(&d.contexte_type)
        .bind(&intitule)
        .bind(&eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let demande = DemandeVerification {
            objet_code: d.objet_code.clone(),
            usage_code: d.usage_code.clone(),
            // Les élèves déjà déclarés sont revérifiés eux aussi : un refus survenu depuis doit ressortir.
            sujets: eleves.iter().map(|e| Sujet::Eleve(*e)).collect(),
            jour: Some(jour),
        };
        let verdicts = self.verifier_interne(&mut tx, etab, &demande).await?;
        let noms = self
            .accords_noms_eleves(&mut tx, etab, acteur, role, &eleves)
            .await?;
        let contexte = Uuid::new_v4();
        let mut bilan = BilanDeclaration {
            declares: 0,
            ecartes: Vec::new(),
        };
        for v in verdicts {
            let Sujet::Eleve(e) = v.sujet else { continue };
            if v.verdict.permet() {
                if !deja.contains(&e)
                    && inserer_usage(
                        &mut tx,
                        etab,
                        acteur,
                        ids,
                        v.sujet,
                        (&d.contexte_type, contexte),
                        &intitule,
                        jour,
                        d.au,
                    )
                    .await?
                {
                    bilan.declares += 1;
                }
            } else {
                bilan.ecartes.push(EleveEcarte {
                    eleve: noms
                        .get(&e)
                        .cloned()
                        .unwrap_or_else(|| NOM_PROTEGE.to_string()),
                    verdict: v.verdict.code().to_string(),
                });
            }
        }
        bilan.ecartes.sort_by(|a, b| a.eleve.cmp(&b.eleve));
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Incohérences que rien ne permet de justifier, quel que soit leur dernier verdict : refus en cours d'un décideur,
    /// désaccord ouvert, ou élève protégé pour une image. Une version nouvelle ou un accord désactivé rendent le
    /// verdict `inconnu` sans effacer ce refus.
    async fn accords_non_justifiables(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        jour: NaiveDate,
        incoherences: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let lignes: Vec<(Uuid, String, String, bool, bool)> = sqlx::query_as(
            "SELECT i.id, o.code, u.code,
                    EXISTS (SELECT 1 FROM (
                        SELECT DISTINCT ON (x.decideur_user_id) du.accorde
                          FROM ent_acc_decision x
                          JOIN ent_acc_decision_usage du ON du.decision_id = x.id AND du.etablissement_id = x.etablissement_id
                          JOIN ent_acc_usage us ON us.id = du.usage_id AND us.etablissement_id = du.etablissement_id
                         WHERE x.etablissement_id = d.etablissement_id AND x.objet_id = d.objet_id
                           AND COALESCE(x.sujet_eleve_id, x.sujet_personne_id)
                               = COALESCE(d.sujet_eleve_id, d.sujet_personne_id)
                           AND x.decision <> 'annulee_par_etablissement'
                           AND NOT EXISTS (SELECT 1 FROM ent_acc_decision a
                                 WHERE a.etablissement_id = x.etablissement_id AND a.annule_decision_id = x.id)
                           AND (du.usage_id = d.usage_id OR (us.code = 'reprise_ancien_module' AND du.accorde = false))
                         ORDER BY x.decideur_user_id, x.decide_le DESC, x.id DESC) r
                       WHERE NOT r.accorde)
                    OR EXISTS (SELECT 1 FROM ent_acc_desaccord k
                         WHERE k.etablissement_id = d.etablissement_id AND k.sujet_eleve_id = d.sujet_eleve_id
                           AND k.leve_le IS NULL
                           AND ((k.objet_acc_id IS NULL AND (k.objet = o.desaccord_objet
                                   OR (k.objet = 'general' AND o.desaccord_objet IS NOT NULL)))
                                OR k.objet_acc_id = d.objet_id)),
                    COALESCE(ent_eleve_confidentiel(d.etablissement_id, d.sujet_eleve_id, $3), false)
               FROM ent_acc_incoherence i
               JOIN ent_acc_usage_declare d ON d.etablissement_id = i.etablissement_id AND d.id = i.usage_declare_id
               JOIN ent_acc_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id
               JOIN ent_acc_usage u ON u.etablissement_id = d.etablissement_id AND u.id = d.usage_id
              WHERE i.etablissement_id = $1 AND i.id = ANY($2)",
        )
        .bind(etab)
        .bind(incoherences)
        .bind(jour)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter(|(_, objet, usage, refus, protege)| {
                *refus || (*protege && usage_d_image(objet, usage))
            })
            .map(|l| l.0)
            .collect())
    }

    /// Noms affichables par cet acteur (un élève caché au tiers n'est pas nommé).
    async fn accords_noms_eleves(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleves: &[Uuid],
    ) -> Result<BTreeMap<Uuid, String>, EntDbError> {
        let caches = self
            .eleves_caches_au_tiers_conn(&mut *conn, etab, acteur, role, eleves)
            .await?;
        let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(id, nom, prenom)| {
                let nom = if caches.contains(&id) {
                    NOM_PROTEGE.to_string()
                } else {
                    format!("{nom} {prenom}")
                };
                (id, nom)
            })
            .collect())
    }

    /// Re-vérification des usages en cours (FRM-213, FRM-214), dans la transaction de l'appelant.
    async fn accords_controler_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        objet_code: Option<&str>,
        sujet: Option<Uuid>,
        jour: NaiveDate,
    ) -> Result<BilanControle, EntDbError> {
        #[derive(sqlx::FromRow)]
        struct Ligne {
            id: Uuid,
            objet: String,
            usage: String,
            sujet_eleve_id: Option<Uuid>,
            sujet_personne_id: Option<Uuid>,
            declare_par_user_id: Uuid,
        }
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT d.id, o.code AS objet, u.code AS usage, d.sujet_eleve_id, d.sujet_personne_id, d.declare_par_user_id
               FROM ent_acc_usage_declare d
               JOIN ent_acc_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id
               JOIN ent_acc_usage u ON u.etablissement_id = d.etablissement_id AND u.id = d.usage_id
              WHERE d.etablissement_id = $1 AND d.retire_le IS NULL AND (d.au IS NULL OR d.au >= $2)
                AND ($3::text IS NULL OR o.code = $3)
                AND ($4::uuid IS NULL OR COALESCE(d.sujet_eleve_id, d.sujet_personne_id) = $4)
              ORDER BY d.id",
        )
        .bind(etab)
        .bind(jour)
        .bind(objet_code)
        .bind(sujet)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut bilan = BilanControle {
            examines: lignes.len() as i64,
            ..Default::default()
        };
        let mut groupes: BTreeMap<(&str, &str), Vec<(&Ligne, Sujet)>> = BTreeMap::new();
        for l in &lignes {
            let s = match (l.sujet_eleve_id, l.sujet_personne_id) {
                (Some(e), _) => Sujet::Eleve(e),
                (None, Some(p)) => Sujet::Personne(p),
                (None, None) => continue,
            };
            groupes
                .entry((l.objet.as_str(), l.usage.as_str()))
                .or_default()
                .push((l, s));
        }
        let maintenant = Utc::now();
        for ((objet, usage), membres) in groupes {
            let demande = DemandeVerification {
                objet_code: objet.to_string(),
                usage_code: usage.to_string(),
                sujets: membres.iter().map(|(_, s)| *s).collect(),
                jour: Some(jour),
            };
            let verdicts = self.verifier_interne(&mut *conn, etab, &demande).await?;
            for (l, s) in membres {
                // Sans verdict rendu : jamais « permis ».
                let v = verdicts
                    .iter()
                    .find(|v| v.sujet == s)
                    .map_or(Verdict::Inconnu, |v| v.verdict);
                if v.permet() {
                    let n = sqlx::query(
                        "UPDATE ent_acc_incoherence SET traite_le = now(), issue = 'regularise'
                          WHERE etablissement_id = $1 AND usage_declare_id = $2 AND traite_le IS NULL",
                    )
                    .bind(etab)
                    .bind(l.id)
                    .execute(&mut *conn)
                    .await
                    .map_err(db)?
                    .rows_affected();
                    bilan.regularisees += n as i64;
                    continue;
                }
                let ouverte = sqlx::query(
                    "UPDATE ent_acc_incoherence SET verdict = $3
                      WHERE etablissement_id = $1 AND usage_declare_id = $2 AND traite_le IS NULL",
                )
                .bind(etab)
                .bind(l.id)
                .bind(v.code())
                .execute(&mut *conn)
                .await
                .map_err(db)?
                .rows_affected();
                if ouverte > 0 {
                    continue;
                }
                // Déjà justifiée pour ce même verdict : pas de nouvelle alerte.
                let inseree = sqlx::query(
                    "INSERT INTO ent_acc_incoherence (id, etablissement_id, usage_declare_id, verdict)
                     SELECT $1, $2, $3, $4
                      WHERE NOT EXISTS (SELECT 1 FROM ent_acc_incoherence i
                             WHERE i.etablissement_id = $2 AND i.usage_declare_id = $3
                               AND i.issue = 'justifie' AND i.verdict = $4)
                     ON CONFLICT (etablissement_id, usage_declare_id) WHERE traite_le IS NULL DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(l.id)
                .bind(v.code())
                .execute(&mut *conn)
                .await
                .map_err(db)?
                .rows_affected();
                if inseree == 0 {
                    continue;
                }
                bilan.nouvelles += 1;
                self.accords_alerter(
                    &mut *conn,
                    etab,
                    l.id,
                    l.sujet_eleve_id,
                    l.declare_par_user_id,
                    maintenant,
                )
                .await?;
            }
        }
        Ok(bilan)
    }

    /// Événement et avis neutre à l'auteur de l'usage (ni nom d'élève, ni accord).
    async fn accords_alerter(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        usage_declare_id: Uuid,
        eleve: Option<Uuid>,
        auteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let evt = publier_usage(
            &mut *conn,
            etab,
            "autorisations.incoherence",
            usage_declare_id,
            eleve,
            auteur,
        )
        .await?;
        notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: auteur,
                kind: "accords_incoherence",
                titre: "Usage sans accord à vérifier",
                corps: "Un usage que vous avez déclaré n'est plus couvert par un accord. Ouvrez « Cohérence des accords ».",
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: usage_declare_id,
                cle_dedup: format!("acc_incoherence:{evt}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            evt,
            maintenant,
        )
        .await?;
        Ok(())
    }

    /// Contrôle d'un établissement sans acteur (passage quotidien) : rend le nombre d'incohérences nouvelles.
    pub async fn accords_coherence_passage(
        &self,
        etab: Uuid,
        jour: Option<NaiveDate>,
    ) -> Result<usize, EntDbError> {
        let jour = match jour {
            Some(j) => j,
            None => self.aujourdhui_etablissement(etab).await?,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let b = self
            .accords_controler_conn(&mut tx, etab, None, None, jour)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(b.nouvelles as usize)
    }

    /// Après une décision ou un retrait validé : re-vérification immédiate (R-FC41). Meilleur effort, le passage
    /// quotidien rattrape : un retrait ne doit jamais échouer à cause du contrôle.
    pub(crate) async fn accords_reverifier(
        &self,
        etab: Uuid,
        objet_code: &str,
        eleve: Option<Uuid>,
    ) {
        let r: Result<(), EntDbError> = async {
            let jour = self.aujourdhui_etablissement(etab).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            self.accords_controler_conn(&mut tx, etab, Some(objet_code), eleve, jour)
                .await?;
            tx.commit().await.map_err(db)
        }
        .await;
        if r.is_err() {
            tracing::warn!(%etab, "re-vérification des usages déclarés en échec");
        }
    }

    /// Contrôle à la demande (`autorisations.gerer`).
    pub async fn accords_coherence_controler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<BilanControle, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let b = self
            .accords_controler_conn(&mut tx, etab, None, None, jour)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }

    /// Tableau de cohérence (FRM-215).
    pub async fn accords_coherence(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<CoherenceDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;

        type Ouverte = (
            Uuid,
            Option<Uuid>,
            String,
            String,
            String,
            String,
            DateTime<Utc>,
        );
        let ouvertes: Vec<Ouverte> = sqlx::query_as(
            "SELECT i.id, d.sujet_eleve_id, o.libelle, u.libelle, d.intitule, i.verdict, i.detecte_le
               FROM ent_acc_incoherence i
               JOIN ent_acc_usage_declare d ON d.etablissement_id = i.etablissement_id AND d.id = i.usage_declare_id
               JOIN ent_acc_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id
               JOIN ent_acc_usage u ON u.etablissement_id = d.etablissement_id AND u.id = d.usage_id
              WHERE i.etablissement_id = $1 AND i.traite_le IS NULL AND d.retire_le IS NULL
              ORDER BY i.detecte_le, i.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        type Usage = (
            Uuid,
            Option<Uuid>,
            String,
            String,
            String,
            String,
            NaiveDate,
            Option<NaiveDate>,
        );
        let usages: Vec<Usage> = sqlx::query_as(
            "SELECT d.id, d.sujet_eleve_id, o.libelle, u.libelle, d.contexte_type, d.intitule, d.du, d.au
               FROM ent_acc_usage_declare d
               JOIN ent_acc_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id
               JOIN ent_acc_usage u ON u.etablissement_id = d.etablissement_id AND u.id = d.usage_id
              WHERE d.etablissement_id = $1 AND d.retire_le IS NULL AND (d.au IS NULL OR d.au >= $2)
              ORDER BY d.cree_le DESC, d.id LIMIT 200",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let total_usages: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_acc_usage_declare
              WHERE etablissement_id = $1 AND retire_le IS NULL AND (au IS NULL OR au >= $2)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let par_objet: Vec<(String, i64, i64, i64, Option<i64>)> = sqlx::query_as(
            "SELECT o.libelle,
                    count(DISTINCT d.id) FILTER (WHERE d.retire_le IS NULL AND (d.au IS NULL OR d.au >= $2)),
                    count(i.id) FILTER (WHERE i.traite_le IS NULL AND d.retire_le IS NULL),
                    count(i.id) FILTER (WHERE i.traite_le IS NOT NULL),
                    (avg(extract(epoch FROM (i.traite_le - i.detecte_le))) / 3600)::bigint
               FROM ent_acc_usage_declare d
               JOIN ent_acc_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id
               LEFT JOIN ent_acc_incoherence i ON i.etablissement_id = d.etablissement_id AND i.usage_declare_id = d.id
              WHERE d.etablissement_id = $1
              GROUP BY o.id, o.libelle ORDER BY o.libelle",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let choix: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT o.code, o.libelle, u.code, u.libelle FROM ent_acc_objet o
               JOIN ent_acc_usage u ON u.etablissement_id = o.etablissement_id AND u.objet_id = o.id
              WHERE o.etablissement_id = $1 AND o.actif AND o.sujet_type = 'eleve' AND u.code <> $2
              ORDER BY o.libelle, o.code, u.libelle",
        )
        .bind(etab)
        .bind(crate::accords::USAGE_REPRISE)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut objets: Vec<ObjetChoixDto> = Vec::new();
        for (code, libelle, ucode, ulibelle) in choix {
            if objets.last().is_none_or(|o| o.code != code) {
                objets.push(ObjetChoixDto {
                    code,
                    libelle,
                    usages: Vec::new(),
                });
            }
            if let Some(o) = objets.last_mut() {
                o.usages.push(UsageChoixDto {
                    code: ucode,
                    libelle: ulibelle,
                });
            }
        }

        let ids: Vec<Uuid> = ouvertes
            .iter()
            .filter_map(|l| l.1)
            .chain(usages.iter().filter_map(|l| l.1))
            .collect();
        let noms = self
            .accords_noms_eleves(&mut tx, etab, acteur, role, &ids)
            .await?;
        let ids_ouvertes: Vec<Uuid> = ouvertes.iter().map(|l| l.0).collect();
        let bloquees = self
            .accords_non_justifiables(&mut tx, etab, jour, &ids_ouvertes)
            .await?;
        let nom = |e: Option<Uuid>| {
            e.and_then(|e| noms.get(&e).cloned())
                .unwrap_or_else(|| "Personne".to_string())
        };
        Ok(CoherenceDto {
            ouvertes: ouvertes
                .into_iter()
                .map(
                    |(id, e, objet, usage, intitule, verdict, detecte_le)| IncoherenceDto {
                        id,
                        eleve: nom(e),
                        objet,
                        usage,
                        intitule,
                        justifiable: justifiable(&verdict) && !bloquees.contains(&id),
                        verdict,
                        detecte_le,
                    },
                )
                .collect(),
            usages: usages
                .into_iter()
                .map(
                    |(id, e, objet, usage, contexte_type, intitule, du, au)| UsageDeclareDto {
                        id,
                        eleve: nom(e),
                        objet,
                        usage,
                        contexte_type,
                        intitule,
                        du,
                        au,
                    },
                )
                .collect(),
            total_usages,
            par_objet: par_objet
                .into_iter()
                .map(
                    |(libelle, usages_en_cours, ouvertes, traitees, delai_moyen_heures)| {
                        CoherenceObjetDto {
                            libelle,
                            usages_en_cours,
                            ouvertes,
                            traitees,
                            delai_moyen_heures,
                        }
                    },
                )
                .collect(),
            objets,
        })
    }

    /// Retirer un usage déclaré (FRM-212, `autorisations.gerer`) : ses incohérences ouvertes sont closes.
    pub async fn accords_retirer_usage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        usage_declare_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.accords_retirer_usage_conn(&mut tx, etab, acteur, usage_declare_id)
            .await?;
        tx.commit().await.map_err(db)
    }

    async fn accords_retirer_usage_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        usage_declare_id: Uuid,
    ) -> Result<(), EntDbError> {
        let n = sqlx::query(
            "UPDATE ent_acc_usage_declare SET retire_le = now(), retire_par_user_id = $3
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(usage_declare_id)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        sqlx::query(
            "UPDATE ent_acc_incoherence SET traite_le = now(), traite_par_user_id = $3, issue = 'retire'
              WHERE etablissement_id = $1 AND usage_declare_id = $2 AND traite_le IS NULL",
        )
        .bind(etab)
        .bind(usage_declare_id)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        publier_usage(
            conn,
            etab,
            "autorisations.usage_retire",
            usage_declare_id,
            None,
            acteur,
        )
        .await?;
        Ok(())
    }

    /// Traiter une incohérence (FRM-216, `autorisations.gerer`) : `retirer` l'usage, ou `justifier` avec un motif.
    pub async fn accords_traiter_incoherence(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: TraiterIncoherenceBody,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (usage_declare_id, verdict): (Uuid, String) = sqlx::query_as(
            "SELECT usage_declare_id, verdict FROM ent_acc_incoherence
              WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        match b.issue.as_str() {
            "retirer" => {
                self.accords_retirer_usage_conn(&mut tx, etab, acteur, usage_declare_id)
                    .await?
            }
            "justifier" => {
                let jour = self.aujourdhui_etablissement(etab).await?;
                if !justifiable(&verdict)
                    || self
                        .accords_non_justifiables(&mut tx, etab, jour, &[id])
                        .await?
                        .contains(&id)
                {
                    return Err(EntDbError::ConflitDossier(
                        "cet usage ne se justifie pas : retirez-le",
                    ));
                }
                let motif = b.motif.unwrap_or_default();
                let motif = motif.trim();
                if !(5..=500).contains(&motif.chars().count()) {
                    return Err(EntDbError::SaisieInvalide(
                        "motif requis (5 à 500 caractères)",
                    ));
                }
                sqlx::query(
                    "UPDATE ent_acc_incoherence
                        SET traite_le = now(), traite_par_user_id = $3, issue = 'justifie', justification = $4
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(acteur)
                .bind(motif)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            _ => return Err(EntDbError::SaisieInvalide("issue inconnue")),
        }
        tx.commit().await.map_err(db)
    }

    /// « Où mes accords sont utilisés » (FRM-217) : les usages en cours des seuls élèves de « mes accords ».
    pub async fn accords_mes_usages(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<MonUsageDto>, EntDbError> {
        let sujets = self.accords_mes_accords(etab, user).await?;
        let eleves: Vec<Uuid> = sujets.iter().filter_map(|s| s.eleve_id).collect();
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, String, NaiveDate)> = sqlx::query_as(
            "SELECT d.sujet_eleve_id, o.libelle, u.libelle, d.intitule, d.du
               FROM ent_acc_usage_declare d
               JOIN ent_acc_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id
               JOIN ent_acc_usage u ON u.etablissement_id = d.etablissement_id AND u.id = d.usage_id
              WHERE d.etablissement_id = $1 AND d.sujet_eleve_id = ANY($2) AND d.retire_le IS NULL
                AND (d.au IS NULL OR d.au >= $3)
                -- « Mes accords » garde au parent visé par une interdiction de quoi retirer le sien : les lieux et
                -- usages de l'enfant, eux, ne lui sont pas montrés.
                AND (EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                               WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.sujet_eleve_id
                                 AND l.user_id = $4)
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte c
                               WHERE c.etablissement_id = d.etablissement_id AND c.eleve_id = d.sujet_eleve_id
                                 AND c.user_id = $4))
              ORDER BY d.sujet_eleve_id, d.du DESC, d.id",
        )
        .bind(etab)
        .bind(&eleves)
        .bind(jour)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(eleve, objet, usage, intitule, depuis)| MonUsageDto {
                prenom: sujets
                    .iter()
                    .find(|s| s.eleve_id == Some(eleve))
                    .map(|s| s.prenom.clone())
                    .unwrap_or_default(),
                objet,
                usage,
                intitule,
                depuis,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jamais_de_justification_contre_un_refus() {
        for v in ["refuse", "desaccord", "protege", "autorise"] {
            assert!(!justifiable(v), "{v}");
        }
        for v in ["en_attente", "expire", "a_renouveler", "inconnu"] {
            assert!(justifiable(v), "{v}");
        }
    }

    #[test]
    fn saisie_refusee_si_type_intitule_ou_date_incorrects() {
        let jour = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();
        assert!(valider_saisie("transmission_association", "Liste APEL", None, jour).is_ok());
        assert!(valider_saisie("autre", "Liste", None, jour).is_err());
        assert!(valider_saisie("publication_image", "  ", None, jour).is_err());
        assert!(valider_saisie("publication_image", "Site", jour.pred_opt(), jour).is_err());
    }
}
