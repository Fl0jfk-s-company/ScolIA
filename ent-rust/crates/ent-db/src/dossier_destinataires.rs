//! Socle 4, lot A11 (§8.12, ADM-60) : **port unique** des responsables à qui écrire au sujet d'un élève.
//!
//! La règle vit ici : vue des liens selon le droit demandé (rubrique ouverte, aucune interdiction), jamais une personne
//! « ne pas solliciter », coordonnées de la **personne** d'abord (compte en repli), préférences de canal.
//! Consommateurs : les envois d'e-mails et de SMS de `foyer_repo`, les comptes prévenus (`comptes_a_prevenir`), la
//! campagne de fiche de rentrée, l'avis de notes et l'aperçu « qui recevra ». L'ordre d'appel (`joignables`) est dans
//! `dossier_joignables.rs`.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::foyer_repo::DroitLien;

/// Un responsable retenu ; une coordonnée absente ou refusée par ses préférences vaut `None`.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DestinataireResponsable {
    pub personne_id: Uuid,
    /// E-mail normalisé (minuscules).
    pub email: Option<String>,
    pub telephone: Option<String>,
}

pub async fn destinataires_responsables(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    droit: Option<DroitLien>,
) -> Result<Vec<DestinataireResponsable>, sqlx::Error> {
    let vue = DroitLien::vue_sql(droit);
    let sql = format!(
        r#"
        SELECT l.personne_id,
               CASE WHEN COALESCE(pr.canal_email, true)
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

/// Comptes des responsables à prévenir (dans l'ENT ou par push) : même règle que les courriels, limitée à ceux qui
/// ont un compte ; `membre_parent` exige en plus que le compte soit encore « parent » de l'établissement.
pub async fn comptes_a_prevenir(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    droit: Option<DroitLien>,
    membre_parent: bool,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let vue = DroitLien::vue_sql(droit);
    let sql = format!(
        "SELECT DISTINCT l.user_id FROM {vue} l
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL
            AND (NOT $3 OR EXISTS (SELECT 1 FROM ent_membership m
                                    WHERE m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
                                      AND m.role = 'parent'))
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                             WHERE nps.etablissement_id = l.etablissement_id AND nps.personne_id = l.personne_id
                               AND nps.ne_pas_solliciter)"
    );
    sqlx::query_scalar(&sql)
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(membre_parent)
        .fetch_all(conn)
        .await
}

/// Personnes titulaires de l'autorité parentale que l'établissement peut solliciter (avec ou sans compte).
pub async fn titulaires_a_solliciter(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT l.personne_id
           FROM ent_eleve_lien_famille l
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.personne_id IS NOT NULL
            AND l.autorite_parentale
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve r
                             WHERE r.etablissement_id = l.etablissement_id
                               AND r.personne_id = l.personne_id AND r.ne_pas_solliciter)
          ORDER BY 1",
    )
    .bind(etablissement_id)
    .bind(eleve_id)
    .fetch_all(conn)
    .await
}
