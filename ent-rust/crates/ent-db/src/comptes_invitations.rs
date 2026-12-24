//! Invitation en une fois des comptes en attente (bascule, rentrée).
//!
//! Trois populations : les comptes ouverts par l'établissement et jamais activés (`activation_attendue`, sans passkey
//! ni session), les élèves actifs sans compte, et les responsables sans compte qui ont un lien actif ouvrant un droit
//! sur un élève présent. Les personnels sans compte passent par les invitations d'agent (`personnels_acces`), qui
//! demandent de choisir un profil.
//!
//! Responsables : une fiche personne = un compte, quel que soit le nombre d'enfants. Une adresse portée par plusieurs
//! fiches, ou déjà celle d'un compte, n'est jamais utilisée : le secrétariat tranche depuis la fiche.
//!
//! Garanties : rien n'est envoyé sans demande explicite de lignes précises ; un lien parti depuis moins de 24 h n'est
//! pas renvoyé ; un élève en confidentialité renforcée n'apparaît que pour qui peut le voir ; les personnes
//! marquées « ne pas solliciter », les accès fermés ou suspendus sont écartés ; un élève n'est jamais invité à
//! l'adresse d'un de ses responsables ; un échec n'arrête pas les autres lignes.

use chrono::{DateTime, Duration, Utc};
use domain_eleve::{GroupeChamps, InviterCompteEleve};
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind};
use ent_types::comptes_invitations::{
    ApercuInvitationsDto, CompteEnAttenteDto, EnvoiInvitationsDto, GenreEnAttente,
    ResultatInvitationDto,
};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::dossier_personnes::rattacher_compte_tx;
use crate::inscriptions::publier;
use crate::ref_commun::{db, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Lignes au plus dans un aperçu.
pub const LIGNES_MAX: usize = 1000;
/// Lignes au plus par envoi : l'écran envoie par paquets.
pub const ENVOI_MAX: usize = 50;

const ATTENTE_SQL: &str = "
    SELECT u.id, u.email, u.display_name, m.role, r.created_at AS dernier, r.expires_at AS expire
      FROM ent_membership m
      JOIN ent_user u ON u.id = m.user_id
      LEFT JOIN LATERAL (
            SELECT created_at, expires_at FROM ent_password_reset
             WHERE user_id = u.id AND used_at IS NULL
             ORDER BY created_at DESC LIMIT 1) r ON true
     WHERE m.etablissement_id = $1 AND u.activation_attendue
       AND ent_acces_ouvert(u.id, $1)
       AND NOT EXISTS (SELECT 1 FROM eleve_compte_suspendu cs
                        WHERE cs.etablissement_id = $1 AND cs.user_id = u.id)
       AND ($2::uuid[] IS NULL OR u.id = ANY($2))
       AND NOT EXISTS (SELECT 1 FROM ent_passkey_credential p WHERE p.user_id = u.id)
       AND NOT EXISTS (SELECT 1 FROM ent_session s WHERE s.user_id = u.id)
       AND NOT EXISTS (SELECT 1 FROM ent_personne pe
                         JOIN ent_personne_reserve pr
                           ON pr.etablissement_id = pe.etablissement_id AND pr.personne_id = pe.id
                        WHERE pe.etablissement_id = $1 AND pe.user_id = u.id AND pr.ne_pas_solliciter)
     ORDER BY lower(coalesce(u.display_name, u.email)), u.id
     LIMIT $3";

/// Responsables sans compte : lien ouvert à la famille et sollicitable (ni suspendu, ni visé par une interdiction,
/// ni « ne pas solliciter ») avec au moins un droit, élève présent.
const RESPONSABLES_SQL: &str = "
    SELECT p.id, p.nom, p.prenom, btrim(p.email) AS email,
           array_agg(DISTINCT e.id) AS eleves,
           EXISTS (SELECT 1 FROM ent_personne q
                    WHERE q.etablissement_id = $1 AND q.id <> p.id AND q.fusionnee_dans IS NULL
                      AND lower(btrim(q.email)) = lower(btrim(p.email))) AS partagee,
           EXISTS (SELECT 1 FROM ent_user u WHERE lower(u.email) = lower(btrim(p.email))) AS deja,
           EXISTS (SELECT 1 FROM ent_inscription_invitation i
                    WHERE i.etablissement_id = $1 AND i.personne_id = p.id
                      AND i.statut IN ('a_envoyer', 'envoyee', 'non_envoyee') AND i.expire_le > now()) AS en_cours,
           EXISTS (SELECT 1 FROM ent_individu_lien il
                     JOIN ent_personne q ON q.etablissement_id = il.etablissement_id AND q.id <> p.id
                                        AND q.id IN (il.personne_a, il.personne_b) AND q.user_id IS NOT NULL
                    WHERE il.etablissement_id = $1 AND il.leve_le IS NULL
                      AND p.id IN (il.personne_a, il.personne_b)) AS autre_compte
      FROM ent_personne p
      JOIN ent_eleve_lien_famille_sollicitable l ON l.etablissement_id = p.etablissement_id AND l.personne_id = p.id
      JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
                      AND e.status = 'actif' AND e.fusionne_dans IS NULL
     WHERE p.etablissement_id = $1 AND p.user_id IS NULL AND p.eleve_id IS NULL AND p.fusionnee_dans IS NULL
       AND (l.peut_voir_notes OR l.peut_voir_vs OR l.peut_justifier_absence OR l.peut_autoriser_sorties
            OR l.est_payeur)
       AND ($2::uuid[] IS NULL OR p.id = ANY($2))
     GROUP BY p.id, p.nom, p.prenom, p.email
     ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), p.id
     LIMIT $3";

struct Responsable {
    id: Uuid,
    nom: String,
    prenom: Option<String>,
    courriel: Option<String>,
    eleves: Vec<Uuid>,
    partagee: bool,
    deja: bool,
    en_cours: bool,
    autre_compte: bool,
}

impl Responsable {
    fn etat(&self) -> &'static str {
        match &self.courriel {
            _ if self.autre_compte => "compte_autre_fiche",
            None => "adresse_manquante",
            _ if self.partagee => "adresse_partagee",
            _ if self.deja => "adresse_deja_utilisee",
            _ if self.en_cours => "invitation_en_cours",
            _ => "a_envoyer",
        }
    }

    fn libelle(&self) -> String {
        format!(
            "{} {}",
            self.prenom.as_deref().unwrap_or_default(),
            self.nom
        )
        .trim()
        .to_string()
    }
}

/// Un envoi récent (moins de 24 h) n'est pas répété.
pub fn est_recent(dernier: Option<DateTime<Utc>>, maintenant: DateTime<Utc>) -> bool {
    dernier.is_some_and(|d| maintenant - d < Duration::hours(24))
}

fn est_direction(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Admin | Role::Direction))
}

/// Adresse à laquelle inviter un élève.
enum Adresse {
    Personnelle(String),
    DUnResponsable,
    Manquante,
}

struct Attente {
    id: Uuid,
    courriel: String,
    nom: Option<String>,
    role: String,
    dernier: Option<DateTime<Utc>>,
    expire: Option<DateTime<Utc>>,
}

impl PgEnt {
    async fn comptes_en_attente(
        &self,
        etab: Uuid,
        ids: Option<&[Uuid]>,
        limite: i64,
    ) -> Result<Vec<Attente>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(ATTENTE_SQL)
            .bind(etab)
            .bind(ids)
            .bind(limite)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| Attente {
                id: l.get("id"),
                courriel: l.get("email"),
                nom: l.get("display_name"),
                role: l.get("role"),
                dernier: l.get("dernier"),
                expire: l.get("expire"),
            })
            .collect())
    }

    /// Adresse personnelle connue de l'élève (sa fiche « personne »). Une adresse qui est aussi celle d'un de ses
    /// responsables n'est jamais utilisée : ce responsable activerait le compte de l'enfant.
    async fn adresse_de_l_eleve(&self, etab: Uuid, eleve: Uuid) -> Result<Adresse, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Option<String>, bool, bool)> = sqlx::query_as(
            "SELECT pe.email,
                    EXISTS (SELECT 1 FROM ent_personne_reserve pr
                             WHERE pr.etablissement_id = $1 AND pr.personne_id = pe.id AND pr.ne_pas_solliciter),
                    EXISTS (SELECT 1 FROM ent_eleve_lien l
                              JOIN ent_personne r ON r.etablissement_id = l.etablissement_id AND r.id = l.personne_id
                              LEFT JOIN ent_user ru ON ru.id = r.user_id
                             WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND r.id <> pe.id
                               AND lower(btrim(pe.email)) IN (lower(btrim(r.email)), lower(btrim(ru.email))))
               FROM ent_personne pe
              WHERE pe.etablissement_id = $1 AND pe.eleve_id = $2 AND pe.fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(match l {
            Some((Some(e), false, responsable)) if e.contains('@') => {
                if responsable {
                    Adresse::DUnResponsable
                } else {
                    Adresse::Personnelle(e.trim().to_string())
                }
            }
            _ => Adresse::Manquante,
        })
    }

    /// Le compte élève visé est-il visible de l'acteur (confidentialité renforcée) ?
    async fn compte_eleve_visible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        compte: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(eleve) = self.eleve_id_for_compte(etab, compte).await? else {
            return Ok(true);
        };
        match self.exiger_eleve_visible(etab, acteur, role, eleve).await {
            Ok(()) => Ok(true),
            Err(EntDbError::Domain(_)) | Err(EntDbError::Forbidden) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn responsables_sans_compte(
        &self,
        etab: Uuid,
        ids: Option<&[Uuid]>,
        limite: i64,
    ) -> Result<Vec<Responsable>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(RESPONSABLES_SQL)
            .bind(etab)
            .bind(ids)
            .bind(limite)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| Responsable {
                id: l.get("id"),
                nom: l.get("nom"),
                prenom: l.get("prenom"),
                // Même forme qu'à la connexion, sinon le compte créé ne pourrait jamais se connecter.
                courriel: l
                    .get::<Option<String>, _>("email")
                    .and_then(|e| ent_auth::normalize_email(&e).ok()),
                eleves: l.get("eleves"),
                partagee: l.get("partagee"),
                deja: l.get("deja"),
                en_cours: l.get("en_cours"),
                autre_compte: l.get("autre_compte"),
            })
            .collect())
    }

    /// Un responsable n'apparaît que si l'acteur peut voir au moins un de ses enfants (confidentialité renforcée).
    async fn responsable_visible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleves: &[Uuid],
    ) -> Result<bool, EntDbError> {
        for eleve in eleves {
            match self.exiger_eleve_visible(etab, acteur, role, *eleve).await {
                Ok(()) => return Ok(true),
                Err(EntDbError::Domain(_)) | Err(EntDbError::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(false)
    }

    /// Compte responsable, appartenance et rattachement de la fiche en une transaction, puis lien d'activation.
    async fn inviter_responsable_sans_compte(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        personne: Uuid,
        url: &str,
    ) -> Result<&'static str, EntDbError> {
        self.dossier_exiger_action(etab, acteur, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, acteur, role, personne)
            .await?;
        let Some(r) = self
            .responsables_sans_compte(etab, Some(&[personne]), 1)
            .await?
            .into_iter()
            .next()
        else {
            return Ok("refusee");
        };
        if !self
            .responsable_visible(etab, acteur, role, &r.eleves)
            .await?
        {
            return Ok("refusee");
        }
        let etat = r.etat();
        let (true, Some(courriel)) = (etat == "a_envoyer", r.courriel.clone()) else {
            return Ok(etat);
        };
        let mdp = format!("{}Aa9!", ent_auth::generate_temp_password());
        let hash = ent_auth::hash_password(&mdp).map_err(ent_auth::AuthError::from)?;
        let compte = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cree = sqlx::query(
            "INSERT INTO ent_user (id, email, password_hash, display_name, activation_attendue, created_at, updated_at)
             SELECT $1, $2, $3, $4, true, now(), now()
              WHERE NOT EXISTS (SELECT 1 FROM ent_user WHERE lower(email) = lower($2))
             ON CONFLICT DO NOTHING",
        )
        .bind(compte)
        .bind(&courriel)
        .bind(hash)
        .bind(r.libelle())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if cree != 1 {
            return Ok("adresse_deja_utilisee");
        }
        sqlx::query(
            "INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1,$2,'parent',now())",
        )
        .bind(compte)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        rattacher_compte_tx(&mut tx, etab, r.id, compte).await?;
        Self::journal_identite_tx(&mut tx, compte, "compte_cree", etab).await?;
        publier(
            &mut tx,
            etab,
            types::PERSONNE_COMPTE_RATTACHE,
            AggregateKind::Personne,
            r.id,
            None,
            json!({ "personne_id": r.id, "source": "invitation_lot" }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(
            match self
                .envoyer_lien_reinitialisation(
                    compte,
                    url,
                    7 * 24 * 60,
                    "Activation de votre espace famille",
                    "Un compte vient de vous être ouvert sur l'ENT de l'établissement de votre enfant.\nPour choisir votre mot de passe et activer votre accès, ouvrez ce lien (valable 7 jours)",
                )
                .await
            {
                Ok(()) => "envoyee",
                Err(_) => "echec",
            },
        )
    }

    /// Aperçu sans aucun envoi ni écriture.
    pub async fn invitations_apercu_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ApercuInvitationsDto, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let maintenant = Utc::now();
        let direction = est_direction(role);
        let comptes = self
            .comptes_en_attente(etab, None, LIGNES_MAX as i64 + 1)
            .await?;
        let mut tronquee = comptes.len() > LIGNES_MAX;
        let mut lignes = Vec::new();
        for c in comptes.into_iter().take(LIGNES_MAX) {
            let personnel = Role::parse(&c.role).is_some_and(|r| r.is_staff());
            // Les comptes du personnel ne se relancent que par la direction.
            if personnel && !direction {
                continue;
            }
            if c.role == Role::Eleve.as_str()
                && !self.compte_eleve_visible(etab, acteur, role, c.id).await?
            {
                continue;
            }
            lignes.push(CompteEnAttenteDto {
                genre: GenreEnAttente::Compte,
                id: c.id,
                nom: c.nom.unwrap_or_else(|| c.courriel.clone()),
                profil: c.role,
                etat: if est_recent(c.dernier, maintenant) {
                    "recent"
                } else {
                    "a_envoyer"
                }
                .to_string(),
                courriel: Some(c.courriel),
                dernier_envoi: c.dernier,
                lien_expire_le: c.expire,
            });
        }
        // Lus ici sans le plafond de cent de l'écran des comptes : des élèves sans adresse, jamais invitables, y
        // occuperaient toutes les places et cacheraient les suivants.
        let voit_proteges = self
            .profil_champs(etab, acteur, role)
            .await?
            .ouvert_partout(GroupeChamps::Sensible);
        let sans = self
            .eleve_comptes
            .list_eleves_sans_compte(etab, LIGNES_MAX as i64 + 1, voit_proteges)
            .await?;
        tronquee |= sans.len() > LIGNES_MAX;
        for e in sans.into_iter().take(LIGNES_MAX) {
            let (courriel, etat) = match self.adresse_de_l_eleve(etab, e.id).await? {
                Adresse::Personnelle(c) => (Some(c), "a_envoyer"),
                Adresse::DUnResponsable => (None, "adresse_responsable"),
                Adresse::Manquante => (None, "adresse_manquante"),
            };
            lignes.push(CompteEnAttenteDto {
                genre: GenreEnAttente::EleveSansCompte,
                id: e.id,
                nom: format!("{} {}", e.prenom, e.nom).trim().to_string(),
                profil: Role::Eleve.as_str().to_string(),
                etat: etat.to_string(),
                courriel,
                dernier_envoi: None,
                lien_expire_le: None,
            });
        }
        // Noms et adresses des responsables : réservés à qui gère les personnes (droit exigé à l'envoi).
        let responsables = if self
            .a_action_etablissement(etab, acteur, role, Action::PersonnesGerer)
            .await?
        {
            self.responsables_sans_compte(etab, None, LIGNES_MAX as i64 + 1)
                .await?
        } else {
            Vec::new()
        };
        tronquee |= responsables.len() > LIGNES_MAX;
        for r in responsables.into_iter().take(LIGNES_MAX) {
            if !self
                .responsable_visible(etab, acteur, role, &r.eleves)
                .await?
            {
                continue;
            }
            lignes.push(CompteEnAttenteDto {
                genre: GenreEnAttente::ResponsableSansCompte,
                id: r.id,
                nom: r.libelle(),
                profil: Role::Parent.as_str().to_string(),
                etat: r.etat().to_string(),
                courriel: r.courriel,
                dernier_envoi: None,
                lien_expire_le: None,
            });
        }
        Ok(ApercuInvitationsDto { lignes, tronquee })
    }

    async fn relancer_compte(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        url: &str,
    ) -> Result<&'static str, EntDbError> {
        let Some(c) = self
            .comptes_en_attente(etab, Some(&[id]), 1)
            .await?
            .into_iter()
            .next()
        else {
            return Ok("deja_active");
        };
        if Role::parse(&c.role).is_some_and(|r| r.is_staff()) && !est_direction(role) {
            return Ok("refusee");
        }
        if c.role == Role::Eleve.as_str()
            && !self.compte_eleve_visible(etab, acteur, role, id).await?
        {
            return Ok("refusee");
        }
        if est_recent(c.dernier, Utc::now()) {
            return Ok("recente");
        }
        // Gel de 72 h après un changement d'adresse par un tiers : un lien serait refusé.
        if self.email_change.est_gele(id).await? {
            return Ok("refusee");
        }
        Ok(
            match self
                .envoyer_lien_reinitialisation(
                    id,
                    url,
                    7 * 24 * 60,
                    "Activation de votre compte ENT",
                    "Votre compte sur l'ENT de votre établissement n'est pas encore activé.\nPour choisir votre mot de passe et activer votre accès, ouvrez ce lien (valable 7 jours)",
                )
                .await
            {
                Ok(()) => "envoyee",
                Err(_) => "echec",
            },
        )
    }

    async fn inviter_eleve_sans_compte(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        url: &str,
    ) -> Result<&'static str, EntDbError> {
        if self
            .exiger_eleve_visible(etab, acteur, role, eleve)
            .await
            .is_err()
        {
            return Ok("refusee");
        }
        let adresse = match self.adresse_de_l_eleve(etab, eleve).await? {
            Adresse::Personnelle(a) => a,
            Adresse::DUnResponsable => return Ok("adresse_responsable"),
            Adresse::Manquante => return Ok("adresse_manquante"),
        };
        let cmd = InviterCompteEleve {
            etablissement_id: etab,
            eleve_id: eleve,
            email: Some(adresse),
            actor_user_id: acteur,
        };
        Ok(
            match self.inviter_compte_eleve_for_actor(role, cmd, url).await {
                Ok(c) if c.lien_envoye => "envoyee",
                Ok(_) => "echec",
                Err(EntDbError::Domain(domain_eleve::DomainError::InvitationCompteDejaLie)) => {
                    "deja_active"
                }
                Err(_) => "echec",
            },
        )
    }

    /// Envoie les invitations des lignes demandées (cinquante au plus par appel).
    pub async fn invitations_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: &EnvoiInvitationsDto,
        url: &str,
    ) -> Result<Vec<ResultatInvitationDto>, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let n = demande.comptes.len() + demande.eleves.len() + demande.responsables.len();
        if n == 0 || n > ENVOI_MAX {
            return Err(invalide());
        }
        if url.trim().is_empty() || !self.mailer().is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let mut sortie = Vec::with_capacity(n);
        for id in &demande.comptes {
            let resultat = self
                .relancer_compte(etab, acteur, role, *id, url)
                .await
                .unwrap_or("echec");
            sortie.push(ResultatInvitationDto {
                id: *id,
                resultat: resultat.to_string(),
            });
        }
        for id in &demande.eleves {
            let resultat = self
                .inviter_eleve_sans_compte(etab, acteur, role, *id, url)
                .await
                .unwrap_or("echec");
            sortie.push(ResultatInvitationDto {
                id: *id,
                resultat: resultat.to_string(),
            });
        }
        for id in &demande.responsables {
            let resultat = self
                .inviter_responsable_sans_compte(etab, acteur, role, *id, url)
                .await
                .unwrap_or("echec");
            sortie.push(ResultatInvitationDto {
                id: *id,
                resultat: resultat.to_string(),
            });
        }
        let envoyees = sortie.iter().filter(|r| r.resultat == "envoyee").count();
        self.audit_compte(
            etab,
            acteur,
            role,
            "invitations_comptes_lot",
            "Invitations envoyées en lot aux comptes en attente",
            json!({ "demandees": n, "envoyees": envoyees }),
        )
        .await;
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vingt_quatre_heures_avant_de_renvoyer() {
        let m = Utc::now();
        assert!(est_recent(Some(m - Duration::hours(23)), m));
        assert!(!est_recent(Some(m - Duration::hours(25)), m));
        assert!(!est_recent(None, m));
    }

    #[test]
    fn seule_la_direction_relance_le_personnel() {
        assert!(est_direction("admin") && est_direction("direction"));
        assert!(!est_direction("administratif") && !est_direction("prof"));
    }
}
