//! Socle 46, lot DEM11 : vote de séance sur tablette ou à distance. **Éteint par défaut** : la variable de
//! plateforme `ENT_VOTE_SEANCE=1` l'allume, sur décision de Florian. Sans elle, la saisie manuelle du résultat
//! reste le seul chemin.
//!
//! Chaque membre présent vote pour son mandat et pour les procurations qu'il porte. En vote secret, l'émargement
//! dit qui a voté et les bulletins ne portent aucun mandat (un administrateur de base pourrait cependant
//! rapprocher les écritures). La clôture reporte les totaux dans le vote de séance ordinaire : mêmes contrôles de
//! quorum, même délibération.

use ent_auth::Action;
use serde::Serialize;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::seances_instances::{enregistrer_vote, DeliberationVue, Voter};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Variable de plateforme : absente ou différente de `1`, le vote sur tablette n'existe pas.
pub fn vote_seance_actif() -> bool {
    std::env::var("ENT_VOTE_SEANCE").is_ok_and(|v| v == "1")
}

#[derive(Debug, Clone, Serialize)]
pub struct ScrutinSeance {
    pub id: Uuid,
    pub point_id: Uuid,
    pub intitule: String,
    pub instance_libelle: String,
    pub secret: bool,
    pub votants: u32,
    pub attendus: u32,
    /// Voix que je peux encore exprimer (la mienne et mes procurations).
    pub mes_voix: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoteSeanceEtat {
    pub actif: bool,
    pub scrutins: Vec<ScrutinSeance>,
}

fn exiger_actif(essai: bool) -> Result<(), EntDbError> {
    if essai || vote_seance_actif() {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "le vote sur tablette n'est pas activé",
        ))
    }
}

/// Mandats qui votent à ce point : présents et pas repartis, ou représentés (porteur présent), non déportés, voix délibérative ; avec
/// le compte qui exprime chaque voix (celui de l'élève pour un élève élu).
async fn voix_attendues(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    point: Uuid,
) -> Result<Vec<(Uuid, Option<Uuid>)>, EntDbError> {
    sqlx::query_as(
        "SELECT m.id, COALESCE(porteur.user_id, ec.user_id) FROM ent_seance_presence pr
           JOIN ent_mandat m ON m.etablissement_id = pr.etablissement_id AND m.id = pr.mandat_id
           JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id AND g.voix = 'deliberative'
           JOIN ent_mandat mp ON mp.etablissement_id = pr.etablissement_id AND mp.id = COALESCE(pr.represente_par, pr.mandat_id)
           JOIN ent_personne porteur ON porteur.etablissement_id = mp.etablissement_id AND porteur.id = mp.personne_id
           LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = porteur.etablissement_id AND ec.eleve_id = porteur.eleve_id
          WHERE pr.etablissement_id = $1 AND pr.seance_id = $2
            AND ((pr.statut = 'present' AND pr.parti_a IS NULL) OR (pr.statut = 'represente' AND EXISTS (SELECT 1 FROM ent_seance_presence p2
                  WHERE p2.etablissement_id = pr.etablissement_id AND p2.seance_id = pr.seance_id AND p2.mandat_id = pr.represente_par AND p2.statut = 'present' AND p2.parti_a IS NULL)))
            AND NOT EXISTS (SELECT 1 FROM ent_seance_deport d WHERE d.etablissement_id = pr.etablissement_id AND d.point_id = $3 AND d.mandat_id = pr.mandat_id)",
    )
    .bind(etab)
    .bind(seance)
    .bind(point)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn deja(conn: &mut PgConnection, etab: Uuid, scrutin: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    let r: Vec<(Uuid,)> = sqlx::query_as("SELECT mandat_id FROM ent_seance_scrutin_emargement WHERE etablissement_id = $1 AND scrutin_id = $2")
        .bind(etab)
        .bind(scrutin)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(r.into_iter().map(|x| x.0).collect())
}

async fn scrutins(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Option<Uuid>,
) -> Result<Vec<(ScrutinSeance, Vec<(Uuid, Option<Uuid>)>, Vec<Uuid>)>, EntDbError> {
    let lignes = sqlx::query(
        "SELECT sc.id, sc.seance_id, sc.point_id, sc.secret, p.intitule, i.libelle FROM ent_seance_scrutin sc
           JOIN ent_seance s ON s.etablissement_id = sc.etablissement_id AND s.id = sc.seance_id
           JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id
           JOIN ent_seance_point p ON p.etablissement_id = sc.etablissement_id AND p.id = sc.point_id
          WHERE sc.etablissement_id = $1 AND sc.etat = 'ouvert' AND ($2::uuid IS NULL OR sc.seance_id = $2) ORDER BY sc.ouvert_le",
    )
    .bind(etab)
    .bind(seance)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for l in lignes {
        let id: Uuid = l.get("id");
        let point: Uuid = l.get("point_id");
        let attendues = voix_attendues(conn, etab, l.get("seance_id"), point).await?;
        let faits = deja(conn, etab, id).await?;
        out.push((
            ScrutinSeance {
                id,
                point_id: point,
                intitule: l.get("intitule"),
                instance_libelle: l.get("libelle"),
                secret: l.get("secret"),
                votants: faits.len() as u32,
                attendus: attendues.len() as u32,
                mes_voix: 0,
            },
            attendues,
            faits,
        ));
    }
    Ok(out)
}

impl PgEnt {
    pub(crate) async fn vote_seance_ouvrir_avec(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        point_id: Uuid,
        secret: bool,
        essai: bool,
    ) -> Result<Uuid, EntDbError> {
        exiger_actif(essai)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(Uuid, String, String, bool)> = sqlx::query_as(
            "SELECT p.seance_id, p.nature, s.etat, EXISTS (SELECT 1 FROM ent_vote v WHERE v.etablissement_id = p.etablissement_id AND v.point_id = p.id)
               FROM ent_seance_point p JOIN ent_seance s ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_id
              WHERE p.etablissement_id = $1 AND p.id = $2 FOR UPDATE OF p, s",
        )
        .bind(etab)
        .bind(point_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (seance, nature, etat, vote) = p.ok_or_else(introuvable)?;
        if etat != "ouverte" || !["vote", "approbation_pv"].contains(&nature.as_str()) || vote {
            return Err(refus(
                RefusMetier::Conflit,
                "seul un point à voter, pas encore voté, d'une séance ouverte",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_seance_scrutin (id, etablissement_id, seance_id, point_id, secret, ouvert_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(seance)
            .bind(point_id)
            .bind(secret)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.is_unique_violation() => refus(RefusMetier::Conflit, "le vote de ce point est déjà ouvert"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn vote_seance_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        point_id: Uuid,
        secret: bool,
    ) -> Result<Uuid, EntDbError> {
        self.vote_seance_ouvrir_avec(etab, acteur, role, point_id, secret, false)
            .await
    }

    /// Scrutins ouverts où j'ai encore une voix à exprimer.
    pub(crate) async fn mes_votes_seance_avec(
        &self,
        etab: Uuid,
        acteur: Uuid,
        essai: bool,
    ) -> Result<VoteSeanceEtat, EntDbError> {
        if exiger_actif(essai).is_err() {
            return Ok(VoteSeanceEtat {
                actif: false,
                scrutins: Vec::new(),
            });
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut out = Vec::new();
        for (mut s, attendues, faits) in scrutins(&mut tx, etab, None).await? {
            s.mes_voix = attendues
                .iter()
                .filter(|(m, u)| *u == Some(acteur) && !faits.contains(m))
                .count() as u32;
            if s.mes_voix > 0 {
                out.push(s);
            }
        }
        Ok(VoteSeanceEtat {
            actif: true,
            scrutins: out,
        })
    }

    pub async fn mes_votes_seance(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<VoteSeanceEtat, EntDbError> {
        self.mes_votes_seance_avec(etab, acteur, false).await
    }

    /// Participation des scrutins ouverts d'une séance, pour le président (sans aucun résultat).
    pub(crate) async fn vote_seance_suivi_avec(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance: Uuid,
        essai: bool,
    ) -> Result<VoteSeanceEtat, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if exiger_actif(essai).is_err() {
            return Ok(VoteSeanceEtat {
                actif: false,
                scrutins: Vec::new(),
            });
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = scrutins(&mut tx, etab, Some(seance)).await?;
        Ok(VoteSeanceEtat {
            actif: true,
            scrutins: s.into_iter().map(|x| x.0).collect(),
        })
    }

    pub async fn vote_seance_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance: Uuid,
    ) -> Result<VoteSeanceEtat, EntDbError> {
        self.vote_seance_suivi_avec(etab, acteur, role, seance, false)
            .await
    }

    /// Mon bulletin : une voix (la mienne d'abord, puis mes procurations) par appel.
    pub(crate) async fn vote_seance_voter_avec(
        &self,
        etab: Uuid,
        acteur: Uuid,
        scrutin: Uuid,
        choix: &str,
        essai: bool,
    ) -> Result<(), EntDbError> {
        exiger_actif(essai)?;
        if !["pour", "contre", "abstention", "refus"].contains(&choix) {
            return Err(refus(RefusMetier::Invalide, "choix inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<(Uuid, Uuid, bool, String)> = sqlx::query_as("SELECT seance_id, point_id, secret, etat FROM ent_seance_scrutin WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(scrutin)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (seance, point, secret, etat) = s.ok_or_else(introuvable)?;
        if etat != "ouvert" {
            return Err(refus(RefusMetier::Conflit, "le vote est clos"));
        }
        let attendues = voix_attendues(&mut tx, etab, seance, point).await?;
        let faits = deja(&mut tx, etab, scrutin).await?;
        let Some((mandat, _)) = attendues
            .iter()
            .find(|(m, u)| *u == Some(acteur) && !faits.contains(m))
        else {
            return Err(refus(
                RefusMetier::Conflit,
                "vous n'avez plus de voix à exprimer sur ce point",
            ));
        };
        sqlx::query("INSERT INTO ent_seance_scrutin_emargement (etablissement_id, scrutin_id, mandat_id) VALUES ($1,$2,$3)")
            .bind(etab)
            .bind(scrutin)
            .bind(mandat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_seance_scrutin_bulletin (id, etablissement_id, scrutin_id, choix, mandat_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(scrutin)
            .bind(choix)
            .bind((!secret).then_some(*mandat))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn vote_seance_voter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        scrutin: Uuid,
        choix: &str,
    ) -> Result<(), EntDbError> {
        self.vote_seance_voter_avec(etab, acteur, scrutin, choix, false)
            .await
    }

    /// Abandonne un vote ouvert (quorum perdu, erreur) : ses bulletins ne comptent pas et le point redevient à voter.
    /// Permis même si la plateforme vient d'éteindre le vote : sans cela, le point resterait bloqué.
    pub async fn vote_seance_annuler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin: Uuid,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_seance_scrutin SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert'")
            .bind(etab)
            .bind(scrutin)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Conflit, "ce vote n'est pas ouvert"));
        }
        tx.commit().await.map_err(db)
    }

    /// Clôture : les totaux passent par le vote de séance ordinaire, dans la même transaction. Si celui-ci refuse
    /// (quorum perdu), rien n'est écrit et le scrutin reste ouvert.
    pub(crate) async fn vote_seance_clore_avec(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin: Uuid,
        preponderante_pour: bool,
        essai: bool,
    ) -> Result<Option<DeliberationVue>, EntDbError> {
        exiger_actif(essai)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le verrou attend les bulletins en cours d'écriture et fait passer une seule clôture.
        let s: Option<(Uuid, bool, String)> = sqlx::query_as("SELECT point_id, secret, etat FROM ent_seance_scrutin WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(scrutin)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (point, secret, etat) = s.ok_or_else(introuvable)?;
        if etat != "ouvert" {
            return Err(refus(RefusMetier::Conflit, "ce vote n'est pas ouvert"));
        }
        sqlx::query(
            "UPDATE ent_seance_scrutin SET etat = 'clos' WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(scrutin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let comptes: Vec<(String, i64)> = sqlx::query_as("SELECT choix, count(*) FROM ent_seance_scrutin_bulletin WHERE etablissement_id = $1 AND scrutin_id = $2 GROUP BY choix")
            .bind(etab)
            .bind(scrutin)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let n = |c: &str| comptes.iter().find(|x| x.0 == c).map_or(0, |x| x.1 as u32);
        let cmd = Voter {
            secret,
            pour: n("pour"),
            contre: n("contre"),
            abstentions: n("abstention"),
            refus: n("refus"),
            preponderante_pour,
            texte: None,
            nominative: false,
            portee: None,
        };
        let r = enregistrer_vote(&mut tx, etab, acteur, point, cmd).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn vote_seance_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin: Uuid,
        preponderante_pour: bool,
    ) -> Result<Option<DeliberationVue>, EntDbError> {
        self.vote_seance_clore_avec(etab, acteur, role, scrutin, preponderante_pour, false)
            .await
    }
}
