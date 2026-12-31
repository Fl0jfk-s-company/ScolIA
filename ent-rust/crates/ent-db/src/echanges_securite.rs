//! Socle 9, lots X7 et X8 : ce qui protège les échanges. Trace d'export **par personne** (ITP-56, ITP-131), passkey
//! récente pour les gestes irréversibles (★, D-009), suspension et révocation d'un rattachement à un compte externe
//! (ITP-77, ITP-135) et journal des connexions refusées (ITP-81).

use chrono::{DateTime, Utc};
use ent_auth::Role;
use ent_types::echanges_ecrans::TransmissionDto;
use ent_types::sso::{SsoLienDto, SsoRefusDto};
use uuid::Uuid;

use crate::internat_nuit::refus;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Une passkey « récente » : la session a été ouverte par passkey il y a moins de ce délai.
pub const PASSKEY_RECENTE_MIN: i32 = 15;

/// De qui un export porte des données.
pub enum PersonnesExport {
    Aucune,
    Liste(Vec<(&'static str, Uuid)>),
    /// Les élèves d'une classe (toute casse) ; sans classe, tous les élèves présents.
    Eleves(Option<String>),
}

impl PgEnt {
    /// Refuse un geste ★ si la session n'a pas été ouverte par passkey depuis moins de [`PASSKEY_RECENTE_MIN`] minutes.
    pub async fn exiger_passkey_recente(
        &self,
        etab: Uuid,
        user: Uuid,
        session: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT assurance = 'passkey' AND created_at >= now() - make_interval(mins => $4) FROM ent_session \
              WHERE id = $1 AND etablissement_id = $2 AND user_id = $3 AND revoked_at IS NULL",
        )
        .bind(session)
        .bind(etab)
        .bind(user)
        .bind(PASSKEY_RECENTE_MIN)
        .fetch_optional(&mut *tx)
        .await?;
        if ok == Some(true) {
            Ok(())
        } else {
            Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "Ce geste demande une connexion par passkey de moins de 15 minutes : déconnectez-vous, reconnectez-vous \
                 avec votre passkey, puis recommencez.",
            ))
        }
    }

    /// R-PS36 (PSC-241, INT-253) : une annonce de la famille depuis un appareil inconnu (compte pourvu d'une passkey,
    /// session ouverte sans elle et sans appareil enrôlé) doit être confirmée par une connexion passkey.
    pub async fn exiger_appareil_reconnu(
        &self,
        etab: Uuid,
        user: Uuid,
        session: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT s.assurance = 'passkey' OR s.appareil_id IS NOT NULL
                    OR NOT EXISTS (SELECT 1 FROM ent_passkey_credential p WHERE p.user_id = s.user_id)
               FROM ent_session s
              WHERE s.id = $1 AND s.etablissement_id = $2 AND s.user_id = $3 AND s.revoked_at IS NULL",
        )
        .bind(session)
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
        if ok == Some(true) {
            Ok(())
        } else {
            Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "Appareil non reconnu : pour annoncer une absence ou un départ, reconnectez-vous avec votre passkey.",
            ))
        }
    }

    /// Inscrit un export au registre et les personnes dont il porte des données. Le droit est vérifié par l'export.
    pub async fn exports_tracer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        type_export: &str,
        perimetre: &str,
        qui: PersonnesExport,
    ) -> Result<Uuid, EntDbError> {
        let perimetre: String = perimetre.chars().take(200).collect();
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_ech_export (id, etablissement_id, type_export, perimetre, nb_personnes, cree_par) \
             VALUES ($1, $2, $3, $4, NULL, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(type_export)
        .bind(perimetre)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        let nb = match qui {
            PersonnesExport::Aucune => None,
            PersonnesExport::Liste(l) => {
                let (natures, ids): (Vec<String>, Vec<Uuid>) = l.into_iter().map(|(n, i)| (n.to_string(), i)).unzip();
                Some(
                    sqlx::query(
                        "INSERT INTO ent_ech_export_personne (etablissement_id, export_id, nature, personne_id) \
                         SELECT $1, $2, n, i FROM unnest($3::text[], $4::uuid[]) AS t(n, i) ON CONFLICT DO NOTHING",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(natures)
                    .bind(ids)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected(),
                )
            }
            PersonnesExport::Eleves(classe) => Some(
                sqlx::query(
                    "INSERT INTO ent_ech_export_personne (etablissement_id, export_id, nature, personne_id) \
                     SELECT $1, $2, 'eleve', e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.status = 'actif' \
                        AND e.fusionne_dans IS NULL AND ($3::text IS NULL OR lower(e.classe) = lower($3))",
                )
                .bind(etab)
                .bind(id)
                .bind(classe.filter(|c| !c.trim().is_empty()))
                .execute(&mut *tx)
                .await?
                .rows_affected(),
            ),
        };
        if let Some(n) = nb {
            sqlx::query("UPDATE ent_ech_export SET nb_personnes = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(i32::try_from(n).unwrap_or(i32::MAX))
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Les exports qui ont porté les données d'un élève (`exports.officiels`) : quoi, quand, par qui, jamais de valeur.
    pub async fn exports_traces_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<TransmissionDto>, EntDbError> {
        self.exiger_export_officiel(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(String, DateTime<Utc>, Option<String>, String)> = sqlx::query_as(
            "SELECT x.type_export, x.cree_le, COALESCE(NULLIF(btrim(u.display_name), ''), u.email), e.prenom || ' ' || e.nom \
               FROM ent_ech_export_personne p \
               JOIN ent_ech_export x ON x.id = p.export_id AND x.etablissement_id = p.etablissement_id \
               JOIN ent_eleve e ON e.id = p.personne_id AND e.etablissement_id = p.etablissement_id \
               LEFT JOIN ent_user u ON u.id = x.cree_par \
              WHERE p.etablissement_id = $1 AND p.nature = 'eleve' AND p.personne_id = $2 \
              ORDER BY x.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(|(type_export, le, par, personne)| TransmissionDto {
                type_export,
                le,
                par,
                personne,
            })
            .collect())
    }

    /// « À qui mes données ont été transmises » (ITP-131) : le responsable pour ses enfants sur qui il a l'autorité
    /// parentale, l'élève majeur pour lui-même. Aucun nom d'agent, aucune valeur.
    pub async fn exports_mes_transmissions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<TransmissionDto>, EntDbError> {
        let requete = match Role::parse(role) {
            Some(Role::Parent) => {
                "SELECT eleve_id FROM ent_eleve_lien_rubrique \
                  WHERE etablissement_id = $1 AND user_id = $2 AND rubrique = 'cahier' AND autorite_parentale"
            }
            Some(Role::Eleve) => {
                "SELECT c.eleve_id FROM ent_eleve_compte c JOIN ent_eleve e ON e.id = c.eleve_id \
                  WHERE c.etablissement_id = $1 AND c.user_id = $2 \
                    AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1))"
            }
            _ => return Ok(Vec::new()),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(requete)
            .bind(etab)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await?;
        let l: Vec<(String, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT x.type_export, x.cree_le, e.prenom || ' ' || e.nom FROM ent_ech_export_personne p \
               JOIN ent_ech_export x ON x.id = p.export_id AND x.etablissement_id = p.etablissement_id \
               JOIN ent_eleve e ON e.id = p.personne_id AND e.etablissement_id = p.etablissement_id \
              WHERE p.etablissement_id = $1 AND p.nature = 'eleve' AND p.personne_id = ANY($2) \
              ORDER BY x.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(|(type_export, le, personne)| TransmissionDto {
                type_export,
                le,
                par: None,
                personne,
            })
            .collect())
    }

    // ------------------------------------------------------------------------------- rattachements

    fn exiger_direction(role: &str) -> Result<(), EntDbError> {
        match Role::parse(role) {
            Some(Role::Admin | Role::Direction) => Ok(()),
            _ => Err(EntDbError::Forbidden),
        }
    }

    /// Les comptes rattachés aux fournisseurs de l'établissement.
    pub async fn sso_liens_etablissement_a(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<SsoLienDto>, EntDbError> {
        Self::exiger_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, Uuid, String, String, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT i.id, i.user_id, COALESCE(NULLIF(btrim(u.display_name), ''), u.email), p.libelle, i.created_at, \
                    i.suspendu_le, i.suspendu_motif \
               FROM ent_oidc_identity i JOIN ent_oidc_provider p ON p.id = i.provider_id JOIN ent_user u ON u.id = i.user_id \
              WHERE p.etablissement_id = $1 ORDER BY 3, 4 LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(
                |(id, user_id, personne, fournisseur, lie_le, suspendu_le, motif)| SsoLienDto {
                    id,
                    user_id,
                    personne,
                    fournisseur,
                    lie_le,
                    suspendu_le,
                    motif,
                },
            )
            .collect())
    }

    async fn sso_compte_du_lien(
        &self,
        etab: Uuid,
        lien: Uuid,
    ) -> Result<(Uuid, String), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query_as(
            "SELECT i.user_id, p.slug FROM ent_oidc_identity i JOIN ent_oidc_provider p ON p.id = i.provider_id \
              WHERE p.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(lien)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(crate::vie_scolaire::introuvable)
    }

    async fn fermer_sessions_de(&self, etab: Uuid, user: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_session SET revoked_at = now() WHERE etablissement_id = $1 AND user_id = $2 AND revoked_at IS NULL")
            .bind(etab)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    fn motif_requis(motif: &str) -> Result<String, EntDbError> {
        let m = motif.trim();
        if m.chars().count() < 5 || m.chars().count() > 300 {
            return Err(refus("indiquez un motif de 5 à 300 caractères"));
        }
        Ok(m.to_string())
    }

    /// ITP-77 : suspend un rattachement (le compte externe ne connecte plus et ne peut pas être relié à nouveau) et
    /// ferme les sessions ouvertes de la personne dans l'établissement.
    pub async fn sso_suspendre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_direction(role)?;
        let motif = Self::motif_requis(motif)?;
        let (user, slug) = self.sso_compte_du_lien(etab, lien).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_oidc_identity SET suspendu_le = now(), suspendu_par = $2, suspendu_motif = $3 WHERE id = $1")
            .bind(lien)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.fermer_sessions_de(etab, user).await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            role,
            "sso_suspension",
            &format!("Compte externe « {slug} » suspendu : {motif}"),
        )
        .await;
        Ok(())
    }

    pub async fn sso_reactiver_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien: Uuid,
    ) -> Result<(), EntDbError> {
        Self::exiger_direction(role)?;
        let (_, slug) = self.sso_compte_du_lien(etab, lien).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_oidc_identity SET suspendu_le = NULL, suspendu_par = NULL, suspendu_motif = NULL WHERE id = $1")
            .bind(lien)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            role,
            "sso_reactivation",
            &format!("Compte externe « {slug} » réactivé"),
        )
        .await;
        Ok(())
    }

    /// ITP-77 : retire un rattachement ; la personne pourra lier à nouveau son compte.
    pub async fn sso_revoquer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_direction(role)?;
        let motif = Self::motif_requis(motif)?;
        let (user, slug) = self.sso_compte_du_lien(etab, lien).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("DELETE FROM ent_oidc_identity WHERE id = $1")
            .bind(lien)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.fermer_sessions_de(etab, user).await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            role,
            "sso_revocation",
            &format!("Compte externe « {slug} » révoqué : {motif}"),
        )
        .await;
        Ok(())
    }

    /// ITP-135 : suspend tous les rattachements d'une personne dans l'établissement et ferme ses sessions.
    pub async fn sso_revocation_generale_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        user: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_direction(role)?;
        let motif = Self::motif_requis(motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE ent_oidc_identity i SET suspendu_le = now(), suspendu_par = $3, suspendu_motif = $4 \
               FROM ent_oidc_provider p WHERE p.id = i.provider_id AND p.etablissement_id = $1 AND i.user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .bind(actor)
        .bind(&motif)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.fermer_sessions_de(etab, user).await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            role,
            "sso_revocation_generale",
            &format!("Accès par compte externe coupé : {motif}"),
        )
        .await;
        Ok(())
    }

    /// Note une connexion refusée. Une panne d'écriture ne change pas le refus.
    pub(crate) async fn sso_noter_refus(
        &self,
        etab: Uuid,
        fournisseur: &str,
        motif: &str,
        user: Option<Uuid>,
    ) {
        let ecrit = async {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query("INSERT INTO ent_sso_refus (id, etablissement_id, fournisseur, motif, user_id) VALUES ($1,$2,$3,$4,$5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(fournisseur)
                .bind(motif)
                .bind(user)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok::<(), EntDbError>(())
        };
        if let Err(e) = ecrit.await {
            tracing::warn!(error = %e, "refus SSO non journalisé");
        }
    }

    /// ITP-81 : les 200 dernières connexions refusées.
    pub async fn sso_refus_a(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<SsoRefusDto>, EntDbError> {
        Self::exiger_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(DateTime<Utc>, String, String, Option<String>)> = sqlx::query_as(
            "SELECT r.le, r.fournisseur, r.motif, COALESCE(NULLIF(btrim(u.display_name), ''), u.email) \
               FROM ent_sso_refus r LEFT JOIN ent_user u ON u.id = r.user_id \
              WHERE r.etablissement_id = $1 ORDER BY r.le DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(|(le, fournisseur, motif, personne)| SsoRefusDto {
                le,
                fournisseur,
                motif,
                personne,
            })
            .collect())
    }
}
