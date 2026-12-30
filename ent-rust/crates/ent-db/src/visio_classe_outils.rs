//! Visio (socle 33), lots VI4, VI5 et VI10 : sous-groupes, sondage, support montré, délégués mis à part, transfert,
//! file d'attente des familles, préférences d'affichage.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::visio_classe::{maj_participation, participations, EntreeClasse, Participation};
use crate::visio_classe_acces::est_personnel;
use crate::visio_vi1::journaliser;
use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_visio::port::ServeurMedia;
use ent_visio::regles::nom_media;
use ent_visio::{Contexte, RoleSalle};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

const SOUS_GROUPES_MAX: usize = 30;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SousGroupeVisio {
    pub id: Uuid,
    pub rang: i16,
    pub fin_prevue: DateTime<Utc>,
    pub membres: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SondageVisio {
    pub id: Uuid,
    pub question: String,
    pub nominatif: bool,
    pub clos: bool,
    /// (rang, libellé, nombre de réponses). Les nombres ne sont donnés à un participant qu'une fois le sondage clos.
    pub options: Vec<(i16, String, Option<i64>)>,
    /// Qui a répondu quoi : hôte seulement, et seulement si le sondage a été annoncé nominatif.
    pub reponses: Vec<(Uuid, i16)>,
    pub ma_reponse: Option<i16>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, FromRow)]
pub struct PreferencesVisio {
    pub audio_seul: bool,
    pub camera_coupee: bool,
    pub flou_arriere_plan: bool,
    pub agrandir_partage: bool,
    pub epingler_interprete: bool,
    pub raccourcis_clavier: bool,
}

impl Default for PreferencesVisio {
    fn default() -> Self {
        Self {
            audio_seul: false,
            camera_coupee: false,
            flou_arriere_plan: false,
            agrandir_partage: false,
            epingler_interprete: true,
            raccourcis_clavier: true,
        }
    }
}

/// Position d'une famille dans la file d'un enseignant (VIS-259).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct AttenteRdv {
    pub devant: i64,
    pub minutes_estimees: i64,
}

impl PgEnt {
    /// Créer des sous-groupes (VIS-151) : chaque liste nomme des participants admis, jamais l'hôte. L'hôte peut entrer
    /// dans chacun (R-VI15). Un seul jeu de sous-groupes à la fois.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_sous_groupes_creer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        groupes: Vec<Vec<Uuid>>,
        duree_min: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<SousGroupeVisio>, EntDbError> {
        let (s, _, tous) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        if !matches!(s.contexte()?, Contexte::Seance | Contexte::Reunion) {
            return Err(refus("pas de sous-groupes dans ce type de salle"));
        }
        if groupes.is_empty() || groupes.len() > SOUS_GROUPES_MAX || !(1..=120).contains(&duree_min)
        {
            return Err(refus("1 à 30 sous-groupes, de 1 à 120 minutes"));
        }
        let mut vus = std::collections::HashSet::new();
        for g in &groupes {
            if g.is_empty() {
                return Err(refus("un sous-groupe a au moins une personne"));
            }
            for m in g {
                let p = tous
                    .iter()
                    .find(|p| p.qui == *m && p.admis && !p.invite)
                    .ok_or_else(introuvable)?;
                if p.role() == RoleSalle::Hote || !vus.insert(*m) {
                    return Err(refus(
                        "chaque participant est dans un seul sous-groupe, sans l'hôte",
                    ));
                }
            }
        }
        let fin = maintenant + Duration::minutes(duree_min);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (en_cours,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_visio_sous_groupe WHERE etablissement_id = $1 AND session_id = $2 AND fin IS NULL)",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours {
            return Err(conflit("rappelez d'abord les sous-groupes en cours"));
        }
        let mut res = Vec::new();
        for (i, membres) in groupes.into_iter().enumerate() {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_visio_sous_groupe (id, etablissement_id, session_id, rang, debut, fin_prevue) VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(id)
            .bind(etab)
            .bind(session_id)
            .bind(i as i16 + 1)
            .bind(maintenant)
            .bind(fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for m in &membres {
                sqlx::query("INSERT INTO ent_visio_sous_groupe_membre (etablissement_id, sous_groupe_id, personne_id) VALUES ($1,$2,$3)")
                    .bind(etab)
                    .bind(id)
                    .bind(m)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            res.push(SousGroupeVisio {
                id,
                rang: i as i16 + 1,
                fin_prevue: fin,
                membres,
            });
        }
        journaliser(
            &mut tx,
            etab,
            Some(s.salle_id),
            Some(session_id),
            Some(actor),
            "sous_groupes",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(res)
    }

    /// Entrer dans un sous-groupe (VIS-152) : ses membres, et l'hôte ou le co-hôte à volonté.
    pub async fn visio_sous_groupe_entrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
        sous_groupe_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<EntreeClasse, EntDbError> {
        let (s, moi, _) = self.visio_classe_moi(etab, session_id, actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let g: Option<(Uuid, DateTime<Utc>, bool)> = sqlx::query_as(
            "SELECT g.cle_media, g.fin_prevue, EXISTS (SELECT 1 FROM ent_visio_sous_groupe_membre m \
                 WHERE m.etablissement_id = g.etablissement_id AND m.sous_groupe_id = g.id AND m.personne_id = $4) \
               FROM ent_visio_sous_groupe g WHERE g.etablissement_id = $1 AND g.session_id = $2 AND g.id = $3 AND g.fin IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .bind(sous_groupe_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (cle, fin, membre) = g.ok_or_else(introuvable)?;
        let moderateur = matches!(moi.role(), RoleSalle::Hote | RoleSalle::Cohote);
        if !membre && !moderateur {
            return Err(introuvable());
        }
        if fin <= maintenant && !moderateur {
            return Err(conflit("le temps des sous-groupes est écoulé"));
        }
        let nom = self.visio_nom_usage(etab, actor, "Participant").await?;
        let salle = nom_media(cle);
        let jeton = self.visio_classe_jeton(&s, &moi, salle.clone(), nom, serveur, maintenant)?;
        Ok(EntreeClasse::Admis {
            session_id,
            role: moi.role(),
            nom_media: salle,
            jeton,
        })
    }

    /// Rappeler tout le monde en salle principale (VIS-153).
    pub async fn visio_sous_groupes_rappeler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, _, _) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cles: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_visio_sous_groupe SET fin = GREATEST($3, debut) WHERE etablissement_id = $1 AND session_id = $2 AND fin IS NULL \
             RETURNING cle_media",
        )
        .bind(etab)
        .bind(session_id)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(s.salle_id),
            Some(session_id),
            Some(actor),
            "sous_groupes",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        for (cle,) in cles {
            let _ = serveur.fermer(&nom_media(cle));
        }
        Ok(())
    }

    /// Lancer un sondage rapide (VIS-150) : 2 à 6 réponses, un seul ouvert à la fois.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_sondage_lancer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        question: &str,
        options: Vec<String>,
        nominatif: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.visio_classe_hote(etab, session_id, actor, role)
            .await?;
        let question = question.trim();
        let options: Vec<String> = options.iter().map(|o| o.trim().to_string()).collect();
        if question.is_empty()
            || question.chars().count() > 200
            || !(2..=6).contains(&options.len())
            || options
                .iter()
                .any(|o| o.is_empty() || o.chars().count() > 80)
        {
            return Err(refus("une question et 2 à 6 réponses courtes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_visio_sondage SET clos_le = $3 WHERE etablissement_id = $1 AND session_id = $2 AND clos_le IS NULL")
            .bind(etab)
            .bind(session_id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_visio_sondage (id, etablissement_id, session_id, question, nominatif, ouvert_le) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(session_id)
        .bind(question)
        .bind(nominatif)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, o) in options.iter().enumerate() {
            sqlx::query("INSERT INTO ent_visio_sondage_option (etablissement_id, sondage_id, rang, libelle) VALUES ($1,$2,$3,$4)")
                .bind(etab)
                .bind(id)
                .bind(i as i16 + 1)
                .bind(o)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Répondre (`rang`) ou, pour l'hôte, clore le sondage ouvert (`rang` absent).
    pub async fn visio_sondage_repondre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
        sondage_id: Uuid,
        rang: Option<i16>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (_, moi, _) = self.visio_classe_moi(etab, session_id, actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvert: Option<(Option<DateTime<Utc>>,)> = sqlx::query_as(
            "SELECT clos_le FROM ent_visio_sondage WHERE etablissement_id = $1 AND session_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(session_id)
        .bind(sondage_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert.ok_or_else(introuvable)?.0.is_some() {
            return Err(conflit("le sondage est clos"));
        }
        match rang {
            None => {
                if !matches!(moi.role(), RoleSalle::Hote | RoleSalle::Cohote) {
                    return Err(EntDbError::Forbidden);
                }
                sqlx::query("UPDATE ent_visio_sondage SET clos_le = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(sondage_id)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            Some(r) => {
                let n = sqlx::query(
                    "INSERT INTO ent_visio_sondage_reponse (etablissement_id, sondage_id, personne_id, rang) \
                     SELECT etablissement_id, sondage_id, $3, rang FROM ent_visio_sondage_option \
                      WHERE etablissement_id = $1 AND sondage_id = $2 AND rang = $4 \
                     ON CONFLICT (etablissement_id, sondage_id, personne_id) DO UPDATE SET rang = EXCLUDED.rang",
                )
                .bind(etab)
                .bind(sondage_id)
                .bind(actor)
                .bind(r)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                if n == 0 {
                    return Err(refus("réponse inconnue"));
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le dernier sondage de la session, vu par la personne.
    pub async fn visio_sondage_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
    ) -> Result<Option<SondageVisio>, EntDbError> {
        let (_, moi, _) = self.visio_classe_moi(etab, session_id, actor).await?;
        let hote = matches!(moi.role(), RoleSalle::Hote | RoleSalle::Cohote);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<(Uuid, String, bool, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, question, nominatif, clos_le FROM ent_visio_sondage WHERE etablissement_id = $1 AND session_id = $2 \
              ORDER BY ouvert_le DESC, id LIMIT 1",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((id, question, nominatif, clos)) = s else {
            return Ok(None);
        };
        let options: Vec<(i16, String, i64)> = sqlx::query_as(
            "SELECT o.rang, o.libelle, count(r.personne_id) FROM ent_visio_sondage_option o \
               LEFT JOIN ent_visio_sondage_reponse r ON r.etablissement_id = o.etablissement_id AND r.sondage_id = o.sondage_id AND r.rang = o.rang \
              WHERE o.etablissement_id = $1 AND o.sondage_id = $2 GROUP BY o.rang, o.libelle ORDER BY o.rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let reponses: Vec<(Uuid, i16)> = sqlx::query_as(
            "SELECT personne_id, rang FROM ent_visio_sondage_reponse WHERE etablissement_id = $1 AND sondage_id = $2 ORDER BY personne_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ma_reponse = reponses.iter().find(|r| r.0 == actor).map(|r| r.1);
        let voit_nombres = hote || clos.is_some();
        Ok(Some(SondageVisio {
            id,
            question,
            nominatif,
            clos: clos.is_some(),
            options: options
                .into_iter()
                .map(|(r, l, n)| (r, l, voit_nombres.then_some(n)))
                .collect(),
            reponses: if hote && nominatif {
                reponses
            } else {
                Vec::new()
            },
            ma_reponse,
        }))
    }

    /// Montrer un élément d'un espace à l'écran (VIS-145) : lecture seule. Seul un élément disponible que l'hôte a
    /// lui-même déposé, ou d'un espace dont il est membre, est accepté ; `None` retire le support.
    pub async fn visio_support_montrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        element_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.visio_classe_hote(etab, session_id, actor, role)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(e) = element_id {
            let (accessible,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_espace_element el JOIN ent_personne p ON p.etablissement_id = el.etablissement_id AND p.user_id = $3 \
                  WHERE el.etablissement_id = $1 AND el.id = $2 AND el.etat = 'disponible' AND (el.auteur_personne_id = p.id \
                     OR EXISTS (SELECT 1 FROM ent_espace_role_calcule r WHERE r.etablissement_id = el.etablissement_id AND r.espace_id = el.espace_id AND r.personne_id = p.id) \
                     OR EXISTS (SELECT 1 FROM ent_espace_membre_ajoute m WHERE m.etablissement_id = el.etablissement_id AND m.espace_id = el.espace_id AND m.personne_id = p.id)))",
            )
            .bind(etab)
            .bind(e)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !accessible {
                return Err(introuvable());
            }
        }
        sqlx::query("UPDATE ent_visio_session SET support_element_id = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(session_id)
            .bind(element_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Faire sortir les participants d'un conseil vers la salle d'attente, le temps d'un point individuel (VIS-187) :
    /// président seulement ; ils sont coupés du serveur média et réadmis un à un.
    pub async fn visio_mettre_a_part_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        personnes: Vec<Uuid>,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, moi, tous) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        if moi.role() != RoleSalle::Hote
            || !matches!(s.contexte()?, Contexte::Conseil | Contexte::Instance)
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for p in &personnes {
            let cible = tous
                .iter()
                .find(|x| x.qui == *p && x.admis)
                .ok_or_else(introuvable)?;
            if cible.role() == RoleSalle::Hote {
                return Err(refus("le président reste dans la salle"));
            }
            maj_participation(&mut tx, etab, session_id, *p, "admis_par = NULL").await?;
        }
        journaliser(
            &mut tx,
            etab,
            Some(s.salle_id),
            Some(session_id),
            Some(actor),
            "moderation",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        for p in personnes {
            let _ = serveur.retirer(&s.nom_media(), p);
        }
        Ok(())
    }

    /// Transférer un participant vers une autre salle ouverte (VIS-261) : il doit y être **attendu** ; il quitte
    /// celle-ci et entre là-bas, ou y patiente si l'hôte de l'autre salle doit l'admettre.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_transferer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        personne: Uuid,
        cible_session_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, _, tous) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        tous.iter()
            .find(|p| p.qui == personne && p.admis && !p.invite)
            .ok_or_else(introuvable)?;
        let cible = self.visio_session(etab, cible_session_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(etab)
        .bind(personne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let role_cible = r.ok_or_else(introuvable)?.0;
        let acces = self
            .visio_classe_acces(
                etab,
                personne,
                &role_cible,
                cible.contexte()?,
                cible.contexte_id,
                maintenant,
            )
            .await?;
        self.visio_classe_installer(
            etab,
            &cible,
            personne,
            &acces,
            cible.debut_prevu,
            serveur,
            maintenant,
        )
        .await?;
        // L'entrée suit les règles de la salle d'arrivée : si elle a une salle d'attente, seul son hôte admet (R-VI8).
        // Quand les deux salles ont le même hôte, le transfert vaut admission.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let presents: Vec<Participation> = participations(&mut tx, etab, cible.id).await?;
        tx.commit().await.map_err(db)?;
        let en_attente = presents.iter().any(|p| p.qui == personne && !p.admis);
        let anime_la_cible = presents.iter().any(|p| {
            p.qui == actor && p.admis && matches!(p.role(), RoleSalle::Hote | RoleSalle::Cohote)
        });
        if en_attente && anime_la_cible {
            self.visio_classe_decider_a(etab, actor, role, cible.id, personne, true, maintenant)
                .await?;
        }
        self.visio_sortir_a(etab, s.id, personne, maintenant)
            .await?;
        let _ = serveur.retirer(&s.nom_media(), personne);
        self.visio_classe_apres_depart(etab, s.id, serveur, maintenant)
            .await
    }

    /// Combien de familles passent avant la mienne, et l'attente estimée (VIS-259). Pour le parent qui a réservé.
    pub async fn visio_attente_rdv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        creneau_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<AttenteRdv, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT enseignant_user_id, debut FROM ent_creneau_rdv WHERE etablissement_id = $1 AND id = $2 \
               AND reserve_par_user_id = $3 AND statut = 'reserve'",
        )
        .bind(etab)
        .bind(creneau_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (prof, debut) = c.ok_or_else(introuvable)?;
        let (devant,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_creneau_rdv WHERE etablissement_id = $1 AND enseignant_user_id = $2 AND statut = 'reserve' \
               AND debut < $3 AND fin > $4",
        )
        .bind(etab)
        .bind(prof)
        .bind(debut)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AttenteRdv {
            devant,
            minutes_estimees: (debut - maintenant).num_minutes().max(0),
        })
    }

    /// Préférences d'affichage de la personne (VIS-143, VIS-256, VIS-257) : traitement local, données de confort.
    pub async fn visio_preferences(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<PreferencesVisio, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<PreferencesVisio> = sqlx::query_as(
            "SELECT audio_seul, camera_coupee, flou_arriere_plan, agrandir_partage, epingler_interprete, raccourcis_clavier \
               FROM ent_visio_preference WHERE etablissement_id = $1 AND personne_id = $2",
        )
        .bind(etab)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p.unwrap_or_default())
    }

    pub async fn visio_preferences_enregistrer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        p: PreferencesVisio,
    ) -> Result<(), EntDbError> {
        if est_personnel(role) {
            self.fin_exiger(etab, actor, role, ent_auth::Action::VisioEntrer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_preference (etablissement_id, personne_id, audio_seul, camera_coupee, flou_arriere_plan, \
               agrandir_partage, epingler_interprete, raccourcis_clavier) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
             ON CONFLICT (etablissement_id, personne_id) DO UPDATE SET audio_seul = EXCLUDED.audio_seul, camera_coupee = EXCLUDED.camera_coupee, \
               flou_arriere_plan = EXCLUDED.flou_arriere_plan, agrandir_partage = EXCLUDED.agrandir_partage, \
               epingler_interprete = EXCLUDED.epingler_interprete, raccourcis_clavier = EXCLUDED.raccourcis_clavier, updated_at = now()",
        )
        .bind(etab)
        .bind(actor)
        .bind(p.audio_seul)
        .bind(p.camera_coupee)
        .bind(p.flou_arriere_plan)
        .bind(p.agrandir_partage)
        .bind(p.epingler_interprete)
        .bind(p.raccourcis_clavier)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
