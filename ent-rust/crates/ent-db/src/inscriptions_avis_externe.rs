//! INS-54 : avis d'un tiers (club, conservatoire, section internationale) sans compte. Le tiers ne voit que le nom,
//! le prénom, le niveau visé et la question ; son lien expire en sept jours et ne sert qu'une fois ; la famille est
//! informée (R-I23). La réponse est un avis interne : jamais rendue à la famille ni au tiers.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::inscriptions_avis_externe::{
    AvisExterneDto, AvisExternePublicDto, DemandeAvisExterneBody, ReponseAvisExterneBody,
    JOURS_LIEN_AVIS_EXTERNE,
};
use uuid::Uuid;

use crate::inscriptions::{commit, conflit, db, dossier_tx, introuvable, invalide, suivi_tx};
use crate::inscriptions_accords::nom_etablissement_tx;
use crate::inscriptions_decisions::{dossier_visible_tx, ecarte_tx};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const SENS: [&str; 4] = ["favorable", "reserve", "defavorable", "sans_avis"];

/// Jeton du lien, dérivé de l'identifiant (jamais stocké) comme les demandes d'accord.
pub(crate) fn jeton_avis_externe(id: Uuid) -> Result<String, String> {
    let sb = ent_auth::SecretBox::from_env().map_err(|e| e.to_string())?;
    sb.hmac_hex("avis-externe-v1", id.as_bytes())
        .map_err(|e| e.to_string())
}

fn lien_invalide() -> EntDbError {
    invalide("ce lien n'est plus valable")
}

fn verifier_jeton(id: Uuid, jeton: &str) -> Result<(), EntDbError> {
    if jeton.is_empty() || jeton.len() > 256 {
        return Err(lien_invalide());
    }
    match jeton_avis_externe(id) {
        Ok(j)
            if ent_object::sha256_hex(j.as_bytes()) == ent_object::sha256_hex(jeton.as_bytes()) =>
        {
            Ok(())
        }
        _ => Err(lien_invalide()),
    }
}

type Ligne = (
    Uuid,
    String,
    String,
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<String>,
);

impl PgEnt {
    pub async fn demander_avis_externe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
        b: &DemandeAvisExterneBody,
    ) -> Result<Vec<AvisExterneDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let organisme = b.organisme.trim();
        let question = b.question.trim();
        let email = b.email.trim().to_lowercase();
        if organisme.is_empty() || organisme.chars().count() > 200 {
            return Err(invalide("organisme : de 1 à 200 caractères"));
        }
        if !(3..=1000).contains(&question.chars().count()) {
            return Err(invalide("question : de 3 à 1000 caractères"));
        }
        if !email.contains('@') || email.len() > 254 {
            return Err(invalide("adresse e-mail illisible"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, dossier).await?;
        if ecarte_tx(&mut tx, etab, dossier, actor).await? {
            return Err(introuvable());
        }
        if d.nature != "admission" {
            return Err(conflit("les avis concernent les admissions"));
        }
        if matches!(
            d.statut.as_str(),
            "brouillon" | "refuse" | "validee" | "desistement"
        ) {
            return Err(conflit("ce dossier n'est plus à l'étude"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_inscription_avis_externe
                (id, etablissement_id, dossier_id, organisme, email, question, expire_le, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6, now() + make_interval(days => $7::int), $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(organisme)
        .bind(&email)
        .bind(question)
        .bind(i32::try_from(JOURS_LIEN_AVIS_EXTERNE).unwrap_or(7))
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        let mut envois = vec![(
            format!("avis-externe:{id}"),
            email.clone(),
            "Demande d'avis sur une candidature",
            format!(
                "Bonjour,\n\n{etablissement} souhaite recueillir votre avis sur une candidature.\n\n\
                 Ouvrez ce lien (il ne sert qu'une fois, pendant {JOURS_LIEN_AVIS_EXTERNE} jours) : {{LIEN}}\n\n\
                 Aucun compte n'est nécessaire.\n"
            ),
        )];
        if let Some(famille) = d.deposant_email.clone() {
            envois.push((
                format!("avis-externe-famille:{id}"),
                famille,
                "Un avis extérieur est demandé",
                format!(
                    "Bonjour,\n\nPour étudier la candidature de {}, {etablissement} demande l'avis de {organisme}. \
                     Seuls le nom, le prénom et le niveau demandé lui sont communiqués.\n",
                    d.eleve_prenom
                ),
            ));
        }
        for (cle, destinataire, sujet, corps) in envois {
            sqlx::query(
                "INSERT INTO ent_inscription_envoi
                    (id, etablissement_id, dossier_id, cle, kind, destinataire, sujet, corps)
                 VALUES ($1,$2,$3,$4,'information',$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(dossier)
            .bind(cle)
            .bind(destinataire)
            .bind(sujet)
            .bind(corps)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        suivi_tx(
            &mut tx,
            etab,
            dossier,
            "avis",
            None,
            Some("Avis extérieur demandé"),
            false,
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        self.avis_externes_for_actor(etab, actor, role, dossier)
            .await
    }

    /// La direction lit tout ; un autre membre du personnel ne lit que ce qu'il a demandé.
    pub async fn avis_externes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<AvisExterneDto>, EntDbError> {
        let (_, decider, _) = self.ins_personnel(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        dossier_visible_tx(&mut tx, etab, actor, dossier).await?;
        self.exiger_dossier_montre_tx(&mut tx, etab, actor, role, dossier)
            .await?;
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT id, organisme, email, question, expire_le, repondu_le, sens, texte
               FROM ent_inscription_avis_externe
              WHERE etablissement_id = $1 AND dossier_id = $2 AND ($3 OR cree_par = $4)
              ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(dossier)
        .bind(decider)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.into_iter()
            .map(|l| AvisExterneDto {
                id: l.0,
                organisme: l.1,
                email: l.2,
                question: l.3,
                expire_le: l.4,
                repondu_le: l.5,
                sens: l.6,
                texte: l.7,
            })
            .collect())
    }

    /// Ce que le tiers voit. Lien expiré, déjà utilisé ou faux : même réponse.
    pub async fn consulter_avis_externe(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
    ) -> Result<AvisExternePublicDto, EntDbError> {
        verifier_jeton(id, jeton)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT d.eleve_nom, d.eleve_prenom, d.niveau_demande, a.question
               FROM ent_inscription_avis_externe a
               JOIN ent_inscription_dossier d
                 ON d.etablissement_id = a.etablissement_id AND d.id = a.dossier_id
              WHERE a.etablissement_id = $1 AND a.id = $2 AND a.repondu_le IS NULL AND a.expire_le > now()",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let l = l.ok_or_else(lien_invalide)?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        commit(tx).await?;
        Ok(AvisExternePublicDto {
            etablissement,
            eleve_nom: l.0,
            eleve_prenom: l.1,
            niveau_vise: l.2,
            question: l.3,
        })
    }

    pub async fn repondre_avis_externe(
        &self,
        etab: Uuid,
        b: &ReponseAvisExterneBody,
    ) -> Result<(), EntDbError> {
        verifier_jeton(b.id, &b.jeton)?;
        if !SENS.contains(&b.sens.as_str()) {
            return Err(invalide("sens de l'avis inconnu"));
        }
        let texte = b.texte.trim();
        if texte.chars().count() > 2000 {
            return Err(invalide("2000 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dossier: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_inscription_avis_externe SET repondu_le = now(), sens = $3, texte = $4
              WHERE etablissement_id = $1 AND id = $2 AND repondu_le IS NULL AND expire_le > now()
              RETURNING dossier_id",
        )
        .bind(etab)
        .bind(b.id)
        .bind(&b.sens)
        .bind(texte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let dossier = dossier.ok_or_else(lien_invalide)?;
        suivi_tx(
            &mut tx,
            etab,
            dossier,
            "avis",
            None,
            Some("Avis extérieur reçu"),
            false,
            None,
        )
        .await?;
        commit(tx).await
    }
}
