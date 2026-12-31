//! Socle 46 : canal égal aux listes pendant la campagne (DEM7, IVD-214) et espace d'échange encadré entre les délégués et leur
//! classe (DEM8, IVD-229). Défauts : un message par liste et par scrutin, tous diffusés au même moment ; messages de l'espace
//! visibles après validation par le CPE ou le professeur principal. Les deux se règlent par établissement.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, sqlx::FromRow)]
pub struct ReglageInstances {
    pub messages_par_liste: i16,
    pub espace_modere: bool,
}

impl Default for ReglageInstances {
    fn default() -> Self {
        Self { messages_par_liste: 1, espace_modere: true }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, sqlx::FromRow)]
pub struct MessageListe {
    pub liste_id: Uuid,
    pub liste: String,
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Canal {
    pub diffuse_le: Option<DateTime<Utc>>,
    pub messages: Vec<MessageListe>,
    /// Listes pour lesquelles la personne peut encore déposer un message.
    pub a_deposer: Vec<(Uuid, String)>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, sqlx::FromRow)]
pub struct MessageClasse {
    pub id: Uuid,
    pub auteur: String,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
    pub en_attente: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct EspaceClasse {
    pub classe_id: Uuid,
    pub classe: String,
    pub peut_moderer: bool,
    pub messages: Vec<MessageClasse>,
}

async fn reglage_tx(conn: &mut PgConnection, etab: Uuid) -> Result<ReglageInstances, EntDbError> {
    Ok(sqlx::query_as("SELECT messages_par_liste, espace_modere FROM ent_instance_reglage WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .unwrap_or_default())
}

/// Classes de l'année en cours où le compte est élève (`false`) ou professeur principal (`true`).
async fn mes_classes(conn: &mut PgConnection, etab: Uuid, user: Uuid) -> Result<Vec<(Uuid, String, bool)>, EntDbError> {
    sqlx::query_as(
        "SELECT c.id, c.libelle, bool_or(x.pp) FROM ( \
             SELECT v.classe_id, true AS pp FROM ent_service_enseignement v WHERE v.etablissement_id = $1 AND v.prof_user_id = $2 AND v.professeur_principal \
             UNION ALL \
             SELECT a.classe_id, false FROM ent_eleve_compte ec JOIN ent_affectation a ON a.etablissement_id = ec.etablissement_id AND a.eleve_id = ec.eleve_id \
              WHERE ec.etablissement_id = $1 AND ec.user_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)) x \
           JOIN ent_classe c ON c.etablissement_id = $1 AND c.id = x.classe_id AND c.archivee_le IS NULL \
           JOIN ent_annee_scolaire an ON an.etablissement_id = c.etablissement_id AND an.id = c.annee_id AND $3 BETWEEN an.date_debut AND an.date_fin \
          GROUP BY c.id, c.libelle ORDER BY c.libelle",
    )
    .bind(etab)
    .bind(user)
    .bind(domain_eleve::horloge::jour_paris())
    .fetch_all(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    pub async fn instance_reglage_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<ReglageInstances, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        reglage_tx(&mut tx, etab).await
    }

    pub async fn instance_reglage_regler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, r: ReglageInstances) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        if !(1..=5).contains(&r.messages_par_liste) {
            return Err(refus("de 1 à 5 messages par liste"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_instance_reglage (etablissement_id, messages_par_liste, espace_modere, modifie_par) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id) DO UPDATE SET messages_par_liste = EXCLUDED.messages_par_liste, \
                 espace_modere = EXCLUDED.espace_modere, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.messages_par_liste)
        .bind(r.espace_modere)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    async fn organise(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, acteur, role, Action::ElectionsOrganiser).await
    }

    /// Le canal d'un scrutin : les organisateurs voient tout ; un candidat voit sa liste ; les électeurs voient après diffusion.
    pub async fn election_canal_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<Canal, EntDbError> {
        let organise = self.organise(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar("SELECT etat FROM ent_election WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| refus("élection introuvable"))?;
        let miennes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.liste_id FROM ent_election_candidat c JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id \
              WHERE c.etablissement_id = $1 AND c.election_id = $2 \
                AND (p.user_id = $3 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3))",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let electeur: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_election_electeur el JOIN ent_personne p ON p.etablissement_id = el.etablissement_id AND p.id = el.personne_id \
              WHERE el.etablissement_id = $1 AND el.election_id = $2 AND el.retire_le IS NULL \
                AND (p.user_id = $3 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3)))",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !organise && !electeur && miennes.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        let diffuse_le: Option<DateTime<Utc>> = sqlx::query_scalar("SELECT diffuse_le FROM ent_election_diffusion WHERE etablissement_id = $1 AND election_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let tous = organise || diffuse_le.is_some();
        let messages = sqlx::query_as(
            "SELECT m.liste_id, l.libelle AS liste, m.texte FROM ent_election_message m \
               JOIN ent_election_liste l ON l.etablissement_id = m.etablissement_id AND l.id = m.liste_id \
              WHERE m.etablissement_id = $1 AND m.election_id = $2 AND ($3 OR m.liste_id = ANY($4)) ORDER BY l.numero, m.depose_le",
        )
        .bind(etab)
        .bind(id)
        .bind(tous)
        .bind(&miennes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut a_deposer = Vec::new();
        if diffuse_le.is_none() && ["liste_figee", "candidatures_arretees"].contains(&etat.as_str()) {
            let max = reglage_tx(&mut tx, etab).await?.messages_par_liste;
            a_deposer = sqlx::query_as(
                "SELECT l.id, l.libelle FROM ent_election_liste l WHERE l.etablissement_id = $1 AND l.election_id = $2 \
                    AND l.etat IN ('deposee', 'recevable') AND ($3 OR l.id = ANY($4)) \
                    AND (SELECT count(*) FROM ent_election_message m WHERE m.etablissement_id = l.etablissement_id AND m.liste_id = l.id) < $5 \
                  ORDER BY l.numero",
            )
            .bind(etab)
            .bind(id)
            .bind(organise)
            .bind(&miennes)
            .bind(i64::from(max))
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        Ok(Canal { diffuse_le, messages, a_deposer })
    }

    pub async fn election_message_deposer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, liste_id: Uuid, texte: &str) -> Result<(), EntDbError> {
        let canal = self.election_canal_for_actor(etab, acteur, role, id).await?;
        if !canal.a_deposer.iter().any(|(l, _)| *l == liste_id) {
            return Err(refus("aucun message de plus n'est attendu de cette liste"));
        }
        let texte = texte.trim();
        if !(1..=1500).contains(&texte.chars().count()) {
            return Err(refus("un message de 1 à 1 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_election_message (id, etablissement_id, election_id, liste_id, texte, depose_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(liste_id)
            .bind(texte)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Diffuse d'un coup tous les messages aux électeurs. Geste confirmé à l'écran, une seule fois par scrutin.
    pub async fn election_canal_diffuser_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        let canal = self.election_canal_for_actor(etab, acteur, role, id).await?;
        if canal.messages.is_empty() {
            return Err(refus("aucune liste n'a encore déposé de message"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("INSERT INTO ent_election_diffusion (election_id, etablissement_id, diffuse_par) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(etab)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(refus("ces messages sont déjà diffusés"));
        }
        let comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT COALESCE(p.user_id, ec.user_id) FROM ent_election_electeur el \
               JOIN ent_personne p ON p.etablissement_id = el.etablissement_id AND p.id = el.personne_id \
               LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = p.etablissement_id AND ec.eleve_id = p.eleve_id \
              WHERE el.etablissement_id = $1 AND el.election_id = $2 AND el.retire_le IS NULL AND COALESCE(p.user_id, ec.user_id) IS NOT NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        crate::notif_modules::notifier_comptes(
            &mut tx,
            &crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "elections.campagne",
                titre: "Les listes s'adressent à vous",
                corps: "Les messages des listes candidates sont disponibles.",
                eleve_id: None,
                objet_id: id,
                cle: format!("elections.campagne:{id}"),
            },
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Les espaces de mes classes (élève ou professeur principal) ; qui organise les élections les voit toutes.
    pub async fn espaces_delegues_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<EspaceClasse>, EntDbError> {
        let organise = self.organise(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut classes = mes_classes(&mut tx, etab, acteur).await?;
        if organise {
            let toutes: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT c.id, c.libelle FROM ent_classe c JOIN ent_annee_scolaire a ON a.etablissement_id = c.etablissement_id AND a.id = c.annee_id \
                  WHERE c.etablissement_id = $1 AND c.archivee_le IS NULL AND $2 BETWEEN a.date_debut AND a.date_fin \
                    AND EXISTS (SELECT 1 FROM ent_delegue_message m WHERE m.etablissement_id = c.etablissement_id AND m.classe_id = c.id) \
                  ORDER BY c.libelle",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (id, libelle) in toutes {
                match classes.iter_mut().find(|c| c.0 == id) {
                    Some(c) => c.2 = true,
                    None => classes.push((id, libelle, true)),
                }
            }
            for c in &mut classes {
                c.2 = true;
            }
        }
        let mut out = Vec::new();
        for (classe_id, classe, peut_moderer) in classes {
            let messages = sqlx::query_as(
                "SELECT m.id, COALESCE((SELECT u.display_name FROM ent_user u WHERE u.id = m.auteur_user_id), 'Un membre') AS auteur, \
                        m.texte, m.cree_le, m.valide_le IS NULL AS en_attente FROM ent_delegue_message m \
                  WHERE m.etablissement_id = $1 AND m.classe_id = $2 AND m.refuse_le IS NULL \
                    AND (m.valide_le IS NOT NULL OR $3 OR m.auteur_user_id = $4) ORDER BY m.cree_le DESC LIMIT 100",
            )
            .bind(etab)
            .bind(classe_id)
            .bind(peut_moderer)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(EspaceClasse { classe_id, classe, peut_moderer, messages });
        }
        Ok(out)
    }

    pub async fn espace_delegues_ecrire_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, classe_id: Uuid, texte: &str) -> Result<(), EntDbError> {
        let texte = texte.trim();
        if !(1..=1000).contains(&texte.chars().count()) {
            return Err(refus("un message de 1 à 1 000 caractères"));
        }
        let organise = self.organise(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lien = mes_classes(&mut tx, etab, acteur).await?.into_iter().find(|c| c.0 == classe_id);
        if lien.is_none() && !organise {
            return Err(EntDbError::Forbidden);
        }
        // L'adulte qui encadre n'attend pas sa propre validation.
        let direct = organise || lien.is_some_and(|c| c.2) || !reglage_tx(&mut tx, etab).await?.espace_modere;
        sqlx::query(
            "INSERT INTO ent_delegue_message (id, etablissement_id, classe_id, auteur_user_id, texte, valide_le) \
             VALUES ($1,$2,$3,$4,$5, CASE WHEN $6 THEN now() END)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(classe_id)
        .bind(acteur)
        .bind(texte)
        .bind(direct)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Valide ou écarte un message ; un message validé peut encore être écarté.
    pub async fn espace_delegues_decider_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, valider: bool) -> Result<(), EntDbError> {
        let organise = self.organise(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classe: Uuid = sqlx::query_scalar("SELECT classe_id FROM ent_delegue_message WHERE etablissement_id = $1 AND id = $2 AND refuse_le IS NULL")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| refus("message introuvable"))?;
        if !organise && !mes_classes(&mut tx, etab, acteur).await?.iter().any(|c| c.0 == classe && c.2) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_delegue_message SET valide_le = CASE WHEN $3 THEN now() END, refuse_le = CASE WHEN $3 THEN NULL ELSE now() END, \
                    decide_par = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(valider)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }
}
