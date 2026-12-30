//! Socle 38 examens, lot EX15 : cérémonie de remise (EXA-440 à 452, R-EX29, R-EX30). Migration 2774.
//!
//! - Une **cérémonie** (titre, date, lieu) : préparée → convoquée → tenue, ou annulée. Droit `examens.session_gerer`.
//! - Des **invités** (élèves). Pour un **mineur**, un titulaire donne l'**accord** pour figurer sur une liste publiée ; le **majeur**
//!   décide seul (ses parents n'ont pas la main).
//! - L'**opposition** au droit à l'image et à la publication (R-EX29) est déposée par l'élève majeur ou un titulaire du mineur,
//!   levée plus tard sans effacer l'historique. **Toute liste imprimable exclut** un élève opposé, et un mineur sans accord.
//! - **Aucun lien public** (R-EX30) : ce lot ne crée ni jeton ni URL ; la liste n'est lisible qu'authentifié, avec le droit de gestion.
//!   Le secrétariat ne voit pas pourquoi un élève est absent de la liste (seulement le nombre d'exclus).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::eleve_photo::majeur_ou_emancipe_tx;
use crate::examens_ex1::exa_evenement;
use crate::examens_ex12::{aujourdhui, lien_avec_eleve, texte_ok};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CEREMONIE_CREEE: &str = "ceremonies.creee";
    pub const CEREMONIE_CONVOQUEE: &str = "ceremonies.convoquee";
    pub const CEREMONIE_TENUE: &str = "ceremonies.tenue";
    pub const CEREMONIE_ANNULEE: &str = "ceremonies.annulee";
}

const PRESENCES: [&str; 2] = ["confirmee", "declinee"];

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleCeremonie {
    pub titre: String,
    pub lieu: Option<String>,
    pub a_lieu_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CeremonieVue {
    pub id: Uuid,
    pub titre: String,
    pub lieu: Option<String>,
    pub a_lieu_le: DateTime<Utc>,
    pub etat: String,
    pub invites: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneListe {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeImprimable {
    pub ceremonie_id: Uuid,
    pub titre: String,
    pub a_lieu_le: DateTime<Utc>,
    pub lignes: Vec<LigneListe>,
    /// Nombre d'élèves non listés (opposition ou accord manquant) ; leur identité n'est jamais rendue.
    pub non_listes: usize,
}

/// Tableau des réponses d'une cérémonie (EXA-448, la vue du secrétariat sur mobile) : des **nombres** seulement.
/// Aucune identité : un élève opposé n'est jamais désigné (R-EX29), et le motif d'une absence de la liste n'est pas rendu.
#[derive(Debug, Clone, Serialize)]
pub struct ReponsesCeremonie {
    pub ceremonie_id: Uuid,
    pub etat: String,
    pub invites: i64,
    pub confirmees: i64,
    pub declinees: i64,
    pub attendues: i64,
    /// Invités mineurs, non déclinés, dont aucun titulaire n'a encore donné l'accord de figurer sur la liste.
    pub accords_manquants: i64,
    pub oppositions: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonInvitation {
    pub ceremonie_id: Uuid,
    pub titre: String,
    pub lieu: Option<String>,
    pub a_lieu_le: DateTime<Utc>,
    pub etat: String,
    pub presence: String,
    pub accord_responsable: bool,
    pub opposition: bool,
    pub majeur: bool,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Opération impossible dans l'état actuel de la cérémonie.",
            );
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Cette opposition est déjà déposée.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

/// État d'une cérémonie, verrouillée.
async fn charger(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<String, EntDbError> {
    let r: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_exa_ceremonie WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?;
    r.ok_or_else(introuvable)
}

/// L'élève doit être invité, sinon `introuvable` (pas d'oracle).
async fn exiger_invite(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    ceremonie: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_ceremonie_invite WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3)")
        .bind(etab).bind(ceremonie).bind(eleve).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

impl PgEnt {
    /// EXA-440 : crée une cérémonie.
    pub async fn examens_ceremonie_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleCeremonie,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !texte_ok(&n.titre, 160) || n.lieu.as_deref().is_some_and(|l| !texte_ok(l, 160)) {
            return Err(refus(RefusMetier::Invalide, "Titre ou lieu invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_ceremonie (id, etablissement_id, annee_id, titre, lieu, a_lieu_le, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(annee).bind(n.titre.trim()).bind(n.lieu.as_deref().map(str::trim)).bind(n.a_lieu_le).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::CEREMONIE_CREEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_ceremonies_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CeremonieVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<String>, DateTime<Utc>, String, i64)> = sqlx::query_as(
            "SELECT c.id, c.titre, c.lieu, c.a_lieu_le, c.etat,
                    (SELECT count(*) FROM ent_exa_ceremonie_invite i WHERE i.etablissement_id = c.etablissement_id AND i.ceremonie_id = c.id)
               FROM ent_exa_ceremonie c WHERE c.etablissement_id = $1 ORDER BY c.a_lieu_le DESC, c.id LIMIT 200")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, titre, lieu, a_lieu_le, etat, invites)| CeremonieVue {
                id,
                titre,
                lieu,
                a_lieu_le,
                etat,
                invites,
            })
            .collect())
    }

    /// EXA-441 : invite des élèves (idempotent) ; rend le nombre d'invitations ajoutées.
    pub async fn examens_ceremonie_inviter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleves: Vec<Uuid>,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if eleves.is_empty() || eleves.len() > 500 {
            return Err(refus(
                RefusMetier::Invalide,
                "Entre 1 et 500 élèves à la fois.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = charger(&mut tx, etab, id).await?;
        if etat != "preparee" && etat != "convoquee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette cérémonie n'accepte plus d'invités.",
            ));
        }
        let mut n = 0;
        for e in eleves {
            n += sqlx::query("INSERT INTO ent_exa_ceremonie_invite (id, etablissement_id, ceremonie_id, eleve_id, ajoute_par) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(e).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as usize;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// EXA-442 : invite les lauréats d'un examen (résultats officiels publiés, admis), sauf les élèves qui ont une opposition vivante.
    pub async fn examens_ceremonie_inviter_laureats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        examen_code: &str,
        session_libelle: &str,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = charger(&mut tx, etab, id).await?;
        if etat != "preparee" && etat != "convoquee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette cérémonie n'accepte plus d'invités.",
            ));
        }
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT r.eleve_id FROM ent_exa_resultat_officiel r
              WHERE r.etablissement_id = $1 AND r.examen_code = $2 AND r.session_libelle = $3 AND r.publie_le IS NOT NULL
                AND r.decision IN ('admis', 'admis_apres_second_groupe')
                AND NOT EXISTS (SELECT 1 FROM ent_exa_ceremonie_opposition o WHERE o.etablissement_id = r.etablissement_id AND o.eleve_id = r.eleve_id AND o.levee_le IS NULL)
              ORDER BY r.eleve_id LIMIT 2000")
            .bind(etab).bind(examen_code).bind(session_libelle.trim()).fetch_all(&mut *tx).await.map_err(db)?;
        if eleves.is_empty() {
            return Err(refus(
                RefusMetier::Invalide,
                "Aucun lauréat publié pour cet examen et cette session.",
            ));
        }
        let mut n = 0;
        for e in eleves {
            n += sqlx::query("INSERT INTO ent_exa_ceremonie_invite (id, etablissement_id, ceremonie_id, eleve_id, ajoute_par) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(e).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as usize;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// EXA-442 : avance l'état (`convoquee`, `tenue`) ou annule (`annulee`).
    pub async fn examens_ceremonie_etat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        vers: String,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let type_name = match vers.as_str() {
            "convoquee" => types::CEREMONIE_CONVOQUEE,
            "tenue" => types::CEREMONIE_TENUE,
            "annulee" => types::CEREMONIE_ANNULEE,
            _ => return Err(refus(RefusMetier::Invalide, "État inconnu.")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = charger(&mut tx, etab, id).await?;
        let permis = matches!((etat.as_str(), vers.as_str()), ("preparee", "convoquee") | ("convoquee", "tenue") | (_, "annulee") if etat != "annulee" && etat != "tenue");
        if !permis {
            return Err(refus(
                RefusMetier::Conflit,
                "Transition impossible depuis l'état actuel.",
            ));
        }
        sqlx::query(
            "UPDATE ent_exa_ceremonie SET etat = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&vers)
        .execute(&mut *tx)
        .await
        .map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, type_name, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-443 : un titulaire donne (ou retire) l'accord de figurer sur une liste publiée, pour un mineur invité.
    pub async fn examens_ceremonie_accord_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ceremonie: Uuid,
        eleve: Uuid,
        donne: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (est_eleve, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        exiger_invite(&mut tx, etab, ceremonie, eleve).await?;
        if est_eleve || majeur {
            return Err(refus(
                RefusMetier::Conflit,
                "L'accord d'un responsable ne concerne que les élèves mineurs.",
            ));
        }
        let etat = charger(&mut tx, etab, ceremonie).await?;
        if etat == "annulee" || etat == "tenue" {
            return Err(refus(RefusMetier::Conflit, "Cette cérémonie est close."));
        }
        sqlx::query(
            "UPDATE ent_exa_ceremonie_invite SET accord_responsable = $4, accord_par = CASE WHEN $4 THEN $5 END, accord_le = CASE WHEN $4 THEN now() END
              WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3")
            .bind(etab).bind(ceremonie).bind(eleve).bind(donne).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-444 : réponse de présence (l'élève majeur seul ; un titulaire pour un mineur).
    pub async fn examens_ceremonie_presence_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ceremonie: Uuid,
        eleve: Uuid,
        presence: String,
    ) -> Result<(), EntDbError> {
        if !PRESENCES.contains(&presence.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Présence inconnue."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (est_eleve, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        if majeur && !est_eleve {
            return Err(refus(
                RefusMetier::Conflit,
                "L'élève est majeur : il répond seul.",
            ));
        }
        exiger_invite(&mut tx, etab, ceremonie, eleve).await?;
        let etat = charger(&mut tx, etab, ceremonie).await?;
        if etat == "annulee" || etat == "tenue" {
            return Err(refus(RefusMetier::Conflit, "Cette cérémonie est close."));
        }
        sqlx::query("UPDATE ent_exa_ceremonie_invite SET presence = $4 WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3")
            .bind(etab).bind(ceremonie).bind(eleve).bind(&presence).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-445 : dépose (`depose = true`) ou lève l'opposition au droit à l'image et à la publication (R-EX29).
    pub async fn examens_ceremonie_opposition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ceremonie: Uuid,
        eleve: Uuid,
        depose: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (est_eleve, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        if majeur && !est_eleve {
            return Err(refus(
                RefusMetier::Conflit,
                "L'élève est majeur : il décide seul.",
            ));
        }
        if est_eleve && !majeur {
            return Err(refus(
                RefusMetier::Conflit,
                "L'élève est mineur : l'opposition est déposée par un responsable.",
            ));
        }
        exiger_invite(&mut tx, etab, ceremonie, eleve).await?;
        if depose {
            sqlx::query("INSERT INTO ent_exa_ceremonie_opposition (id, etablissement_id, ceremonie_id, eleve_id, deposee_par) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4()).bind(etab).bind(ceremonie).bind(eleve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        } else {
            let n = sqlx::query("UPDATE ent_exa_ceremonie_opposition SET levee_par = $4, levee_le = now() WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3 AND levee_le IS NULL")
                .bind(etab).bind(ceremonie).bind(eleve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-446 : la liste imprimable des invités. Exclut tout élève opposé et tout mineur sans accord du responsable (R-EX29).
    /// Réservée à la gestion, authentifiée : aucun lien public n'est produit (R-EX30).
    pub async fn examens_ceremonie_liste_imprimable_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ListeImprimable, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(String, DateTime<Utc>, String)> = sqlx::query_as("SELECT titre, a_lieu_le, etat FROM ent_exa_ceremonie WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (titre, a_lieu_le, etat) = c.ok_or_else(introuvable)?;
        if etat == "annulee" {
            return Err(refus(RefusMetier::Conflit, "Cette cérémonie est annulée."));
        }
        // Une liste imprimée circule : un élève protégé n'y figure jamais, il est compté avec les non listés.
        let inv: Vec<(Uuid, String, String, bool, bool)> = sqlx::query_as(
            "SELECT i.eleve_id, e.nom, e.prenom, i.accord_responsable,
                    ent_eleve_confidentiel(i.etablissement_id, i.eleve_id)
                    OR EXISTS (SELECT 1 FROM ent_exa_ceremonie_opposition o WHERE o.etablissement_id = i.etablissement_id AND o.ceremonie_id = i.ceremonie_id
                               AND o.eleve_id = i.eleve_id AND o.levee_le IS NULL)
               FROM ent_exa_ceremonie_invite i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.ceremonie_id = $2 AND i.presence <> 'declinee'
              ORDER BY e.nom, e.prenom, i.eleve_id LIMIT 500")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut lignes = Vec::new();
        let mut non_listes = 0;
        for (eleve_id, nom, prenom, accord, oppose) in inv {
            let majeur = majeur_ou_emancipe_tx(&mut tx, etab, eleve_id, jour).await?;
            if oppose || !(majeur || accord) {
                non_listes += 1;
            } else {
                lignes.push(LigneListe {
                    eleve_id,
                    nom,
                    prenom,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(ListeImprimable {
            ceremonie_id: id,
            titre,
            a_lieu_le,
            lignes,
            non_listes,
        })
    }

    /// EXA-448 : le tableau des réponses (gestion), en nombres. Reprend la règle de la liste imprimable pour les accords manquants.
    pub async fn examens_ceremonie_reponses_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ReponsesCeremonie, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_exa_ceremonie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let etat = etat.ok_or_else(introuvable)?;
        let inv: Vec<(Uuid, String, bool, bool)> = sqlx::query_as(
            "SELECT i.eleve_id, i.presence, i.accord_responsable,
                    EXISTS (SELECT 1 FROM ent_exa_ceremonie_opposition o WHERE o.etablissement_id = i.etablissement_id AND o.ceremonie_id = i.ceremonie_id
                               AND o.eleve_id = i.eleve_id AND o.levee_le IS NULL)
               FROM ent_exa_ceremonie_invite i WHERE i.etablissement_id = $1 AND i.ceremonie_id = $2 ORDER BY i.eleve_id LIMIT 2000")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut r = ReponsesCeremonie {
            ceremonie_id: id,
            etat,
            invites: inv.len() as i64,
            confirmees: 0,
            declinees: 0,
            attendues: 0,
            accords_manquants: 0,
            oppositions: 0,
        };
        for (eleve_id, presence, accord, oppose) in inv {
            match presence.as_str() {
                "confirmee" => r.confirmees += 1,
                "declinee" => r.declinees += 1,
                _ => r.attendues += 1,
            }
            if oppose {
                r.oppositions += 1;
            }
            if presence != "declinee"
                && !accord
                && !majeur_ou_emancipe_tx(&mut tx, etab, eleve_id, jour).await?
            {
                r.accords_manquants += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// EXA-447 : les invitations d'un élève, pour lui ou ses titulaires.
    pub async fn examens_mes_invitations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MonInvitation>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        let l: Vec<(Uuid, String, Option<String>, DateTime<Utc>, String, String, bool, bool)> = sqlx::query_as(
            "SELECT c.id, c.titre, c.lieu, c.a_lieu_le, c.etat, i.presence, i.accord_responsable,
                    EXISTS (SELECT 1 FROM ent_exa_ceremonie_opposition o WHERE o.etablissement_id = i.etablissement_id AND o.ceremonie_id = i.ceremonie_id
                               AND o.eleve_id = i.eleve_id AND o.levee_le IS NULL)
               FROM ent_exa_ceremonie_invite i JOIN ent_exa_ceremonie c ON c.etablissement_id = i.etablissement_id AND c.id = i.ceremonie_id
              WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND c.etat <> 'preparee'
              ORDER BY c.a_lieu_le DESC, c.id LIMIT 50")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    ceremonie_id,
                    titre,
                    lieu,
                    a_lieu_le,
                    etat,
                    presence,
                    accord_responsable,
                    opposition,
                )| MonInvitation {
                    ceremonie_id,
                    titre,
                    lieu,
                    a_lieu_le,
                    etat,
                    presence,
                    accord_responsable,
                    opposition,
                    majeur,
                },
            )
            .collect())
    }
}
