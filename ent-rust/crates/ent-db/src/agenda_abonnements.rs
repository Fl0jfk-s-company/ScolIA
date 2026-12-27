//! Socle 19, lot AG10 : **abonnement iCal de l'agenda personnel**. Même mécanisme de jeton que l'abonnement de l'emploi du
//! temps (`edt_abonnements`) : empreinte seule en base, adresse montrée une fois, révocable, expirante, accès du compte relu
//! à chaque lecture. Le flux porte les événements et les rendez-vous du titulaire (pas les cours : flux de l'EDT).
//! **Minimisé** (R-AG7) : aucun motif, aucune description, aucun nom d'élève ; événement ou rendez-vous restreint sans titre,
//! sans lieu et sans nom.

use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use ent_types::agenda::{AbonnementAgenda, AbonnementAgendaCree};
use uuid::Uuid;

use crate::edt_abonnements::{decouper_jeton, empreinte, EvenementEdt, FluxEdt};
use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const MAX_ABONNEMENTS: i64 = 5;
const VALIDITE_JOURS: i32 = 400;
const JOURS_AVANT: i64 = 31;
const JOURS_APRES: i64 = 180;

type Ligne = (Uuid, DateTime<Utc>, DateTime<Utc>, Option<DateTime<Utc>>);

fn abonnement(l: Ligne) -> AbonnementAgenda {
    AbonnementAgenda {
        id: l.0,
        expire_le: l.1,
        cree_le: l.2,
        dernier_acces_le: l.3,
    }
}

impl PgEnt {
    /// Crée un abonnement pour le compte connecté (tout compte : l'agenda est le sien). L'adresse n'est donnée qu'une fois.
    pub async fn agenda_abonnement_creer(
        &self,
        a: &Acteur<'_>,
    ) -> Result<AbonnementAgendaCree, EntDbError> {
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let actifs: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_agenda_abonnement
              WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL AND expire_le > now()",
        )
        .bind(etab)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actifs >= MAX_ABONNEMENTS {
            return Err(conflit());
        }
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let l: Ligne = sqlx::query_as(
            "INSERT INTO ent_agenda_abonnement (id, etablissement_id, user_id, jeton_hash, expire_le)
             VALUES ($1,$2,$3,$4, now() + make_interval(days => $5::int))
             RETURNING id, expire_le, cree_le, dernier_acces_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(a.user_id)
        .bind(empreinte(&secret))
        .bind(VALIDITE_JOURS)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AbonnementAgendaCree {
            abonnement: abonnement(l),
            chemin: format!("/agenda/abonnements/flux/{}-{}.ics", etab.simple(), secret),
        })
    }

    /// Abonnements actifs du compte connecté (jamais le jeton).
    pub async fn agenda_abonnements(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<AbonnementAgenda>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let v: Vec<Ligne> = sqlx::query_as(
            "SELECT id, expire_le, cree_le, dernier_acces_le FROM ent_agenda_abonnement
              WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL AND expire_le > now()
              ORDER BY cree_le, id",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().map(abonnement).collect())
    }

    /// Révoque un abonnement du compte connecté (celui d'un autre est introuvable). Le flux cesse aussitôt.
    pub async fn agenda_abonnement_revoquer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let n = sqlx::query(
            "UPDATE ent_agenda_abonnement SET revoque_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND revoque_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Flux d'un jeton (route publique). Jeton inconnu, révoqué, expiré ou accès fermé : « introuvable ».
    pub async fn agenda_flux_par_jeton(&self, jeton: &str) -> Result<FluxEdt, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (id, user): (Uuid, Uuid) = sqlx::query_as(
            "SELECT id, user_id FROM ent_agenda_abonnement
              WHERE etablissement_id = $1 AND jeton_hash = $2 AND revoque_le IS NULL AND expire_le > now()",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let ouvert: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                AND etat = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))
                AND NOT ent_agent_acces_suspendu(user_id, etablissement_id))",
        )
        .bind(etab)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ouvert {
            return Err(introuvable());
        }
        let debut = Utc::now() - Duration::days(JOURS_AVANT);
        let fin = Utc::now() + Duration::days(JOURS_APRES);
        let fuseau: String = sqlx::query_scalar(&format!("SELECT {}", crate::agenda::tz_sql("$1")))
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let mut evenements: Vec<EvenementEdt> = Vec::new();

        type Ev = (
            Uuid,
            String,
            String,
            String,
            i32,
            NaiveDateTime,
            NaiveDateTime,
            Option<String>,
        );
        let rows: Vec<Ev> = sqlx::query_as(
            "SELECT e.id, e.titre, e.confidentialite, e.statut, e.version,
                    e.debut AT TIME ZONE 'UTC', e.fin AT TIME ZONE 'UTC', COALESCE(s.libelle, e.lieu_texte)
               FROM ent_agenda_evenement e
               LEFT JOIN ent_salle s ON s.etablissement_id = e.etablissement_id AND s.id = e.salle_id
              WHERE e.etablissement_id = $1 AND e.debut < $4 AND e.fin > $3
                AND e.statut <> 'brouillon' AND e.type_code <> 'feuille_semaine'
                AND (e.organisateur_user_id = $2 OR e.confidentialite = 'etablissement'
                     OR EXISTS (SELECT 1 FROM ent_agenda_participant p
                                 WHERE p.etablissement_id = e.etablissement_id AND p.evenement_id = e.id
                                   AND p.user_id = $2))
              ORDER BY e.debut LIMIT 1000",
        )
        .bind(etab)
        .bind(user)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id_ev, titre, confidentialite, statut, version, d, f, lieu) in rows {
            let restreint = confidentialite == "restreint";
            evenements.push(EvenementEdt {
                uid: format!("{id_ev}@scolia-agenda"),
                debut_utc: d,
                fin_utc: f,
                resume: if restreint {
                    "Événement réservé".to_string()
                } else {
                    titre
                },
                lieu: if restreint { None } else { lieu },
                annule: statut == "annule",
                sequence: u32::try_from(version - 1).unwrap_or(0),
            });
        }

        type Rdv = (
            Uuid,
            NaiveDateTime,
            NaiveDateTime,
            bool,
            i32,
            Option<String>,
            bool,
            Option<String>,
            String,
        );
        let rows: Vec<Rdv> = sqlx::query_as(
            "SELECT r.id, r.debut AT TIME ZONE 'UTC', r.fin AT TIME ZONE 'UTC', r.restreint, r.version,
                    h.display_name, r.hote_user_id = $2, COALESCE(s.libelle, r.lieu_texte), r.statut
               FROM ent_agenda_rdv r
               JOIN ent_user h ON h.id = r.hote_user_id
               LEFT JOIN ent_salle s ON s.etablissement_id = r.etablissement_id AND s.id = r.salle_id
              WHERE r.etablissement_id = $1 AND r.debut IS NOT NULL AND r.debut < $4 AND r.fin > $3
                AND r.statut IN ('confirme', 'honore', 'non_venu', 'annule')
                AND (r.hote_user_id = $2 OR EXISTS (SELECT 1 FROM ent_agenda_rdv_participant p
                      WHERE p.etablissement_id = r.etablissement_id AND p.rdv_id = r.id AND p.user_id = $2
                        AND p.retire_le IS NULL AND NOT p.informe_seulement
                        -- Un responsable écarté (lien rompu, interdiction) perd le flux comme l'écran.
                        AND (p.role <> 'responsable' OR EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique c
                              WHERE c.rubrique = 'rendez_vous' AND c.etablissement_id = $1 AND c.user_id = $2
                                AND c.eleve_id = r.eleve_id AND c.autorite_parentale))))
              ORDER BY r.debut LIMIT 1000",
        )
        .bind(etab)
        .bind(user)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id_rdv, d, f, restreint, version, hote, je_recois, lieu, statut) in rows {
            let resume = match hote {
                Some(h) if !restreint && !je_recois => format!("Rendez-vous avec {h}"),
                _ => "Rendez-vous".to_string(),
            };
            evenements.push(EvenementEdt {
                uid: format!("{id_rdv}@scolia-agenda"),
                debut_utc: d,
                fin_utc: f,
                resume,
                lieu: if restreint { None } else { lieu },
                annule: statut == "annule",
                sequence: u32::try_from(version - 1).unwrap_or(0),
            });
        }

        let rencontres: Vec<(Uuid, NaiveDateTime, NaiveDateTime)> = sqlx::query_as(
            "SELECT k.id, k.debut AT TIME ZONE 'UTC', k.fin AT TIME ZONE 'UTC' FROM ent_creneau_rdv k
              WHERE k.etablissement_id = $1 AND k.statut = 'reserve' AND k.debut < $4 AND k.fin > $3
                AND (k.enseignant_user_id = $2 OR k.reserve_par_user_id = $2)
              ORDER BY k.debut LIMIT 500",
        )
        .bind(etab)
        .bind(user)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        evenements.extend(rencontres.into_iter().map(|(id_k, d, f)| EvenementEdt {
            uid: format!("{id_k}@scolia-rencontre"),
            debut_utc: d,
            fin_utc: f,
            resume: "Rencontre parents-professeurs".to_string(),
            lieu: None,
            annule: false,
            sequence: 0,
        }));

        sqlx::query("UPDATE ent_agenda_abonnement SET dernier_acces_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FluxEdt {
            nom: "ScolIA — mon agenda".to_string(),
            fuseau,
            evenements,
        })
    }
}
