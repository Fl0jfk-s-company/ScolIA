//! Consultation d'une fiche par un responsable **sans compte**, par lien personnel, en **lecture seule** (R-B27) : il ne
//! permet ni de répondre ni de signer, et n'est ni une notification ni une information au sens de l'accord tacite.
//!
//! Le lien vaut pour un responsable, une fiche et une étape ; il dure 14 jours au plus. Le jeton et le code à six
//! chiffres sont dérivés (HMAC) sous le secret serveur : la base n'en garde rien. Les droits de la personne et l'état de
//! la fiche sont **relus à chaque appel** : un lien ne survit ni à une suspension, ni à une interdiction, ni à la
//! majorité de l'élève, ni au retrait de la fiche, ni à la clôture de la campagne. Avant le code, rien ne désigne
//! l'enfant.

use chrono::{DateTime, Duration, Utc};
use ent_mail::OutgoingMail;
use ent_types::orientation::*;
use uuid::Uuid;

use crate::inscriptions_accords::nom_etablissement_tx;
use crate::internat_nuit::{conflit, db, refus};
use crate::orientation_fiches::{charger_fiche, etape_de_saisie, Faits, Fiche, Qui};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Durée d'un lien personnel, au plus.
const LIEN_VALIDITE_JOURS: i64 = 14;
const CODE_VALIDITE_MIN: i64 = 30;
const CODE_ESSAIS_MAX: i16 = 5;
const CODES_PAR_LIEN_MAX: i16 = 10;

fn lien_invalide() -> EntDbError {
    refus("lien invalide ou expiré")
}

pub(crate) fn deriver(domaine: &str, message: &[u8]) -> Result<String, EntDbError> {
    ent_auth::SecretBox::from_env()
        .and_then(|sb| sb.hmac_hex(domaine, message))
        .map_err(|_| conflit("secret du serveur indisponible"))
}

fn jeton_lien(id: Uuid) -> Result<String, EntDbError> {
    deriver("orn-lien-v1", id.as_bytes())
}

fn code_lien(id: Uuid, compteur: i16) -> Result<String, EntDbError> {
    let mut m = id.as_bytes().to_vec();
    m.extend_from_slice(&compteur.to_be_bytes());
    let h = deriver("orn-lien-code-v1", &m)?;
    let n = u32::from_str_radix(&h[..8], 16).map_err(|_| lien_invalide())?;
    Ok(format!("{:06}", n % 1_000_000))
}

/// Comparaison sans fuite de durée : on compare les empreintes.
pub(crate) fn egaux(a: &str, b: &str) -> bool {
    ent_object::sha256_hex(a.as_bytes()) == ent_object::sha256_hex(b.as_bytes())
}

pub(crate) fn base_publique() -> String {
    std::env::var("ENT_PUBLIC_BASE_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "http://localhost:8088".into())
}

/// Un lien dont le jeton est juste et dont le porteur a toujours le droit d'agir.
struct LienActif {
    fiche: Fiche,
    etape: String,
    expire_le: DateTime<Utc>,
    email: String,
    personne: Uuid,
    code_compteur: i16,
    code_expire_le: Option<DateTime<Utc>>,
    code_essais: i16,
}

/// Un envoi préparé en base, à remettre à la messagerie une fois la transaction close.
struct Envoi {
    lien: Uuid,
    fiche: Uuid,
    mail: OutgoingMail,
}

impl PgEnt {
    /// Prépare et envoie les liens personnels dus sur ces fiches ; rend les fiches pour lesquelles un lien est parti.
    /// Un échec d'envoi annule le lien. Un lien envoyé ne vaut **ni** notification **ni** information.
    async fn orn_liens_envoyer(
        &self,
        etab: Uuid,
        fiches: &[Uuid],
        acteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        if fiches.is_empty() || !self.mailer().is_ready() {
            return Ok(Vec::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom_etab = nom_etablissement_tx(&mut tx, etab).await?;
        let mut envois = Vec::new();
        let mut deja: Vec<Uuid> = Vec::new();
        for id in fiches {
            let f = charger_fiche(&mut tx, etab, *id, true).await?;
            if !f.lien_sans_compte || f.majeur || f.retiree_le.is_some() {
                continue;
            }
            let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
            let depot = faits.dernier_depot(f.id);
            let etape = if let Some(d) = faits.decision(f.id) {
                if !matches!(f.campagne_etat.as_str(), "active" | "gelee")
                    || faits.issue(&f, d.1).is_some()
                {
                    continue;
                }
                "decision".to_string()
            } else {
                if f.campagne_etat != "active" {
                    continue;
                }
                // L'étape ouverte à la saisie, sinon celle d'un dépôt qui attend encore le second responsable.
                let etape = etape_de_saisie(&faits, f.campagne_id, maintenant).or_else(|| {
                    depot
                        .filter(|d| faits.etat_accord(&f, d, maintenant) == "en_attente_second")
                        .map(|d| d.etape.clone())
                });
                let Some(etape) = etape else { continue };
                etape
            };
            let expire = maintenant + Duration::days(LIEN_VALIDITE_JOURS);
            let porteurs: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
                "SELECT l.id, l.personne_id, btrim(p.email) FROM ent_eleve_lien_famille_sollicitable l
                   JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale AND l.user_id IS NULL
                    AND p.user_id IS NULL AND coalesce(btrim(p.email), '') <> ''",
            )
            .bind(etab)
            .bind(f.eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (lien_famille, personne, email) in porteurs {
                // Un lien déjà parti aujourd'hui et encore valable reste : relancer deux fois n'envoie pas deux courriels.
                let envoye: Option<DateTime<Utc>> = sqlx::query_scalar(
                    "SELECT envoye_le FROM orn_lien WHERE etablissement_id = $1 AND fiche_id = $2 AND lien_id = $3 AND etape = $4
                        AND annule_le IS NULL AND envoye_le IS NOT NULL AND expire_le > $5",
                )
                .bind(etab)
                .bind(f.id)
                .bind(lien_famille)
                .bind(&etape)
                .bind(maintenant)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                if envoye.is_some_and(|e| {
                    domain_eleve::horloge::date_paris(e)
                        == domain_eleve::horloge::date_paris(maintenant)
                }) {
                    if !deja.contains(&f.id) {
                        deja.push(f.id);
                    }
                    continue;
                }
                sqlx::query(
                    "UPDATE orn_lien SET annule_le = $5
                      WHERE etablissement_id = $1 AND fiche_id = $2 AND lien_id = $3 AND etape = $4 AND annule_le IS NULL",
                )
                .bind(etab)
                .bind(f.id)
                .bind(lien_famille)
                .bind(&etape)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let lien = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO orn_lien (id, etablissement_id, fiche_id, lien_id, personne_id, etape, expire_le, cree_par)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
                )
                .bind(lien)
                .bind(etab)
                .bind(f.id)
                .bind(lien_famille)
                .bind(personne)
                .bind(&etape)
                .bind(expire)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let jeton = jeton_lien(lien)?;
                // Le jeton est dans le fragment : il n'atteint ni les journaux du serveur ni un en-tête « Referer ».
                let url = format!(
                    "{}/web/fiche-orientation#l={lien}&j={jeton}",
                    base_publique().trim_end_matches('/')
                );
                envois.push(Envoi {
                    lien,
                    fiche: f.id,
                    mail: OutgoingMail {
                        to: email,
                        subject: format!("{nom_etab} : fiche de dialogue d'orientation"),
                        body_text: format!(
                            "Bonjour,\n\nLa fiche de dialogue d'orientation de votre enfant attend les responsables.\n\n\
                             Consultez-la par ce lien personnel, valable jusqu'au {} : {url}\n\n\
                             Un code vous sera envoyé à cette adresse. Ce lien ne sert qu'à lire : pour répondre et signer, activez votre compte \
                             ENT auprès du secrétariat, ou remettez-lui le formulaire papier signé. \
                             Ne transférez pas ce message. Si vous n'êtes pas concerné(e), ignorez-le.",
                            domain_eleve::horloge::date_paris(expire).format("%d/%m/%Y"),
                        ),
                        attachments: Vec::new(),
                    },
                });
            }
        }
        tx.commit().await.map_err(db)?;

        let mut partis = deja;
        for e in envois {
            let parti = matches!(self.mailer().send(e.mail).await, Ok(r) if self.envoi_reussi(&r));
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let sql = if parti {
                "UPDATE orn_lien SET envoye_le = $3 WHERE etablissement_id = $1 AND id = $2"
            } else {
                "UPDATE orn_lien SET annule_le = $3 WHERE etablissement_id = $1 AND id = $2"
            };
            sqlx::query(sql)
                .bind(etab)
                .bind(e.lien)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            if parti && !partis.contains(&e.fiche) {
                partis.push(e.fiche);
            }
        }
        Ok(partis)
    }

    /// Après un geste déjà enregistré : un envoi impossible se signale, il ne défait pas le geste.
    pub(crate) async fn orn_liens_apres_geste(
        &self,
        etab: Uuid,
        fiches: &[Uuid],
        acteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Vec<Uuid> {
        self.orn_liens_envoyer(etab, fiches, acteur, maintenant)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "orientation : lien personnel non envoyé");
                Vec::new()
            })
    }

    /// Établissement d'un lien (mode souple, quand l'adresse ne le désigne pas).
    pub async fn etablissement_du_lien_orientation(
        &self,
        id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        sqlx::query_scalar("SELECT etablissement_id FROM orn_lien WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db)
    }

    /// Le contrôle unique de tous les appels sans session. Jeton faux, lien expiré ou annulé, droits perdus, fiche
    /// retirée, campagne fermée : la même réponse.
    async fn orn_lien_actif(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<LienActif, EntDbError> {
        if jeton.len() > 256 || !egaux(&jeton_lien(id)?, jeton.trim()) {
            return Err(lien_invalide());
        }
        type Ligne = (
            Uuid,
            Uuid,
            Uuid,
            String,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            i16,
            Option<DateTime<Utc>>,
            i16,
        );
        let l: Option<Ligne> = sqlx::query_as(
            "SELECT fiche_id, lien_id, personne_id, etape, expire_le, annule_le, code_compteur, code_expire_le, code_essais
               FROM orn_lien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some((
            fiche,
            lien_famille,
            personne,
            etape,
            expire_le,
            annule,
            compteur,
            code_expire,
            essais,
        )) = l
        else {
            return Err(lien_invalide());
        };
        if annule.is_some() || expire_le <= maintenant {
            return Err(lien_invalide());
        }
        let f = charger_fiche(&mut *conn, etab, fiche, false).await?;
        let ouverte = if etape == "decision" {
            matches!(f.campagne_etat.as_str(), "active" | "gelee")
        } else {
            f.campagne_etat == "active"
        };
        if !ouverte || !f.lien_sans_compte || f.majeur || f.retiree_le.is_some() {
            return Err(lien_invalide());
        }
        // Les droits de la personne, relus maintenant.
        let email: Option<String> = sqlx::query_scalar(
            "SELECT btrim(p.email) FROM ent_eleve_lien_famille l
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
              WHERE l.etablissement_id = $1 AND l.id = $2 AND l.eleve_id = $3 AND l.personne_id = $4
                AND l.autorite_parentale AND l.user_id IS NULL AND p.user_id IS NULL AND coalesce(btrim(p.email), '') <> ''",
        )
        .bind(etab)
        .bind(lien_famille)
        .bind(f.eleve_id)
        .bind(personne)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let email = email.ok_or_else(lien_invalide)?;
        // Une décision rendue ferme les liens de saisie ; un lien de décision n'existe qu'avec elle.
        let faits = Faits::lire(&mut *conn, etab, std::slice::from_ref(&f)).await?;
        if faits.decision(f.id).is_some() != (etape == "decision") {
            return Err(lien_invalide());
        }
        Ok(LienActif {
            fiche: f,
            etape,
            expire_le,
            email,
            personne,
            code_compteur: compteur,
            code_expire_le: code_expire,
            code_essais: essais,
        })
    }

    /// Avant le code : l'établissement, la campagne, l'étape et l'échéance, rien sur l'enfant.
    pub async fn orientation_lien_consulter(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<LienPublicDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .orn_lien_actif(&mut tx, etab, id, jeton, maintenant)
            .await?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        Ok(LienPublicDto {
            etablissement,
            campagne: l.fiche.campagne,
            etape: l.etape,
            expire_le: l.expire_le,
        })
    }

    /// Envoie un code à l'adresse de la fiche personne (jamais à une adresse fournie par l'appelant).
    pub async fn orientation_lien_code(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .orn_lien_actif(&mut tx, etab, id, jeton, maintenant)
            .await?;
        if l.code_compteur >= CODES_PAR_LIEN_MAX {
            return Err(conflit(
                "trop de codes demandés : contactez l'établissement",
            ));
        }
        let compteur = l.code_compteur + 1;
        sqlx::query(
            "UPDATE orn_lien SET code_compteur = $3, code_essais = 0, code_expire_le = $4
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
            to: l.email,
            subject: "Votre code de vérification".into(),
            body_text: format!(
                "Votre code de vérification : {}\n\nIl est valable {CODE_VALIDITE_MIN} minutes. Ne le communiquez à personne.",
                code_lien(id, compteur)?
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

    /// Vérifie le code ; un essai raté est compté et conservé.
    async fn orn_lien_ouvrir(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        code: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<LienActif, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .orn_lien_actif(&mut tx, etab, id, jeton, maintenant)
            .await?;
        let utilisable = l.code_compteur > 0
            && l.code_essais < CODE_ESSAIS_MAX
            && l.code_expire_le.is_some_and(|e| e > maintenant);
        if utilisable && egaux(&code_lien(id, l.code_compteur)?, code.trim()) {
            return Ok(l);
        }
        if utilisable {
            sqlx::query("UPDATE orn_lien SET code_essais = code_essais + 1 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        Err(refus("code incorrect ou expiré"))
    }

    pub async fn orientation_lien_fiche(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
        code: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheDto, EntDbError> {
        let l = self
            .orn_lien_ouvrir(etab, id, jeton, code, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE orn_lien SET ouvert_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut vue = self
            .orn_vue(etab, l.fiche, Qui::Parent, false, l.personne, maintenant)
            .await?;
        // Lecture seule : aucune action.
        vue.actions = ActionsFicheDto::default();
        Ok(vue)
    }
}
