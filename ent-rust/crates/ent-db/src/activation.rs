//! Socle 28, lot MS6 : suivi de l'activation des comptes, relances à J+3 et J+10, activation au guichet après constat d'identité.
//! Les invitations elles-mêmes restent dans `comptes_invitations`. Aucun secret n'est gardé : le lien du guichet est montré une fois.

use crate::internat_nuit::{conflit, db, refus};
use crate::portes::{journal_mes, COMPTE_ACTIVE};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_auth::{generate_reset_token, Action, Role};
use ent_types::mise_en_service::*;
use uuid::Uuid;

/// Relances envoyées au plus par établissement et par passage (S-564 : lots étalés).
const RELANCES_PAR_PASSAGE: i64 = 100;
/// Durée du lien donné au guichet.
const GUICHET_MINUTES: i64 = 15;

type Compte6 = (String, i64, i64, i64, i64, i64);

fn ligne(
    (libelle, comptes, invites, actives, avec_passkey, en_erreur): Compte6,
) -> LigneActivation {
    LigneActivation {
        libelle,
        comptes,
        invites,
        actives,
        avec_passkey,
        en_erreur,
    }
}

/// Invitation restée sans suite et fermée (S-569), sur `u` et l'établissement `$1`. Une invitation plus récente la rouvre.
pub(crate) const FERMEE: &str = "EXISTS (SELECT 1 FROM mes_activation_fermee f
    WHERE f.etablissement_id = $1 AND f.compte_id = u.id AND f.le > coalesce(u.derniere_invitation_le, '-infinity'))";

/// Colonnes de comptage communes aux populations et aux classes, sur `u` (compte).
fn compteurs() -> String {
    format!(
        "count(DISTINCT u.id),
         count(DISTINCT u.id) FILTER (WHERE NOT {COMPTE_ACTIVE} AND u.derniere_invitation_le IS NOT NULL AND NOT {FERMEE}),
         count(DISTINCT u.id) FILTER (WHERE {COMPTE_ACTIVE}),
         count(DISTINCT u.id) FILTER (WHERE EXISTS (SELECT 1 FROM ent_passkey_credential k2 WHERE k2.user_id = u.id)),
         count(DISTINCT u.id) FILTER (WHERE NOT {COMPTE_ACTIVE} AND EXISTS (SELECT 1 FROM mes_relance e
             WHERE e.etablissement_id = $1 AND e.compte_id = u.id AND e.resultat = 'echec'))"
    )
}

impl PgEnt {
    pub async fn activation_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<SuiviActivation, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ComptesActiverLot)
            .await?;
        let c = compteurs();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let populations: Vec<Compte6> = sqlx::query_as(&format!(
            "SELECT CASE WHEN m.role = 'parent' THEN 'Familles' WHEN m.role = 'eleve' THEN 'Élèves'
                         WHEN m.role = 'prof' THEN 'Professeurs' ELSE 'Autres personnels' END AS population, {c}
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND ent_acces_ouvert(u.id, $1) GROUP BY 1 ORDER BY 1"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes: Vec<Compte6> = sqlx::query_as(&format!(
            "SELECT coalesce(nullif(btrim(x.classe), ''), 'Sans classe'), {c}
               FROM (SELECT e.classe, ec.user_id FROM ent_eleve e
                       JOIN ent_eleve_compte ec ON ec.etablissement_id = e.etablissement_id AND ec.eleve_id = e.id
                      WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
                     UNION
                     SELECT e.classe, p.user_id FROM ent_eleve e
                       JOIN ent_eleve_lien_famille_sollicitable l
                         ON l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
                       JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                      WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
                        AND p.user_id IS NOT NULL) x
               JOIN ent_user u ON u.id = x.user_id
              GROUP BY 1 ORDER BY 1"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let r = crate::portes::reglage(&mut tx, etab).await?;
        let fermes: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND ent_acces_ouvert(u.id, $1) AND NOT {COMPTE_ACTIVE} AND {FERMEE}"
        ))
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Un élève en confidentialité renforcée ou une adresse protégée n'est pas nommé ici : il reste compté.
        let erreurs: Vec<(Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(&format!(
            "SELECT DISTINCT ON (u.id) u.id, coalesce(nullif(btrim(u.display_name), ''), u.email), u.email, r.le
               FROM mes_relance r JOIN ent_user u ON u.id = r.compte_id
               JOIN ent_membership m ON m.user_id = u.id AND m.etablissement_id = $1
              WHERE r.etablissement_id = $1 AND r.resultat = 'echec' AND NOT {COMPTE_ACTIVE} AND m.role <> 'eleve'
                AND NOT EXISTS (SELECT 1 FROM ent_personne pe JOIN ent_personne_reserve pr
                                    ON pr.etablissement_id = pe.etablissement_id AND pr.personne_id = pe.id
                                 WHERE pe.etablissement_id = $1 AND pe.user_id = u.id AND pr.ne_pas_solliciter)
              ORDER BY u.id, r.le DESC LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(SuiviActivation {
            populations: populations.into_iter().map(ligne).collect(),
            classes: classes.into_iter().map(ligne).collect(),
            relances_auto: r.relances_auto,
            fermes,
            invitations_jours: r.invitations_jours,
            relance_premiere_jours: r.relance_premiere_jours,
            relance_seconde_jours: r.relance_seconde_jours,
            adresses_en_erreur: erreurs
                .into_iter()
                .map(|(compte_id, nom, courriel, le)| AdresseEnErreur {
                    compte_id,
                    nom,
                    courriel,
                    le,
                })
                .collect(),
        })
    }

    /// Relances d'un établissement : deux au plus, aux délais réglés (trois puis dix jours par défaut) après l'invitation. Rien vers les familles tant que
    /// leur porte est fermée ; rien à qui a demandé à ne pas être sollicité.
    pub async fn activation_relancer(
        &self,
        etab: Uuid,
        url: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<i64, EntDbError> {
        if url.trim().is_empty() || !self.mailer().is_ready() {
            return Ok(0);
        }
        let o = self.ouverture(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dus: Vec<(Uuid, String, i16)> = sqlx::query_as(&format!(
            "SELECT u.id, m.role, (1 + coalesce(d.rang, 0))::smallint
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
               LEFT JOIN LATERAL (SELECT max(rang) AS rang, bool_or(resultat = 'echec') AS echec FROM mes_relance
                                   WHERE etablissement_id = $1 AND compte_id = u.id) d ON true
              WHERE m.etablissement_id = $1 AND u.activation_attendue AND NOT {COMPTE_ACTIVE} AND ent_acces_ouvert(u.id, $1)
                AND coalesce((SELECT relances_auto FROM mes_reglage WHERE etablissement_id = $1), true)
                AND NOT coalesce(d.echec, false)
                AND NOT {FERMEE}
                AND u.premiere_invitation_le <= $2 - make_interval(days => CASE coalesce(d.rang, 0)
                        WHEN 0 THEN coalesce((SELECT relance_premiere_jours FROM mes_reglage WHERE etablissement_id = $1), 3)::int
                        WHEN 1 THEN coalesce((SELECT relance_seconde_jours FROM mes_reglage WHERE etablissement_id = $1), 10)::int
                        ELSE 100000 END)
                AND u.derniere_invitation_le <= $2 - interval '24 hours'
                AND NOT EXISTS (SELECT 1 FROM eleve_compte_suspendu cs WHERE cs.etablissement_id = $1 AND cs.user_id = u.id)
                AND NOT EXISTS (SELECT 1 FROM ent_personne pe JOIN ent_personne_reserve pr
                                    ON pr.etablissement_id = pe.etablissement_id AND pr.personne_id = pe.id
                                 WHERE pe.etablissement_id = $1 AND pe.user_id = u.id AND pr.ne_pas_solliciter)
              ORDER BY u.premiere_invitation_le, u.id LIMIT $3"
        ))
        .bind(etab)
        .bind(maintenant)
        .bind(RELANCES_PAR_PASSAGE)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut n = 0;
        for (compte, role, rang) in dus {
            if !Role::parse(&role).is_some_and(|r| o.admet(r)) {
                continue;
            }
            // Le rang est réservé avant l'envoi : une panne au milieu ne fait jamais partir deux fois la même relance.
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let pris = sqlx::query(
                "INSERT INTO mes_relance (etablissement_id, compte_id, rang, resultat) VALUES ($1,$2,$3,'envoyee') ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(compte)
            .bind(rang)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            tx.commit().await.map_err(db)?;
            if pris == 0 {
                continue;
            }
            let parti = self
                .envoyer_lien_reinitialisation(
                    compte,
                    url,
                    7 * 24 * 60,
                    "Rappel : activez votre compte ENT",
                    MESSAGE_RELANCE,
                )
                .await
                .is_ok();
            if parti {
                n += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query("UPDATE mes_relance SET resultat = 'echec' WHERE etablissement_id = $1 AND compte_id = $2 AND rang = $3")
                .bind(etab)
                .bind(compte)
                .bind(rang)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        if n > 0 {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            journal_mes(
                &mut tx,
                etab,
                None,
                "compte",
                &format!("{n} relance(s) d'activation envoyée(s)"),
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(n)
    }

    /// Ferme les invitations restées sans suite (S-569). Le compte et la personne restent au dossier : seule l'activation par
    /// « mot de passe oublié » n'est plus possible, jusqu'à la prochaine invitation, lettre ou activation au guichet.
    pub async fn activation_fermer(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jours = crate::portes::reglage(&mut tx, etab)
            .await?
            .invitations_jours;
        // Lettres et séances anciennes : trois mois après leur fin, elles ne servent plus à rien.
        for sql in [
            "DELETE FROM mes_lettre_activation WHERE etablissement_id = $1 AND expire_le < $2 - interval '90 days'",
            "DELETE FROM mes_seance_activation s WHERE s.etablissement_id = $1 AND s.expire_le < $2 - interval '90 days'
                AND NOT EXISTS (SELECT 1 FROM mes_lettre_activation l WHERE l.etablissement_id = s.etablissement_id AND l.seance_id = s.id)",
        ] {
            sqlx::query(sql).bind(etab).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        }
        if jours <= 0 {
            tx.commit().await.map_err(db)?;
            return Ok(0);
        }
        let n = sqlx::query(&format!(
            "INSERT INTO mes_activation_fermee (etablissement_id, compte_id, le)
             SELECT $1, u.id, $2 FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND NOT {COMPTE_ACTIVE} AND NOT {FERMEE}
                AND u.derniere_invitation_le <= $2 - make_interval(days => $3)
             ON CONFLICT (etablissement_id, compte_id) DO UPDATE SET le = EXCLUDED.le"
        ))
        .bind(etab)
        .bind(maintenant)
        .bind(i32::from(jours))
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected() as i64;
        if n > 0 {
            journal_mes(
                &mut tx,
                etab,
                None,
                "compte",
                &format!("{n} invitation(s) fermée(s), sans suite depuis {jours} jours"),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Compte jamais activé dont toutes les invitations sont fermées : « mot de passe oublié » n'envoie rien.
    pub(crate) async fn activation_est_fermee(&self, compte: Uuid) -> Result<bool, EntDbError> {
        let ouverts: Vec<(Uuid, String)> = self.auth.list_memberships_for_user(compte).await?;
        if ouverts.is_empty() {
            return Ok(false);
        }
        for (etab, _) in ouverts {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let fermee: bool =
                sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM ent_user u WHERE u.id = $2 AND NOT {COMPTE_ACTIVE} AND {FERMEE})"))
                    .bind(etab)
                    .bind(compte)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            if !fermee {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub async fn activation_relancer_partout(&self, url: &str) -> Result<i64, EntDbError> {
        let mut n = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("activation_relances"),
        )
        .await?
        {
            if let Err(e) = self.activation_fermer(etab, Utc::now()).await {
                tracing::warn!(error = %e, "invitations sans suite non fermées");
            }
            match self.activation_relancer(etab, url, Utc::now()).await {
                Ok(x) => n += x,
                Err(e) => tracing::warn!(error = %e, "relances d'activation non faites"),
            }
        }
        Ok(n)
    }

    /// Comptes jamais activés dont le nom ou l'adresse contient le texte cherché. Les personnels ne s'activent qu'avec le droit de
    /// gérer les accès ; l'agent ne voit pas un élève en confidentialité renforcée hors de sa portée.
    pub async fn guichet_chercher(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        texte: &str,
    ) -> Result<Vec<CompteGuichet>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ComptesActiverLot)
            .await?;
        let t = texte.trim().to_lowercase();
        if t.chars().count() < 3 || t.chars().count() > 80 {
            return Err(refus("tapez au moins trois lettres du nom"));
        }
        let motif = format!(
            "%{}%",
            t.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let personnels = Role::parse(role).is_some_and(|r| r.can_gerer_personnels());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String)> = sqlx::query_as(&format!(
            "SELECT u.id, coalesce(nullif(btrim(u.display_name), ''), u.email), u.email, m.role
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND u.activation_attendue AND NOT {COMPTE_ACTIVE} AND ent_acces_ouvert(u.id, $1)
                AND ($3 OR m.role IN ('parent', 'eleve')) AND m.role NOT IN ('admin', 'direction')
                AND (lower(coalesce(u.display_name, '')) LIKE $2 OR lower(u.email) LIKE $2)
              ORDER BY 2, u.id LIMIT 20"
        ))
        .bind(etab)
        .bind(motif)
        .bind(personnels)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut v = Vec::new();
        for (id, nom, courriel, profil) in l {
            if self
                .guichet_visible(etab, acteur, role, id, &profil)
                .await?
            {
                v.push(CompteGuichet {
                    id,
                    nom,
                    courriel,
                    profil,
                });
            }
        }
        Ok(v)
    }

    pub(crate) async fn guichet_visible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        compte: Uuid,
        profil: &str,
    ) -> Result<bool, EntDbError> {
        if profil != Role::Eleve.as_str() {
            return Ok(true);
        }
        let Some(eleve) = self.eleve_id_for_compte(etab, compte).await? else {
            return Ok(true);
        };
        match self.exiger_eleve_visible(etab, acteur, role, eleve).await {
            Ok(()) => Ok(true),
            Err(EntDbError::Domain(_)) | Err(EntDbError::Forbidden) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Identité constatée au guichet : lien d'activation à usage unique, quinze minutes, montré à l'agent et ouvert devant lui par la
    /// personne. Les liens précédents sont annulés. Refusé pour un compte déjà utilisé, la direction et l'administrateur.
    pub async fn guichet_activer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        compte: Uuid,
        b: &ActiverGuichet,
        url: &str,
    ) -> Result<LienGuichet, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ComptesActiverLot)
            .await?;
        if !PIECES_GUICHET.iter().any(|(c, _)| *c == b.piece) {
            return Err(refus("dites comment l'identité a été constatée"));
        }
        if url.trim().is_empty() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let personnels = Role::parse(role).is_some_and(|r| r.can_gerer_personnels());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let profil: Option<String> = sqlx::query_scalar(&format!(
            "SELECT m.role FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND u.id = $2 AND u.activation_attendue AND NOT {COMPTE_ACTIVE}
                AND ent_acces_ouvert(u.id, $1) AND ($3 OR m.role IN ('parent', 'eleve')) AND m.role NOT IN ('admin', 'direction')"
        ))
        .bind(etab)
        .bind(compte)
        .bind(personnels)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let profil = profil.ok_or(DomainError::NotFound)?;
        // Un même compte ailleurs : l'agent d'un établissement n'ouvre pas l'accès des autres.
        let ailleurs: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE user_id = $1 AND etablissement_id <> $2)")
            .bind(compte)
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if ailleurs {
            return Err(conflit("ce compte sert aussi dans un autre établissement : envoyez-lui un lien par courriel"));
        }
        tx.commit().await.map_err(db)?;
        if !self
            .guichet_visible(etab, acteur, role, compte, &profil)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        let (brut, empreinte) = generate_reset_token();
        let expire_le = Utc::now() + Duration::minutes(GUICHET_MINUTES);
        self.auth
            .create_password_reset(compte, &empreinte, expire_le)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO mes_guichet (id, etablissement_id, compte_id, piece, par) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(compte)
            .bind(&b.piece)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "compte",
            "Un compte activé au guichet après constat d'identité",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etab,
            acteur,
            role,
            "activation_guichet",
            "Lien d'activation remis au guichet après constat d'identité",
            serde_json::json!({ "compte": compte }),
        )
        .await;
        let lien = format!(
            "{}/reset-mot-de-passe?token={brut}",
            url.trim_end_matches('/')
        );
        let code = ent_pdf::Qr::encoder(lien.as_bytes())
            .map(|q| lignes_du_code(&q))
            .unwrap_or_default();
        Ok(LienGuichet {
            lien,
            code,
            expire_le,
        })
    }
}

/// Le code à deux dimensions en lignes de « 0 » et « 1 », que le navigateur dessine sans aucune image distante.
fn lignes_du_code(q: &ent_pdf::Qr) -> Vec<String> {
    (0..q.taille())
        .map(|y| {
            (0..q.taille())
                .map(|x| if q.module(x, y) { '1' } else { '0' })
                .collect()
        })
        .collect()
}
