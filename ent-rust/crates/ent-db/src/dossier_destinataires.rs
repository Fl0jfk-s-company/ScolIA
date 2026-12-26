//! Socle 4, lot A11 (§8.12, ADM-60) : **port unique** des responsables à qui écrire au sujet d'un élève.
//!
//! La règle vit ici : vue des liens selon le droit demandé (rubrique ouverte, aucune interdiction), jamais une personne
//! « ne pas solliciter », coordonnées de la **personne** d'abord (compte en repli), préférences de canal.
//! Premiers consommateurs : les envois d'e-mails et de SMS de `foyer_repo` (comportement inchangé). Les autres modules,
//! et `joignables` (ordre d'appel), restent à brancher.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::foyer_repo::DroitLien;

/// Un responsable retenu ; une coordonnée absente ou refusée par ses préférences vaut `None`.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct DestinataireResponsable {
    /// E-mail normalisé (minuscules).
    pub email: Option<String>,
    pub telephone: Option<String>,
}

pub(crate) async fn destinataires_responsables(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    droit: Option<DroitLien>,
) -> Result<Vec<DestinataireResponsable>, sqlx::Error> {
    let vue = DroitLien::vue_sql(droit);
    let sql = format!(
        r#"
        SELECT CASE WHEN COALESCE(pr.canal_email, true)
                    THEN lower(btrim(COALESCE(NULLIF(btrim(p.email), ''), NULLIF(btrim(u.email), '')))) END AS email,
               CASE WHEN COALESCE(pr.canal_sms, true)
                    THEN COALESCE(NULLIF(btrim(p.telephone), ''), NULLIF(btrim(u.telephone), '')) END AS telephone
        FROM {vue} l
        JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
        LEFT JOIN ent_user u ON u.id = p.user_id
        LEFT JOIN ent_personne_preference pr ON pr.personne_id = p.id
        WHERE l.etablissement_id = $1 AND l.eleve_id = $2
          AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                           WHERE nps.etablissement_id = p.etablissement_id
                             AND nps.personne_id = p.id AND nps.ne_pas_solliciter)
        "#
    );
    sqlx::query_as::<_, DestinataireResponsable>(&sql)
        .bind(etablissement_id)
        .bind(eleve_id)
        .fetch_all(conn)
        .await
}
