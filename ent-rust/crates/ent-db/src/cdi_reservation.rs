//! Socle 45 (CDI), lot BIB3 (première tranche) : « mes prêts », réservations, prolongation par l'emprunteur, vue de la famille
//! (`docs/socles/45_CDI.md` §10.4, CDI-152 à CDI-156, CDI-163, CDI-164, R-CDI1, R-CDI3, R-CDI8).
//!
//! * l'emprunteur est TOUJOURS déduit de la session (`ent_personne.user_id`) : aucune route ne reçoit un identifiant de
//!   personne, donc aucun moyen de lire les lectures d'un autre (R-CDI1) ;
//! * une réservation vise une notice ; elle n'a de sens que si tous les exemplaires sont sortis ; au retour, l'exemplaire est
//!   mis de côté 7 jours pour la première réservation en attente, puis passe à la suivante ;
//! * la personne est détachée d'une réservation dès qu'elle est close (aucun historique de lecture, R-CDI2 bis) ;
//! * la famille voit des nombres et des échéances, **jamais un titre** (R-CDI3).
//!
//! Hors de ce lot (suite de BIB3) : relances graduées et avis « ta réservation est disponible » (natures du socle 8 à
//! déclarer), report des échéances pendant les vacances (R-CDI8, calendrier du socle 5), bilan au départ de l'élève, tuiles
//! du socle 29, planification quotidienne de `cdi_reservations_expirer`.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use serde::Serialize;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::cdi_pret::PretVue;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Durée de mise de côté d'un exemplaire réservé (CDI-155).
pub const JOURS_MISE_DE_COTE: i64 = 7;

#[derive(Debug, Clone, Serialize)]
pub struct ReservationVue {
    pub id: Uuid,
    pub notice_id: Uuid,
    pub titre: Option<String>,
    /// `en_attente` ou `disponible`.
    pub etat: String,
    /// Rang dans la file (1 = prochain), pour une réservation en attente.
    pub rang: Option<i64>,
    /// Fin de la mise de côté, pour une réservation disponible.
    pub expire_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesPrets {
    pub prets: Vec<PretVue>,
    pub reservations: Vec<ReservationVue>,
}

/// Vue d'une famille : des nombres et une échéance, aucun titre (R-CDI3).
#[derive(Debug, Clone, Serialize)]
pub struct PretsEnfant {
    pub en_cours: i64,
    pub en_retard: i64,
    pub prochaine_echeance: Option<NaiveDate>,
}

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

/// La personne de la session ; introuvable sinon. Un élève est reconnu par son compte d'élève : sa fiche ne porte pas
/// de `user_id` (voir `espaces_service::personne_du_compte`).
pub(crate) async fn personne_de(c: &mut PgConnection, etab: Uuid, user: Uuid) -> Result<Uuid, EntDbError> {
    let directe: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    if let Some(p) = directe {
        return Ok(p);
    }
    let eleve: Option<Uuid> =
        sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    match eleve {
        Some(_) => crate::espaces_service::personne_du_compte(c, etab, user).await,
        None => Err(introuvable()),
    }
}

pub(crate) async fn exiger_module_actif(c: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    let actif: Option<bool> =
        sqlx::query_scalar("SELECT actif FROM ent_cdi_parametres WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    if actif == Some(true) {
        Ok(())
    } else {
        Err(conflit("le CDI n'est pas ouvert dans cet établissement"))
    }
}

/// Met l'exemplaire (qui vient de redevenir disponible) de côté pour la première réservation en attente de sa notice.
/// Retourne la réservation servie, s'il y en a une. Sans effet si l'exemplaire n'est pas `disponible`.
pub(crate) async fn mettre_a_la_file(
    c: &mut PgConnection,
    etab: Uuid,
    exemplaire: Uuid,
    acteur: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Option<Uuid>, EntDbError> {
    let ex = sqlx::query("SELECT notice_id, statut FROM ent_exemplaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(exemplaire)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    let Some(ex) = ex else { return Ok(None) };
    let (Some(notice), "disponible") = (
        ex.get::<Option<Uuid>, _>("notice_id"),
        ex.get::<String, _>("statut").as_str(),
    ) else {
        return Ok(None);
    };
    let suivante: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_reservation WHERE etablissement_id = $1 AND notice_id = $2 AND etat = 'en_attente'
          ORDER BY cree_le, id LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .bind(etab)
    .bind(notice)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(res) = suivante else { return Ok(None) };
    sqlx::query(
        "UPDATE ent_reservation SET etat = 'disponible', exemplaire_id = $3, disponible_le = $4, expire_le = $5,
                version = version + 1, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(res)
    .bind(exemplaire)
    .bind(maintenant)
    .bind(maintenant + Duration::days(JOURS_MISE_DE_COTE))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query("UPDATE ent_exemplaire SET statut = 'reserve', version = version + 1, modifie_le = $4, modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(exemplaire)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    journaliser_exemplaire(
        c,
        etab,
        exemplaire,
        "statut",
        Some("disponible"),
        Some("reserve"),
        acteur,
        None,
    )
    .await?;
    Ok(Some(res))
}

/// Clôt une réservation (retirée, annulée, expirée) et détache la personne dans la même instruction.
async fn clore(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    etat: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_reservation SET etat = $3, personne_id = NULL, cloturee_le = $4, version = version + 1, modifie_le = $4
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .bind(etat)
    .bind(maintenant)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

/// Rend un exemplaire mis de côté à la circulation, puis le propose à la réservation suivante.
async fn liberer_exemplaire(
    c: &mut PgConnection,
    etab: Uuid,
    exemplaire: Uuid,
    acteur: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let n = sqlx::query(
        "UPDATE ent_exemplaire SET statut = 'disponible', version = version + 1, modifie_le = $4, modifie_par = $3
          WHERE etablissement_id = $1 AND id = $2 AND statut = 'reserve'",
    )
    .bind(etab)
    .bind(exemplaire)
    .bind(acteur)
    .bind(maintenant)
    .execute(&mut *c)
    .await
    .map_err(db)?
    .rows_affected();
    if n > 0 {
        journaliser_exemplaire(
            c,
            etab,
            exemplaire,
            "statut",
            Some("reserve"),
            Some("disponible"),
            acteur,
            None,
        )
        .await?;
        mettre_a_la_file(c, etab, exemplaire, acteur, maintenant).await?;
    }
    Ok(())
}

/// Réservation `disponible` de cette personne sur cet exemplaire, s'il y en a une (utilisée par le prêt au comptoir).
pub(crate) async fn reservation_a_retirer(
    c: &mut PgConnection,
    etab: Uuid,
    personne: Uuid,
    exemplaire: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT id FROM ent_reservation WHERE etablissement_id = $1 AND personne_id = $2 AND exemplaire_id = $3 AND etat = 'disponible' FOR UPDATE",
    )
    .bind(etab)
    .bind(personne)
    .bind(exemplaire)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)
}

pub(crate) async fn retirer_reservation(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    clore(c, etab, id, "retiree", maintenant).await
}

impl PgEnt {
    /// CDI-163 : mes prêts en cours (avec titres : ce sont les miens), mes réservations et mon rang.
    pub async fn cdi_mes_prets_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<MesPrets, EntDbError> {
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let personne = personne_de(&mut tx, etab, user).await?;
        let prets = sqlx::query(
            "SELECT p.id, p.exemplaire_id, e.code_barres, n.titre, p.ouvert_le, p.echeance, p.prolongations
               FROM ent_pret p JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
               LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE p.etablissement_id = $1 AND p.emprunteur_personne_id = $2 AND p.etat = 'ouvert' ORDER BY p.echeance, p.id",
        )
        .bind(etab)
        .bind(personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| PretVue {
            id: r.get("id"),
            exemplaire_id: r.get("exemplaire_id"),
            code_barres: r.get("code_barres"),
            titre: r.get("titre"),
            ouvert_le: r.get("ouvert_le"),
            echeance: r.get("echeance"),
            prolongations: r.get("prolongations"),
            en_retard: r.get::<NaiveDate, _>("echeance") < aujourdhui,
        })
        .collect();
        let reservations = sqlx::query(
            "SELECT r.id, r.notice_id, n.titre, r.etat, r.expire_le,
                    CASE WHEN r.etat = 'en_attente' THEN
                        (SELECT count(*) FROM ent_reservation q WHERE q.etablissement_id = r.etablissement_id AND q.notice_id = r.notice_id
                            AND q.etat = 'en_attente' AND (q.cree_le, q.id) <= (r.cree_le, r.id)) END AS rang
               FROM ent_reservation r JOIN ent_cdi_notice n ON n.etablissement_id = r.etablissement_id AND n.id = r.notice_id
              WHERE r.etablissement_id = $1 AND r.personne_id = $2 AND r.etat IN ('en_attente', 'disponible') ORDER BY r.cree_le, r.id",
        )
        .bind(etab)
        .bind(personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ReservationVue {
            id: r.get("id"),
            notice_id: r.get("notice_id"),
            titre: r.get("titre"),
            etat: r.get("etat"),
            rang: r.get("rang"),
            expire_le: r.get("expire_le"),
        })
        .collect();
        tx.commit().await.map_err(db)?;
        Ok(MesPrets {
            prets,
            reservations,
        })
    }

    /// CDI-153 : réserver une notice dont tous les exemplaires prêtables sont sortis.
    pub async fn cdi_reserver_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        notice: Uuid,
    ) -> Result<ReservationVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let personne = personne_de(&mut tx, etab, user).await?;
        let titre: String = sqlx::query_scalar("SELECT titre FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 AND etat = 'active' FOR SHARE")
            .bind(etab)
            .bind(notice)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        // Il faut une carte d'emprunteur dont la catégorie ouvre la réservation.
        let reservation_ouverte: Option<bool> = sqlx::query_scalar(
            "SELECT c.reservation FROM ent_pret_carte k JOIN ent_pret_categorie c ON c.etablissement_id = k.etablissement_id AND c.id = k.categorie_id
              WHERE k.etablissement_id = $1 AND k.personne_id = $2 AND k.revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(personne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match reservation_ouverte {
            None => {
                return Err(conflit(
                    "pas de carte d'emprunteur : passer au comptoir du CDI",
                ))
            }
            Some(false) => {
                return Err(conflit(
                    "la réservation n'est pas ouverte à votre catégorie d'emprunteur",
                ))
            }
            Some(true) => {}
        }
        // Sérialise les réservations d'une même notice : la file garde un ordre net.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("cdi-res-{etab}-{notice}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (pretables, disponibles): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE statut IN ('disponible', 'en_pret', 'reserve', 'en_reparation')),
                    count(*) FILTER (WHERE statut = 'disponible')
               FROM ent_exemplaire WHERE etablissement_id = $1 AND notice_id = $2",
        )
        .bind(etab)
        .bind(notice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if pretables == 0 {
            return Err(conflit("aucun exemplaire de ce document ne se prête"));
        }
        if disponibles > 0 {
            return Err(conflit(
                "un exemplaire est disponible : l'emprunter au comptoir",
            ));
        }
        let deja_en_main: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_pret p JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
                             WHERE p.etablissement_id = $1 AND p.emprunteur_personne_id = $2 AND p.etat = 'ouvert' AND e.notice_id = $3)",
        )
        .bind(etab)
        .bind(personne)
        .bind(notice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja_en_main {
            return Err(conflit("vous avez déjà ce document en prêt"));
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_reservation (id, etablissement_id, notice_id, personne_id) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(etab)
            .bind(notice)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if ins.rows_affected() == 0 {
            return Err(conflit("vous avez déjà réservé ce document"));
        }
        let rang: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_reservation WHERE etablissement_id = $1 AND notice_id = $2 AND etat = 'en_attente'")
            .bind(etab)
            .bind(notice)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ReservationVue {
            id,
            notice_id: notice,
            titre: Some(titre),
            etat: "en_attente".into(),
            rang: Some(rang),
            expire_le: None,
        })
    }

    /// CDI-154 : annuler sa réservation. Un exemplaire déjà mis de côté repart vers la réservation suivante.
    pub async fn cdi_reservation_annuler_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.cdi_reservation_annuler_at(etab, user, id, Utc::now())
            .await
    }

    pub async fn cdi_reservation_annuler_at(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne = personne_de(&mut tx, etab, user).await?;
        let r = sqlx::query("SELECT exemplaire_id, etat FROM ent_reservation WHERE etablissement_id = $1 AND id = $2 AND personne_id = $3 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .bind(personne)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let exemplaire: Option<Uuid> = r.get("exemplaire_id");
        let etat: String = r.get("etat");
        clore(&mut tx, etab, id, "annulee", maintenant).await?;
        if etat == "disponible" {
            if let Some(ex) = exemplaire {
                liberer_exemplaire(&mut tx, etab, ex, user, maintenant).await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// CDI-156 : les mises de côté non retirées à l'échéance expirent ; l'exemplaire passe à la réservation suivante.
    /// Lancée à la demande ou par la planification du serveur. Retourne le nombre de réservations expirées.
    pub async fn cdi_reservations_expirer(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let echues = sqlx::query(
            "SELECT id, exemplaire_id FROM ent_reservation WHERE etablissement_id = $1 AND etat = 'disponible' AND expire_le <= $2
              ORDER BY expire_le, id LIMIT 500 FOR UPDATE SKIP LOCKED",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0u64;
        for r in echues {
            let id: Uuid = r.get("id");
            clore(&mut tx, etab, id, "expiree", maintenant).await?;
            if let Some(ex) = r.get::<Option<Uuid>, _>("exemplaire_id") {
                // Pas d'acteur humain : l'exemplaire est journalisé au nom de l'établissement (identifiant nul).
                liberer_exemplaire(&mut tx, etab, ex, Uuid::nil(), maintenant).await?;
            }
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn cdi_reservations_expirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<u64, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::CdiParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.cdi_reservations_expirer(etab, Utc::now()).await
    }

    /// CDI-152 : prolonger soi-même ; refusé si la notice est réservée (CDI-151) ou si le prêt n'est pas le sien.
    pub async fn cdi_pret_prolonger_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        pret_id: Uuid,
    ) -> Result<PretVue, EntDbError> {
        let personne = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            exiger_module_actif(&mut tx, etab).await?;
            let p = personne_de(&mut tx, etab, user).await?;
            tx.commit().await.map_err(db)?;
            p
        };
        self.prolonger_interne(etab, user, pret_id, Some(personne))
            .await
    }

    /// CDI-164 : la famille voit combien de documents son enfant a en prêt et pour quand, **sans titre** (R-CDI3). Le lien
    /// actif du compte sur l'élève est vérifié ici.
    pub async fn cdi_prets_enfant_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        eleve: Uuid,
    ) -> Result<PretsEnfant, EntDbError> {
        if self.lien_parent_eleve(etab, user, eleve).await?.is_none() {
            return Err(introuvable());
        }
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        let r = sqlx::query(
            "SELECT count(*) AS en_cours, count(*) FILTER (WHERE p.echeance < $3) AS en_retard, min(p.echeance) AS prochaine
               FROM ent_pret p JOIN ent_personne pe ON pe.id = p.emprunteur_personne_id AND pe.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND pe.eleve_id = $2 AND p.etat = 'ouvert'",
        )
        .bind(etab)
        .bind(eleve)
        .bind(aujourdhui)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PretsEnfant {
            en_cours: r.get("en_cours"),
            en_retard: r.get("en_retard"),
            prochaine_echeance: r.get("prochaine"),
        })
    }
}
