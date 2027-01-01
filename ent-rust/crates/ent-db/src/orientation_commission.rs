//! Accès borné d'un membre de la commission d'appel **sans compte** (R-B33) : un lien nominatif et un code envoyé à son
//! adresse, jusqu'à la séance + 7 jours. Il télécharge le dossier filigrané à son nom ; chaque consultation est gardée ;
//! les pièces « sous pli » n'y figurent pas. Retirer le membre coupe l'accès.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_mail::OutgoingMail;
use ent_types::orientation::*;
use uuid::Uuid;

use crate::inscriptions_accords::nom_etablissement_tx;
use crate::internat_nuit::{conflit, db, refus};
use crate::orientation_fiches::{charger_fiche, pdf_dossier_commission, Qui};
use crate::orientation_liens::{base_publique, deriver, egaux};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const JOURS_APRES_SEANCE: i64 = 7;
const CODE_VALIDITE_MIN: i64 = 30;
const CODE_ESSAIS_MAX: i16 = 5;
const CODES_PAR_MEMBRE_MAX: i16 = 20;

fn invalide_lien() -> EntDbError {
    refus("lien invalide ou expiré")
}

fn jeton(id: Uuid) -> Result<String, EntDbError> {
    deriver("orn-commission-v1", id.as_bytes())
}

fn code(id: Uuid, compteur: i16) -> Result<String, EntDbError> {
    let mut m = id.as_bytes().to_vec();
    m.extend_from_slice(&compteur.to_be_bytes());
    let h = deriver("orn-commission-code-v1", &m)?;
    let n = u32::from_str_radix(&h[..8], 16).map_err(|_| invalide_lien())?;
    Ok(format!("{:06}", n % 1_000_000))
}

struct Acces {
    fiche: Uuid,
    nom: String,
    courriel: String,
    seance: NaiveDate,
    compteur: i16,
    code_expire_le: Option<DateTime<Utc>>,
    essais: i16,
}

impl PgEnt {
    /// Envoie au membre son lien personnel vers le dossier.
    pub async fn orientation_commission_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fiche: Uuid,
        membre: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Option<String>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT m.courriel, a.commission_le FROM orn_commission_membre m
               JOIN orn_appel a ON a.etablissement_id = m.etablissement_id AND a.id = m.appel_id
              WHERE m.etablissement_id = $1 AND m.id = $2 AND a.fiche_id = $3 AND a.etat <> 'retire'",
        )
        .bind(etab)
        .bind(membre)
        .bind(fiche)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((courriel, seance)) = ligne else {
            return Err(crate::sante_s1::introuvable());
        };
        let courriel = courriel.ok_or_else(|| refus("ce membre n'a pas d'adresse électronique"))?;
        let seance = seance.ok_or_else(|| refus("indiquez d'abord la date de la séance"))?;
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let jusqu_au = seance + Duration::days(JOURS_APRES_SEANCE);
        if jour > jusqu_au {
            return Err(refus("la séance est passée depuis plus de sept jours"));
        }
        if !self.mailer().is_ready() {
            return Err(conflit(
                "la messagerie n'est pas réglée : le lien ne peut pas partir",
            ));
        }
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        drop(tx);
        // Le jeton est dans le fragment : il n'atteint ni les journaux du serveur ni un en-tête « Referer ».
        let url = format!(
            "{}/web/commission-appel#l={membre}&j={}",
            base_publique().trim_end_matches('/'),
            jeton(membre)?
        );
        let mail = OutgoingMail {
            to: courriel,
            subject: format!("{etablissement} : dossier de la commission d'appel"),
            body_text: format!(
                "Bonjour,\n\nVous siégez à la commission d'appel du {}. Le dossier est consultable par ce lien personnel \
                 jusqu'au {} : {url}\n\nUn code vous sera envoyé à cette adresse. Ce dossier est confidentiel : le \
                 téléchargement porte votre nom. Ne transférez pas ce message.",
                seance.format("%d/%m/%Y"),
                jusqu_au.format("%d/%m/%Y"),
            ),
            attachments: Vec::new(),
        };
        match self.mailer().send(mail).await {
            Ok(r) if self.envoi_reussi(&r) => {}
            _ => {
                return Err(conflit(
                    "le lien n'a pas pu être envoyé : réessayez plus tard",
                ))
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE orn_commission_membre SET envoye_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(membre)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Établissement d'un membre (mode souple, quand l'adresse ne le désigne pas).
    pub async fn etablissement_du_membre_commission(
        &self,
        id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        sqlx::query_scalar("SELECT etablissement_id FROM orn_commission_membre WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db)
    }

    /// Le contrôle de tous les appels sans session : jeton faux, membre retiré, appel retiré ou délai passé, même réponse.
    async fn orn_commission_actif(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        id: Uuid,
        presente: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Acces, EntDbError> {
        if presente.len() > 256 || !egaux(&jeton(id)?, presente.trim()) {
            return Err(invalide_lien());
        }
        type Ligne = (
            Uuid,
            String,
            Option<String>,
            Option<NaiveDate>,
            i16,
            Option<DateTime<Utc>>,
            i16,
        );
        let l: Option<Ligne> = sqlx::query_as(
            "SELECT a.fiche_id, m.nom, m.courriel, a.commission_le, m.code_compteur, m.code_expire_le, m.code_essais
               FROM orn_commission_membre m
               JOIN orn_appel a ON a.etablissement_id = m.etablissement_id AND a.id = m.appel_id
              WHERE m.etablissement_id = $1 AND m.id = $2 AND a.etat <> 'retire' AND m.envoye_le IS NOT NULL
              FOR UPDATE OF m",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some((fiche, nom, Some(courriel), Some(seance), compteur, code_expire_le, essais)) = l
        else {
            return Err(invalide_lien());
        };
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(conn)
            .await
            .map_err(db)?;
        if jour > seance + Duration::days(JOURS_APRES_SEANCE) {
            return Err(invalide_lien());
        }
        Ok(Acces {
            fiche,
            nom,
            courriel,
            seance,
            compteur,
            code_expire_le,
            essais,
        })
    }

    /// Avant le code : l'établissement, la séance et la fin d'accès, rien sur l'enfant.
    pub async fn orientation_commission_consulter(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<CommissionPublicDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = self
            .orn_commission_actif(&mut tx, etab, id, jeton, maintenant)
            .await?;
        Ok(CommissionPublicDto {
            etablissement: nom_etablissement_tx(&mut tx, etab).await?,
            commission_le: a.seance,
            jusqu_au: a.seance + Duration::days(JOURS_APRES_SEANCE),
        })
    }

    /// Envoie un code à l'adresse saisie par l'établissement, jamais à une adresse fournie par l'appelant.
    pub async fn orientation_commission_code(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = self
            .orn_commission_actif(&mut tx, etab, id, jeton, maintenant)
            .await?;
        if a.compteur >= CODES_PAR_MEMBRE_MAX {
            return Err(conflit(
                "trop de codes demandés : contactez l'établissement",
            ));
        }
        let compteur = a.compteur + 1;
        sqlx::query(
            "UPDATE orn_commission_membre SET code_compteur = $3, code_essais = 0, code_expire_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(compteur)
        .bind(maintenant + Duration::minutes(CODE_VALIDITE_MIN))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mail = OutgoingMail {
            to: a.courriel,
            subject: "Votre code de vérification".into(),
            body_text: format!(
                "Votre code de vérification : {}\n\nIl est valable {CODE_VALIDITE_MIN} minutes. Ne le communiquez à personne.",
                code(id, compteur)?
            ),
            attachments: Vec::new(),
        };
        match self.mailer().send(mail).await {
            Ok(r) if self.envoi_reussi(&r) => Ok(()),
            _ => Err(conflit(
                "le code n'a pas pu être envoyé : réessayez plus tard",
            )),
        }
    }

    /// Vérifie le code, garde la trace et rend le dossier filigrané.
    pub async fn orientation_commission_dossier(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        saisi: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = self
            .orn_commission_actif(&mut tx, etab, id, jeton, maintenant)
            .await?;
        let utilisable = a.compteur > 0
            && a.essais < CODE_ESSAIS_MAX
            && a.code_expire_le.is_some_and(|e| e > maintenant);
        if !utilisable || !egaux(&code(id, a.compteur)?, saisi.trim()) {
            if utilisable {
                // L'essai raté est compté et conservé.
                sqlx::query("UPDATE orn_commission_membre SET code_essais = code_essais + 1 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                tx.commit().await.map_err(db)?;
            }
            return Err(refus("code incorrect ou expiré"));
        }
        let fiche = charger_fiche(&mut tx, etab, a.fiche, false).await?;
        tx.commit().await.map_err(db)?;
        let vue = self
            .orn_vue(etab, fiche, Qui::Gestion, false, Uuid::nil(), maintenant)
            .await?;
        let pdf = pdf_dossier_commission(
            &vue,
            &format!(
                "Confidentiel, {}, {}",
                a.nom,
                domain_eleve::horloge::date_paris(maintenant).format("%d/%m/%Y")
            ),
        )?;
        // La trace est écrite avant que le dossier ne parte.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO orn_commission_consultation (id, etablissement_id, membre_id, le) VALUES ($1,$2,$3,$4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(("dossier-commission.pdf".into(), pdf))
    }
}
