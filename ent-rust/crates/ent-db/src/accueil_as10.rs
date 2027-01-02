//! Socle 14, AS10 : avis aux adultes pendant une alerte, signal d'un témoin, décisions de la cellule de crise.
//!
//! * À l'ouverture et à la levée d'une alerte, **chaque personnel** reçoit un avis (ENT) et un **push immédiat** (heures
//!   calmes et préférences ignorées), sauf si l'établissement l'a coupé. Un exercice porte le mot « EXERCICE » partout.
//!   Les familles restent jointes par les « Alertes d'urgence » (socle 8), à la main de la direction.
//! * **Tout personnel** peut signaler un danger (nature, lieu) : la direction et les porteurs de `accueil.alerte` sont
//!   prévenus aussitôt.
//! * Décisions de la cellule : texte horodaté, ajout seul.

use crate::internat_nuit::{db, refus};
use crate::notifications::{notifier_personne, planifier_push_immediat, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::{Action, Role};
use ent_types::accueil::*;
use sqlx::PgConnection;
use uuid::Uuid;

const KIND_ALERTE: &str = "accueil.alerte";
const KIND_DANGER: &str = "accueil.danger";

fn libelle_kind(kind: &str) -> &'static str {
    match kind {
        "incendie" => "incendie",
        "intrusion" => "intrusion",
        "confinement" => "confinement",
        "evacuation" => "évacuation",
        _ => "alerte",
    }
}

/// Titre et texte de l'avis d'alerte (aucun nom, aucun lieu : écran verrouillé).
pub fn texte_alerte(kind: &str, exercice: bool, levee: bool) -> (String, String) {
    let prefixe = if exercice { "EXERCICE — " } else { "" };
    let nature = libelle_kind(kind);
    if levee {
        return (
            format!("{prefixe}Fin d'alerte"),
            format!(
                "{prefixe}L'alerte ({nature}) est levée. Suivez les consignes de la direction."
            ),
        );
    }
    let silence = if kind == "intrusion" {
        " Passez votre téléphone en silencieux."
    } else {
        ""
    };
    (
        format!("{prefixe}ALERTE — {nature}"),
        format!("{prefixe}Alerte en cours ({nature}) : appliquez les consignes du PPMS et ouvrez ScolIA pour le comptage.{silence}"),
    )
}

pub(crate) async fn remettre(
    conn: &mut PgConnection,
    etab: Uuid,
    comptes: &[Uuid],
    kind: &'static str,
    titre: &str,
    corps: &str,
    objet: Uuid,
    cle: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let source = crate::notif_modules::uuid_stable(cle);
    for user in comptes {
        notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: *user,
                kind,
                titre,
                corps,
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: objet,
                cle_dedup: cle.to_string(),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push"],
            },
            source,
            maintenant,
        )
        .await?;
        planifier_push_immediat(
            conn, etab, *user, kind, titre, corps, cle, objet, maintenant,
        )
        .await?;
    }
    Ok(())
}

pub(crate) async fn personnels(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    let membres: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT user_id, role FROM ent_membership WHERE etablissement_id = $1 ORDER BY user_id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut v: Vec<Uuid> = membres
        .into_iter()
        .filter(|(_, r)| Role::parse(r).is_some_and(|r| r.is_staff()))
        .map(|(u, _)| u)
        .collect();
    v.dedup();
    Ok(v)
}

pub(crate) async fn prevenir_personnels(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    alerte: Uuid,
    kind: &str,
    exercice: bool,
    levee: bool,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let actif: Option<bool> = sqlx::query_scalar(
        "SELECT prevenir_personnels FROM ent_accueil_alerte_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    if actif == Some(false) {
        return Ok(());
    }
    let comptes = personnels(tx, etab).await?;
    let (titre, corps) = texte_alerte(kind, exercice, levee);
    let cle = format!(
        "accueil.alerte:{alerte}:{}",
        if levee { "levee" } else { "ouverte" }
    );
    remettre(
        tx,
        etab,
        &comptes,
        KIND_ALERTE,
        &titre,
        &corps,
        alerte,
        &cle,
        maintenant,
    )
    .await
}

impl PgEnt {
    /// Un témoin signale un danger (tout personnel). La direction et les porteurs de `accueil.alerte` sont prévenus.
    pub async fn signaler_danger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DangerSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "réservé aux personnels",
            ));
        }
        if !crate::accueil_ac4::KINDS_ALERTE.contains(&b.kind.as_str()) {
            return Err(refus("nature d'alerte inconnue"));
        }
        let lieu = b.lieu.trim();
        if lieu.is_empty() || lieu.chars().count() > 120 || lieu.chars().any(char::is_control) {
            return Err(refus("indiquez le lieu (120 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_danger (id, etablissement_id, auteur_id, kind, lieu, signale_le)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(actor)
        .bind(&b.kind)
        .bind(lieu)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let comptes = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::AccueilAlerte)
            .await?;
        let titre = "Danger signalé";
        let corps = format!(
            "Un personnel signale un danger ({}) : ouvrez ScolIA.",
            libelle_kind(&b.kind)
        );
        remettre(
            &mut tx,
            etab,
            &comptes,
            KIND_DANGER,
            titre,
            &corps,
            id,
            &format!("accueil.danger:{id}"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Signaux non traités (droit `accueil.alerte`).
    pub async fn dangers_ouverts_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DangerDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT d.id, d.kind, d.lieu, coalesce(nullif(u.display_name, ''), u.email), d.signale_le
               FROM ent_accueil_danger d JOIN ent_user u ON u.id = d.auteur_id
              WHERE d.etablissement_id = $1 AND d.traite_le IS NULL ORDER BY d.signale_le DESC LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, kind, lieu, auteur, signale_le)| DangerDto {
                id,
                kind,
                lieu,
                auteur,
                signale_le,
            })
            .collect())
    }

    /// Le signal est traité (droit `accueil.alerte`). `false` : inconnu ou déjà traité.
    pub async fn traiter_danger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_danger SET traite_par = $3, traite_le = $4
              WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        // Le signal traité entre dans la main courante (ACS-234).
        if n > 0 {
            let (kind, lieu): (String, String) =
                sqlx::query_as("SELECT kind, lieu FROM ent_accueil_danger WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            crate::accueil_ac6::inscrire_fait_depuis(
                &mut tx,
                etab,
                actor,
                "securite",
                &format!("Signal de danger traité ({}) : {lieu}", libelle_kind(&kind)),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n > 0)
    }

    /// Inscrit une décision de la cellule de crise (alerte encore ouverte ou levée).
    pub async fn noter_decision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte: Uuid,
        b: &DecisionSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let texte = b.texte.trim();
        if texte.is_empty() || texte.chars().count() > 500 {
            return Err(refus("décision : 1 à 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_accueil_alerte WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(alerte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_decision (id, etablissement_id, alerte_id, auteur_id, texte, saisie_le)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(alerte)
        .bind(actor)
        .bind(texte)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn decisions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte: Uuid,
    ) -> Result<Vec<DecisionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT d.id, d.texte, coalesce(nullif(u.display_name, ''), u.email), d.saisie_le
               FROM ent_accueil_decision d JOIN ent_user u ON u.id = d.auteur_id
              WHERE d.etablissement_id = $1 AND d.alerte_id = $2 ORDER BY d.saisie_le",
        )
        .bind(etab)
        .bind(alerte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, texte, auteur, saisie_le)| DecisionDto {
                id,
                texte,
                auteur,
                saisie_le,
            })
            .collect())
    }

    pub async fn alerte_reglage_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<AlerteReglageDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Option<bool> =
            sqlx::query_scalar("SELECT prevenir_personnels FROM ent_accueil_alerte_reglage WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AlerteReglageDto {
            prevenir_personnels: v.unwrap_or(true),
        })
    }

    pub async fn alerte_regler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        r: AlerteReglageDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_accueil_alerte_reglage (etablissement_id, prevenir_personnels, modifie_par, modifie_le)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id) DO UPDATE SET prevenir_personnels = EXCLUDED.prevenir_personnels,
                    modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(etab)
        .bind(r.prevenir_personnels)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::texte_alerte;

    #[test]
    fn un_exercice_se_dit_exercice_et_l_intrusion_demande_le_silence() {
        let (t, c) = texte_alerte("intrusion", true, false);
        assert!(t.starts_with("EXERCICE") && c.starts_with("EXERCICE") && c.contains("silencieux"));
        assert!(!texte_alerte("incendie", false, false)
            .1
            .contains("silencieux"));
        assert!(texte_alerte("incendie", false, true).0.contains("Fin"));
    }
}
