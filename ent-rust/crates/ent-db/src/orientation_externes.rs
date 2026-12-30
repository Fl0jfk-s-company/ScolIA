//! Socle 37 orientation : les personnes **sans compte** (lots OR2 et OR9, migration 8651).
//!
//! - **Intervenants extérieurs** (ORI-130 à 132) : annuaire minimal, invitation à une activité, confirmation par lien nominatif.
//!   Ils ne voient **aucune donnée d'élève**, seulement l'activité et un **effectif** (R-OR6, R-OR25).
//! - **Questionnaire de devenir** (ORI-332, 333) : envoyé aux seuls anciens élèves **consentants**, par lien nominatif ;
//!   réponse sans compte, la page ne rend **aucune** donnée personnelle (R-OR22).
//! - **Liens** (R-OR31) : jeton dérivé sous le secret serveur (jamais stocké), durée courte, cinq jetons faux révoquent le
//!   lien et préviennent son auteur.

use chrono::{DateTime, Duration, Utc};
use ent_mail::OutgoingMail;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions_accords::nom_etablissement_tx;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::orientation_or2::{annee_ou_courante, erreur_garde, texte_libre};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const VALIDITE_JOURS: i64 = 30;
const ESSAIS_MAX: i16 = 5;
/// Pas de nouveau questionnaire au même ancien élève avant ce délai.
const RELANCE_JOURS: i64 = 7;
const SITUATIONS: [&str; 8] = [
    "etudes_superieures",
    "lycee",
    "apprentissage",
    "emploi",
    "service_civique",
    "recherche",
    "autre",
    "inconnue",
];

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelIntervenant {
    pub nom: String,
    pub structure: Option<String>,
    pub domaine: Option<String>,
    pub courriel: Option<String>,
    pub telephone: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct IntervenantVue {
    pub id: Uuid,
    pub nom: String,
    pub structure: Option<String>,
    pub domaine: Option<String>,
    pub courriel: Option<String>,
    pub telephone: Option<String>,
    pub archive: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct InvitationVue {
    pub id: Uuid,
    pub intervenant_id: Uuid,
    pub nom: String,
    pub structure: Option<String>,
    /// `attente`, `confirme` ou `decline`.
    pub reponse: String,
    pub lien_envoye_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvoiQuestionnaire {
    pub envoyes: i64,
    /// Consentants sans adresse, déjà sollicités récemment, ou dont la situation est effacée.
    pub ignores: i64,
}

/// Ce que montre un lien avant toute réponse : rien de personnel.
#[derive(Debug, Clone, Serialize)]
pub struct LienOriPublic {
    /// `devenir` ou `intervenant`.
    pub nature: String,
    pub etablissement: String,
    pub expire_le: DateTime<Utc>,
    pub titre: Option<String>,
    pub debut: Option<DateTime<Utc>>,
    pub lieu: Option<String>,
    /// Nombre d'élèves attendus (intervenant).
    pub effectif: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JetonOri {
    pub jeton: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseDevenirLien {
    pub jeton: String,
    pub situation: String,
    pub formation: Option<String>,
    pub uai: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseIntervenantLien {
    pub jeton: String,
    pub vient: bool,
}

struct Lien {
    nature: String,
    cible: Uuid,
    annee: Uuid,
    expire_le: DateTime<Utc>,
}

struct Envoi {
    lien: Uuid,
    mail: OutgoingMail,
}

fn lien_invalide() -> EntDbError {
    refus(RefusMetier::Invalide, "Lien invalide ou expiré.")
}

fn jeton_de(id: Uuid) -> Result<String, EntDbError> {
    ent_auth::SecretBox::from_env()
        .and_then(|sb| sb.hmac_hex("ori-lien-v1", id.as_bytes()))
        .map_err(|_| refus(RefusMetier::Conflit, "Secret du serveur indisponible."))
}

fn base_publique() -> String {
    std::env::var("ENT_PUBLIC_BASE_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "http://localhost:8088".into())
}

fn url_lien(id: Uuid) -> Result<String, EntDbError> {
    // Le jeton est dans le fragment : il n'atteint ni les journaux du serveur ni un en-tête « Referer ».
    Ok(format!(
        "{}/web/orientation-lien#l={id}&j={}",
        base_publique().trim_end_matches('/'),
        jeton_de(id)?
    ))
}

async fn creer_lien(
    conn: &mut PgConnection,
    etab: Uuid,
    nature: &str,
    cible: Uuid,
    annee: Uuid,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    sqlx::query("UPDATE ent_ori_lien SET annule_le = now() WHERE etablissement_id = $1 AND nature = $2 AND cible_id = $3 AND annee_id = $4 AND annule_le IS NULL")
        .bind(etab).bind(nature).bind(cible).bind(annee).execute(&mut *conn).await.map_err(db)?;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_ori_lien (id, etablissement_id, nature, cible_id, annee_id, expire_le, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(id).bind(etab).bind(nature).bind(cible).bind(annee).bind(Utc::now() + Duration::days(VALIDITE_JOURS)).bind(acteur)
        .execute(&mut *conn).await.map_err(db)?;
    Ok(id)
}

impl PgEnt {
    async fn ori_envois_remettre(&self, etab: Uuid, envois: Vec<Envoi>) -> Result<i64, EntDbError> {
        let mut partis = 0;
        for e in envois {
            let parti = matches!(self.mailer().send(e.mail).await, Ok(r) if self.envoi_reussi(&r));
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let sql = if parti {
                "UPDATE ent_ori_lien SET envoye_le = now() WHERE etablissement_id = $1 AND id = $2"
            } else {
                "UPDATE ent_ori_lien SET annule_le = now() WHERE etablissement_id = $1 AND id = $2"
            };
            sqlx::query(sql)
                .bind(etab)
                .bind(e.lien)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            partis += i64::from(parti);
        }
        Ok(partis)
    }

    // ── Annuaire et invitations (ORI-130, 132) ──

    pub async fn orientation_intervenants_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IntervenantVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as::<_, IntervenantVue>(
            "SELECT id, nom, structure, domaine, courriel, telephone, archive_le IS NOT NULL AS archive FROM ent_ori_intervenant
              WHERE etablissement_id = $1 ORDER BY (archive_le IS NOT NULL), nom, id LIMIT 500")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn orientation_intervenant_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelIntervenant,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let net = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let (structure, domaine, courriel, telephone) = (
            net(&n.structure),
            net(&n.domaine),
            net(&n.courriel),
            net(&n.telephone),
        );
        if !texte_ligne(&n.nom, 1, 150)
            || structure
                .as_deref()
                .is_some_and(|s| !texte_ligne(s, 1, 200))
            || domaine.as_deref().is_some_and(|s| !texte_ligne(s, 1, 200))
            || courriel
                .as_deref()
                .is_some_and(|c| !c.contains('@') || !texte_ligne(c, 3, 254))
            || telephone.as_deref().is_some_and(|t| !texte_ligne(t, 3, 30))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Nom, structure, domaine, courriel ou téléphone invalides.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_intervenant (id, etablissement_id, nom, structure, domaine, courriel, telephone, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(n.nom.trim()).bind(structure).bind(domaine).bind(courriel).bind(telephone).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Archive (ou rétablit) un intervenant ; l'archivage révoque ses liens en cours (ORI-397).
    pub async fn orientation_intervenant_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_intervenant SET archive_le = CASE WHEN $3 THEN now() END WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(archiver).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        if archiver {
            sqlx::query("UPDATE ent_ori_lien l SET annule_le = now() FROM ent_ori_activite_intervenant i
                          WHERE l.etablissement_id = $1 AND l.nature = 'intervenant' AND l.annule_le IS NULL
                            AND i.etablissement_id = l.etablissement_id AND i.id = l.cible_id AND i.intervenant_id = $2")
                .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_invitations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
    ) -> Result<Vec<InvitationVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as::<_, InvitationVue>(
            "SELECT i.id, i.intervenant_id, v.nom, v.structure, i.reponse,
                    (SELECT max(l.envoye_le) FROM ent_ori_lien l WHERE l.etablissement_id = i.etablissement_id AND l.nature = 'intervenant' AND l.cible_id = i.id) AS lien_envoye_le
               FROM ent_ori_activite_intervenant i JOIN ent_ori_intervenant v ON v.etablissement_id = i.etablissement_id AND v.id = i.intervenant_id
              WHERE i.etablissement_id = $1 AND i.activite_id = $2 AND i.retire_le IS NULL ORDER BY v.nom, i.id")
            .bind(etab).bind(activite).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Invite un intervenant à une activité (brouillon ou publiée) ; s'il a un courriel, le lien de confirmation part aussitôt.
    /// Rend vrai si le courriel est parti.
    pub async fn orientation_intervenant_inviter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        intervenant: Uuid,
    ) -> Result<bool, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, annee, titre): (String, Uuid, String) = sqlx::query_as("SELECT etat, annee_id, titre FROM ent_ori_activite WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(activite).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "brouillon" && etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette activité est déjà tenue ou annulée.",
            ));
        }
        let courriel: Option<String> = sqlx::query_scalar("SELECT courriel FROM ent_ori_intervenant WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL")
            .bind(etab).bind(intervenant).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let invitation: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_ori_activite_intervenant (id, etablissement_id, activite_id, intervenant_id, cree_par) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, activite_id, intervenant_id) DO UPDATE SET retire_le = NULL,
                 reponse = CASE WHEN ent_ori_activite_intervenant.retire_le IS NULL THEN ent_ori_activite_intervenant.reponse ELSE 'attente' END,
                 repondu_le = CASE WHEN ent_ori_activite_intervenant.retire_le IS NULL THEN ent_ori_activite_intervenant.repondu_le END RETURNING id")
            .bind(Uuid::new_v4()).bind(etab).bind(activite).bind(intervenant).bind(acteur).fetch_one(&mut *tx).await.map_err(erreur_garde)?;
        let mut envois = Vec::new();
        if let Some(courriel) = courriel.filter(|_| self.mailer().is_ready()) {
            let nom_etab = nom_etablissement_tx(&mut tx, etab).await?;
            let lien = creer_lien(&mut tx, etab, "intervenant", invitation, annee, acteur).await?;
            envois.push(Envoi {
                lien,
                mail: OutgoingMail {
                    to: courriel,
                    subject: format!("{nom_etab} : votre intervention"),
                    body_text: format!(
                        "Bonjour,\n\nVous êtes invité(e) à intervenir : {titre}.\n\nVoir le détail et confirmer votre venue : {}\n\n\
                         Ce lien est personnel, valable {VALIDITE_JOURS} jours. Ne le transférez pas.",
                        url_lien(lien)?
                    ),
                    attachments: Vec::new(),
                },
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(self.ori_envois_remettre(etab, envois).await? > 0)
    }

    pub async fn orientation_intervenant_desinviter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        invitation: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_activite_intervenant SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab).bind(invitation).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        sqlx::query("UPDATE ent_ori_lien SET annule_le = now() WHERE etablissement_id = $1 AND nature = 'intervenant' AND cible_id = $2 AND annule_le IS NULL")
            .bind(etab).bind(invitation).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Questionnaire de devenir (ORI-332) ──

    /// Envoie le questionnaire aux anciens élèves qui y ont consenti et qui n'ont ni répondu ni effacé leur situation.
    pub async fn orientation_devenir_questionnaire_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EnvoiQuestionnaire, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !self.mailer().is_ready() {
            return Err(refus(
                RefusMetier::Conflit,
                "L'envoi de courriels n'est pas configuré.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let nom_etab = nom_etablissement_tx(&mut tx, etab).await?;
        let consentants: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT c.eleve_id, (SELECT u.email FROM ent_eleve_compte ec JOIN ent_user u ON u.id = ec.user_id WHERE ec.etablissement_id = c.etablissement_id AND ec.eleve_id = c.eleve_id LIMIT 1)
               FROM ent_ori_consentement_ancien c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.nature = 'questionnaire_devenir' AND c.retire_le IS NULL
                AND (e.status <> 'actif' OR e.date_sortie <= ent_aujourdhui_etab($1))
                AND NOT EXISTS (SELECT 1 FROM ent_ori_devenir d WHERE d.etablissement_id = c.etablissement_id AND d.eleve_id = c.eleve_id
                                 AND d.annee_id = $2 AND (d.efface_le IS NOT NULL OR d.source IN ('declaration', 'secretariat')))
              ORDER BY c.eleve_id LIMIT 1000")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        let mut envois = Vec::new();
        let mut ignores = 0;
        for (eleve, courriel) in consentants {
            let recent: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_lien WHERE etablissement_id = $1 AND nature = 'devenir' AND cible_id = $2 AND annee_id = $3
                                                   AND (repondu_le IS NOT NULL OR envoye_le > now() - make_interval(days => $4)))")
                .bind(etab).bind(eleve).bind(annee).bind(RELANCE_JOURS as i32).fetch_one(&mut *tx).await.map_err(db)?;
            let Some(courriel) = courriel.filter(|c| c.contains('@') && !recent) else {
                ignores += 1;
                continue;
            };
            let lien = creer_lien(&mut tx, etab, "devenir", eleve, annee, acteur).await?;
            envois.push(Envoi {
                lien,
                mail: OutgoingMail {
                    to: courriel,
                    subject: format!("{nom_etab} : que devenez-vous ?"),
                    body_text: format!(
                        "Bonjour,\n\nVous avez accepté de nous dire ce que vous êtes devenu(e). La réponse prend une minute et reste facultative : {}\n\n\
                         Ce lien est personnel, valable {VALIDITE_JOURS} jours. Ne le transférez pas.",
                        url_lien(lien)?
                    ),
                    attachments: Vec::new(),
                },
            });
        }
        tx.commit().await.map_err(db)?;
        let envoyes = self.ori_envois_remettre(etab, envois).await?;
        Ok(EnvoiQuestionnaire { envoyes, ignores })
    }

    // ── Sans compte ──

    pub async fn etablissement_du_lien_ori(&self, id: Uuid) -> Result<Option<Uuid>, EntDbError> {
        sqlx::query_scalar("SELECT etablissement_id FROM ent_ori_lien WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db)
    }

    /// Contrôle unique des appels sans session : jeton faux, lien expiré, annulé ou déjà répondu donnent la même réponse.
    /// Un jeton faux est compté (R-OR31) ; au cinquième le lien est révoqué et son auteur prévenu.
    async fn ori_lien_actif(&self, etab: Uuid, id: Uuid, jeton: &str) -> Result<Lien, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, Uuid, Uuid, DateTime<Utc>, i16, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Uuid)> = sqlx::query_as(
            "SELECT nature, cible_id, annee_id, expire_le, essais, repondu_le, annule_le, cree_par FROM ent_ori_lien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let Some((nature, cible, annee, expire_le, essais, repondu, annule, auteur)) = l else {
            return Err(lien_invalide());
        };
        if annule.is_some() || repondu.is_some() || expire_le <= Utc::now() {
            return Err(lien_invalide());
        }
        let juste = jeton.len() <= 256
            && ent_object::sha256_hex(jeton_de(id)?.as_bytes())
                == ent_object::sha256_hex(jeton.trim().as_bytes());
        if !juste {
            let revoque = essais + 1 >= ESSAIS_MAX;
            sqlx::query("UPDATE ent_ori_lien SET essais = essais + 1, annule_le = CASE WHEN $3 THEN now() END WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).bind(revoque).execute(&mut *tx).await.map_err(db)?;
            if revoque {
                let avis = Avis {
                    etablissement_id: etab,
                    kind: "orientation.lien_abus",
                    titre: "Un lien d'orientation a été révoqué",
                    corps: "Plusieurs tentatives fausses : ouvrez l'ENT pour renvoyer un lien si besoin.",
                    eleve_id: None,
                    objet_id: id,
                    cle: format!("ori:lien_abus:{id}"),
                };
                notifier_comptes(&mut tx, &avis, &[auteur]).await?;
            }
            tx.commit().await.map_err(db)?;
            return Err(lien_invalide());
        }
        tx.commit().await.map_err(db)?;
        Ok(Lien {
            nature,
            cible,
            annee,
            expire_le,
        })
    }

    pub async fn orientation_lien_externe_consulter(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
    ) -> Result<LienOriPublic, EntDbError> {
        let l = self.ori_lien_actif(etab, id, jeton).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        let mut vue = LienOriPublic {
            nature: l.nature.clone(),
            etablissement,
            expire_le: l.expire_le,
            titre: None,
            debut: None,
            lieu: None,
            effectif: None,
        };
        if l.nature == "intervenant" {
            let a: Option<(String, DateTime<Utc>, Option<String>, i64)> = sqlx::query_as(
                "SELECT a.titre, a.debut, a.lieu, (SELECT count(*) FROM ent_ori_participation p WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id
                                                    AND p.retire_le IS NULL AND p.inscription <> 'attente')
                   FROM ent_ori_activite_intervenant i JOIN ent_ori_activite a ON a.etablissement_id = i.etablissement_id AND a.id = i.activite_id AND a.etat IN ('brouillon', 'publiee')
                  WHERE i.etablissement_id = $1 AND i.id = $2 AND i.retire_le IS NULL")
                .bind(etab).bind(l.cible).fetch_optional(&mut *tx).await.map_err(db)?;
            let (titre, debut, lieu, effectif) = a.ok_or_else(lien_invalide)?;
            (vue.titre, vue.debut, vue.lieu, vue.effectif) =
                (Some(titre), Some(debut), lieu, Some(effectif));
        }
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn orientation_lien_intervenant_repondre(
        &self,
        etab: Uuid,
        id: Uuid,
        r: ReponseIntervenantLien,
    ) -> Result<(), EntDbError> {
        let l = self.ori_lien_actif(etab, id, &r.jeton).await?;
        if l.nature != "intervenant" {
            return Err(lien_invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_activite_intervenant SET reponse = $3, repondu_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL
                                AND EXISTS (SELECT 1 FROM ent_ori_activite a WHERE a.etablissement_id = $1 AND a.id = activite_id AND a.etat IN ('brouillon', 'publiee'))")
            .bind(etab).bind(l.cible).bind(if r.vient { "confirme" } else { "decline" }).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(lien_invalide());
        }
        // Le lien reste ouvert jusqu'à l'échéance : l'intervenant peut changer d'avis avant le jour venu.
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réponse au questionnaire : à usage unique ; n'écrase ni une saisie du secrétariat ni un effacement (R-OR30, ORI-336).
    pub async fn orientation_lien_devenir_repondre(
        &self,
        etab: Uuid,
        id: Uuid,
        r: ReponseDevenirLien,
    ) -> Result<(), EntDbError> {
        let formation = r
            .formation
            .as_deref()
            .map(str::trim)
            .filter(|f| !f.is_empty());
        let uai = r.uai.as_deref().map(str::trim).filter(|u| !u.is_empty());
        if !SITUATIONS.contains(&r.situation.as_str())
            || formation.is_some_and(|f| !texte_libre(f, 300))
            || uai.is_some_and(|u| {
                u.len() != 8
                    || !u
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
            })
        {
            return Err(refus(RefusMetier::Invalide, "Situation ; formation de 300 caractères au plus ; UAI de 7 chiffres et une lettre."));
        }
        let l = self.ori_lien_actif(etab, id, &r.jeton).await?;
        if l.nature != "devenir" {
            return Err(lien_invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le consentement se relit à la réponse : retiré, le lien ne sert plus.
        let consent: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_consentement_ancien WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = 'questionnaire_devenir' AND retire_le IS NULL)")
            .bind(etab).bind(l.cible).fetch_one(&mut *tx).await.map_err(db)?;
        let pris = sqlx::query("UPDATE ent_ori_lien SET repondu_le = now() WHERE etablissement_id = $1 AND id = $2 AND repondu_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if !consent || pris == 0 {
            return Err(lien_invalide());
        }
        // Une ligne effacée ou saisie par le secrétariat reste telle quelle ; la réponse n'en révèle rien.
        sqlx::query(
            "INSERT INTO ent_ori_devenir (id, etablissement_id, eleve_id, annee_id, situation, formation, uai, source, le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'declaration', ent_aujourdhui_etab($2))
             ON CONFLICT (etablissement_id, eleve_id, annee_id) DO UPDATE SET situation = EXCLUDED.situation, formation = EXCLUDED.formation,
                 uai = EXCLUDED.uai, source = EXCLUDED.source, le = EXCLUDED.le, modifie_le = now()
             WHERE ent_ori_devenir.efface_le IS NULL AND ent_ori_devenir.source <> 'secretariat'")
            .bind(Uuid::new_v4()).bind(etab).bind(l.cible).bind(l.annee).bind(&r.situation).bind(formation).bind(uai)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
