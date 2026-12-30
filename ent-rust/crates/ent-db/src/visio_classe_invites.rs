//! Visio (socle 33), lots VI1 et VI5 : invités sans compte (parent, interprète, intervenant, partenaire), §10.
//!
//! * Lien nominatif **à usage limité** et **code** envoyé à l'adresse de la personne : pour un parent, l'adresse de sa
//!   fiche, jamais une adresse tapée à la main (R-VI40) ; pour un extérieur, droit `visio.inviter_externe`.
//! * Le secret du lien et le code ne sont gardés qu'en empreinte ; l'invitant ne les voit jamais.
//! * Un invité passe **toujours** par la salle d'attente (R-VI8), rôle intervenant ou observateur, jamais hôte.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::visio_classe::{participations, Participation};
use crate::visio_classe_acces::Acces;
use crate::visio_vi1::journaliser;
use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_mail::OutgoingMail;
use ent_visio::port::{JetonMedia, ServeurMedia};
use ent_visio::regles::composition_valide;
use ent_visio::{Contexte, Qualite, RoleSalle};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const ESSAIS_MAX: i16 = 5;
const USAGES_MAX: i16 = 5;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleInvitation {
    pub nom_affiche: String,
    /// Personne du cœur (parent sans compte) : le code part à l'adresse de sa fiche.
    pub personne_id: Option<Uuid>,
    /// Adresse d'un extérieur (droit `visio.inviter_externe`).
    pub adresse: Option<String>,
    #[serde(default)]
    pub interprete: bool,
    #[serde(default)]
    pub observateur: bool,
}

/// Invitation créée. **Ni `Serialize` ni `Debug` des secrets** : ils ne partent que par le courriel à l'invité.
pub struct InvitationVisio {
    pub invite_id: Uuid,
    /// Adresse masquée, montrée à l'hôte (VIS-264).
    pub destinataire_masque: String,
    pub(crate) adresse: String,
    pub lien: String,
    pub code: String,
}

impl std::fmt::Debug for InvitationVisio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InvitationVisio")
            .field("invite_id", &self.invite_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntreeInvite {
    EnAttente,
    Admis {
        role: RoleSalle,
        nom_media: String,
        jeton: JetonMedia,
    },
}

fn empreinte(etab: Uuid, invite: Uuid, secret: &str) -> String {
    let h = Sha256::digest(format!("visio-invite:{etab}:{invite}:{secret}").as_bytes());
    h.iter().map(|b| format!("{b:02x}")).collect()
}

fn masquer(adresse: &str) -> String {
    match adresse.split_once('@') {
        Some((local, domaine)) => {
            format!("{}…@{domaine}", local.chars().take(1).collect::<String>())
        }
        None => "…".to_string(),
    }
}

fn contexte_invitable(c: Contexte) -> bool {
    matches!(
        c,
        Contexte::Rdv
            | Contexte::Reunion
            | Contexte::Seance
            | Contexte::Instance
            | Contexte::Conseil
    )
}

impl PgEnt {
    /// Inviter une personne sans compte (VIS-184, VIS-195, VIS-196). Seul l'hôte de la salle invite.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_inviter_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contexte: Contexte,
        contexte_id: Uuid,
        n: NouvelleInvitation,
        maintenant: DateTime<Utc>,
    ) -> Result<InvitationVisio, EntDbError> {
        if !contexte_invitable(contexte) {
            return Err(refus(
                "on n'invite personne de l'extérieur dans ce type de salle",
            ));
        }
        let acces = self
            .visio_classe_acces(etab, actor, role, contexte, contexte_id, maintenant)
            .await?;
        if !matches!(acces.role, RoleSalle::Hote | RoleSalle::Cohote) {
            return Err(EntDbError::Forbidden);
        }
        let nom = n.nom_affiche.trim();
        if nom.is_empty() || nom.chars().count() > 80 || nom.contains(['\r', '\n']) {
            return Err(refus("nom affiché de 1 à 80 caractères"));
        }
        let adresse = match (n.personne_id, n.adresse.as_deref().map(str::trim)) {
            (Some(p), None) => {
                // Parent : une personne liée à l'élève du rendez-vous ou de la réunion, sans lien suspendu.
                self.visio_adresse_parent(etab, contexte, contexte_id, p)
                    .await?
            }
            (None, Some(a)) => {
                self.fin_exiger(etab, actor, role, Action::VisioInviterExterne)
                    .await?;
                if !a.contains('@')
                    || a.len() > 254
                    || a.chars().any(|c| c.is_whitespace() || c == ',' || c == ';')
                {
                    return Err(refus("adresse électronique invalide"));
                }
                a.to_string()
            }
            _ => {
                return Err(refus(
                    "une personne de l'établissement ou une adresse, pas les deux",
                ))
            }
        };
        let fin = acces
            .horaire
            .map_or(maintenant + Duration::days(1), |(_, f)| {
                f + Duration::hours(1)
            });
        if fin <= maintenant {
            return Err(conflit("la rencontre est passée"));
        }
        let salle = self
            .visio_salle_pour_a(etab, contexte, contexte_id, Some(actor), maintenant)
            .await?;
        let invite_id = Uuid::new_v4();
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let code = crate::documents::generer_code_verification();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_invite (id, etablissement_id, salle_id, nom_affiche, adresse_empreinte, empreinte_jeton, role, \
               expire_le, usages_max, invite_par, personne_id, code_empreinte, interprete) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(invite_id)
        .bind(etab)
        .bind(salle.id)
        .bind(nom)
        .bind(empreinte(etab, invite_id, &adresse.to_lowercase()))
        .bind(empreinte(etab, invite_id, &secret))
        .bind(if n.observateur { "observateur" } else { "intervenant" })
        .bind(fin)
        .bind(USAGES_MAX)
        .bind(actor)
        .bind(n.personne_id)
        .bind(empreinte(etab, invite_id, &code))
        .bind(n.interprete)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(salle.id),
            None,
            Some(actor),
            "invitation",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(InvitationVisio {
            invite_id,
            destinataire_masque: masquer(&adresse),
            adresse,
            lien: format!("{etab}.{invite_id}.{secret}"),
            code,
        })
    }

    async fn visio_adresse_parent(
        &self,
        etab: Uuid,
        contexte: Contexte,
        contexte_id: Uuid,
        personne: Uuid,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = match contexte {
            Contexte::Rdv => {
                "SELECT eleve_id FROM ent_agenda_rdv WHERE etablissement_id = $1 AND id = $2"
            }
            Contexte::Reunion => {
                "SELECT eleve_id FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2"
            }
            _ => {
                return Err(refus(
                    "un parent n'est invité qu'à un rendez-vous ou une réunion",
                ))
            }
        };
        let eleve: Option<(Option<Uuid>,)> = sqlx::query_as(sql)
            .bind(etab)
            .bind(contexte_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let eleve = eleve.and_then(|(e,)| e).ok_or_else(introuvable)?;
        // Lien de la personne avec l'élève, adresse de sa fiche. Un lien suspendu, échu ou frappé d'une interdiction n'est pas invitable (CVI-17).
        let l: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT p.email FROM ent_personne p JOIN ent_eleve_lien_rubrique l ON l.etablissement_id = p.etablissement_id AND l.personne_id = p.id \
              WHERE p.etablissement_id = $1 AND p.id = $2 AND l.eleve_id = $3 AND l.rubrique = 'rendez_vous' LIMIT 1",
        )
        .bind(etab)
        .bind(personne)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        l.and_then(|(a,)| a)
            .ok_or_else(|| refus("aucune adresse connue pour cette personne"))
    }

    /// Envoie le lien et le code à l'invité. Vrai si le courriel est parti (ou simulé en labo).
    pub async fn visio_envoyer_invitation(&self, i: &InvitationVisio, base_url: &str) -> bool {
        let r = self
            .mailer()
            .send(OutgoingMail {
                to: i.adresse.clone(),
                subject: "Invitation à une visioconférence".to_string(),
                body_text: format!(
                    "Vous êtes invité à une visioconférence de l'établissement.\n\nOuvrez {}/visio/invitation#{}\npuis saisissez le code : {}\n\n\
                     Ne transmettez ni ce lien ni ce code.\n",
                    base_url.trim_end_matches('/'),
                    i.lien,
                    i.code
                ),
                attachments: Vec::new(),
            })
            .await;
        matches!(r, Ok(ref recu) if self.envoi_reussi(recu))
    }

    /// Révoquer une invitation (VIS-197) : la personne est coupée si elle est là.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_revoquer_invitation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        invite_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Uuid, String, Uuid, Uuid)> = sqlx::query_as(
            "SELECT i.salle_id, i.invite_par, s.contexte, s.contexte_id, s.cle_media FROM ent_visio_invite i \
               JOIN ent_visio_salle s ON s.etablissement_id = i.etablissement_id AND s.id = i.salle_id \
              WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(invite_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (salle, par, contexte, contexte_id, cle) = l.ok_or_else(introuvable)?;
        if par != actor {
            let contexte = Contexte::depuis_code(&contexte).ok_or_else(introuvable)?;
            let a: Acces = self
                .visio_classe_acces(etab, actor, role, contexte, contexte_id, maintenant)
                .await?;
            if !matches!(a.role, RoleSalle::Hote | RoleSalle::Cohote) {
                return Err(EntDbError::Forbidden);
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_visio_invite SET revoque_le = $3 WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL")
            .bind(etab)
            .bind(invite_id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_visio_participation SET sortie_le = GREATEST($3, entree_le) WHERE etablissement_id = $1 AND invite_id = $2 AND sortie_le IS NULL",
        )
        .bind(etab)
        .bind(invite_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(salle),
            None,
            Some(actor),
            "invitation_revoquee",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let _ = serveur.retirer(&ent_visio::regles::nom_media(cle), invite_id);
        Ok(())
    }

    /// Entrer avec un lien et un code (VIS-198), **sans session ENT**. Toute erreur de lien ou de code rend la même
    /// réponse « introuvable » ; cinq codes faux bloquent l'invitation.
    pub async fn visio_invite_entrer_a(
        &self,
        lien: &str,
        code: &str,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<EntreeInvite, EntDbError> {
        let mut parties = lien.trim().split('.');
        let (Some(etab), Some(id), Some(secret), None) = (
            parties.next(),
            parties.next(),
            parties.next(),
            parties.next(),
        ) else {
            return Err(introuvable());
        };
        let (Ok(etab), Ok(id)) = (Uuid::parse_str(etab), Uuid::parse_str(id)) else {
            return Err(introuvable());
        };
        let code = crate::documents::normaliser_code(code).unwrap_or_default();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[derive(sqlx::FromRow)]
        struct Inv {
            salle_id: Uuid,
            nom_affiche: String,
            empreinte_jeton: String,
            code_empreinte: Option<String>,
            role: String,
            expire_le: DateTime<Utc>,
            usages: i16,
            usages_max: i16,
            essais: i16,
            revoque_le: Option<DateTime<Utc>>,
            personne_id: Option<Uuid>,
        }
        let inv: Option<Inv> = sqlx::query_as(
            "SELECT salle_id, nom_affiche, empreinte_jeton, code_empreinte, role, expire_le, usages, usages_max, essais, revoque_le, \
                    personne_id FROM ent_visio_invite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let inv = inv.ok_or_else(introuvable)?;
        if !ent_auth::ct_eq(&inv.empreinte_jeton, &empreinte(etab, id, secret))
            || inv.revoque_le.is_some()
            || inv.expire_le <= maintenant
            || inv.essais >= ESSAIS_MAX
        {
            return Err(introuvable());
        }
        if !inv
            .code_empreinte
            .as_deref()
            .is_some_and(|c| ent_auth::ct_eq(c, &empreinte(etab, id, &code)))
        {
            sqlx::query("UPDATE ent_visio_invite SET essais = essais + 1 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser(
                &mut tx,
                etab,
                Some(inv.salle_id),
                None,
                None,
                "jeton_refuse",
                maintenant,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Err(introuvable());
        }
        sqlx::query("UPDATE ent_visio_invite SET verifie_le = COALESCE(verifie_le, $3) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let session: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_visio_session WHERE etablissement_id = $1 AND salle_id = $2 AND ouverte_le IS NOT NULL AND fermee_le IS NULL",
        )
        .bind(etab)
        .bind(inv.salle_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((session_id,)) = session else {
            tx.commit().await.map_err(db)?;
            return Err(conflit("l'hôte n'est pas encore arrivé"));
        };
        let (exclu,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_visio_participation WHERE etablissement_id = $1 AND session_id = $2 AND invite_id = $3 \
               AND exclu_par IS NOT NULL)",
        )
        .bind(etab)
        .bind(session_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if exclu {
            tx.commit().await.map_err(db)?;
            return Err(introuvable());
        }
        let presents = participations(&mut tx, etab, session_id).await?;
        let role = RoleSalle::depuis_code(&inv.role).unwrap_or(RoleSalle::Observateur);
        let qualite = if inv.personne_id.is_some() {
            Qualite::ParentSansCompte
        } else {
            Qualite::Exterieur
        };
        let moi: Participation = match presents.iter().find(|p| p.qui == id) {
            Some(p) => p.clone(),
            None => {
                sqlx::query(
                    "INSERT INTO ent_visio_participation (id, etablissement_id, session_id, invite_id, role, qualite, entree_le) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(session_id)
                .bind(id)
                .bind(role.code())
                .bind(qualite.code())
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                journaliser(
                    &mut tx,
                    etab,
                    Some(inv.salle_id),
                    Some(session_id),
                    None,
                    "entree",
                    maintenant,
                )
                .await?;
                tx.commit().await.map_err(db)?;
                return Ok(EntreeInvite::EnAttente);
            }
        };
        if !moi.admis {
            tx.commit().await.map_err(db)?;
            return Ok(EntreeInvite::EnAttente);
        }
        if inv.usages >= inv.usages_max {
            tx.commit().await.map_err(db)?;
            return Err(conflit("ce lien a été utilisé trop de fois"));
        }
        sqlx::query("UPDATE ent_visio_invite SET usages = usages + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // La composition reste exigée : un extérieur n'est jamais avec des mineurs sans adulte (R-VI18).
        let s = self.visio_session(etab, session_id).await?;
        let compo: Vec<Qualite> = presents
            .iter()
            .filter(|p| p.admis)
            .map(Participation::qualite)
            .collect();
        composition_valide(s.contexte()?, &compo).map_err(|e| conflit(e.message()))?;
        let jeton = self.visio_classe_jeton(
            &s,
            &moi,
            s.nom_media(),
            inv.nom_affiche,
            serveur,
            maintenant,
        )?;
        Ok(EntreeInvite::Admis {
            role,
            nom_media: s.nom_media(),
            jeton,
        })
    }
}
