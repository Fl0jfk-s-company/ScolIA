//! I10 (contacts et entonnoir). Données de prospects : minimales, supprimables à la demande, purgées trois ans après
//! le dernier geste (durée usuelle pour un prospect qui n'a pas donné suite).

use ent_auth::Action;
use ent_types::inscriptions_contacts::{
    ContactInscriptionBody, ContactInscriptionDto, ORIGINES_CONTACT,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions::{commit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{ContexteSysteme, TenantTx};

type Ligne = (
    Uuid,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    String,
    chrono::DateTime<chrono::Utc>,
);

/// Un dossier (hors annulé) porte la même adresse : le contact est arrivé au bout de l'entonnoir.
const LISTE: &str = "SELECT c.id, c.nom, c.prenom, c.email, c.telephone, c.enfant_prenom, c.niveau_vise, c.annee_visee,
        c.origine, c.note,
        CASE WHEN c.email IS NOT NULL AND EXISTS (
                SELECT 1 FROM ent_inscription_dossier d
                 WHERE d.etablissement_id = c.etablissement_id AND d.etat <> 'annule'
                   AND lower(d.deposant_email) = c.email)
             THEN 'dossier' ELSE c.etape END,
        c.cree_le
   FROM ent_inscription_contact c WHERE c.etablissement_id = $1 ORDER BY c.cree_le DESC LIMIT 2000";

fn propre(
    v: &Option<String>,
    max: usize,
    champ: &'static str,
) -> Result<Option<String>, EntDbError> {
    let v = v.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if v.is_some_and(|s| s.chars().count() > max) {
        return Err(invalide(champ));
    }
    Ok(v.map(str::to_string))
}

struct Saisie {
    nom: String,
    prenom: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
    enfant_prenom: Option<String>,
    niveau_vise: Option<String>,
    annee_visee: Option<String>,
    origine: String,
    note: Option<String>,
    etape: String,
}

fn controler(b: &ContactInscriptionBody) -> Result<Saisie, EntDbError> {
    let nom = propre(&Some(b.nom.clone()), 100, "nom : 100 caractères au plus")?
        .ok_or_else(|| invalide("le nom est obligatoire"))?;
    let email = propre(&b.email, 254, "adresse e-mail trop longue")?.map(|e| e.to_lowercase());
    if email.as_deref().is_some_and(|e| !e.contains('@')) {
        return Err(invalide("adresse e-mail illisible"));
    }
    let telephone = propre(&b.telephone, 30, "téléphone : 30 caractères au plus")?;
    if email.is_none() && telephone.is_none() {
        return Err(invalide(
            "un e-mail ou un téléphone est nécessaire pour recontacter la famille",
        ));
    }
    if !ORIGINES_CONTACT.iter().any(|(c, _)| *c == b.origine) {
        return Err(invalide("origine inconnue"));
    }
    let etape = b.etape.clone().unwrap_or_else(|| "nouveau".into());
    if !["nouveau", "recontacte", "visite", "abandonne"].contains(&etape.as_str()) {
        return Err(invalide(
            "étape inconnue (le dossier déposé se déduit, il ne se saisit pas)",
        ));
    }
    Ok(Saisie {
        nom,
        prenom: propre(&b.prenom, 100, "prénom : 100 caractères au plus")?,
        email,
        telephone,
        enfant_prenom: propre(
            &b.enfant_prenom,
            100,
            "prénom de l'enfant : 100 caractères au plus",
        )?,
        niveau_vise: propre(&b.niveau_vise, 20, "niveau : 20 caractères au plus")?,
        annee_visee: propre(&b.annee_visee, 9, "année : AAAA-AAAA")?,
        origine: b.origine.clone(),
        note: propre(&b.note, 1000, "note : 1000 caractères au plus")?,
        etape,
    })
}

/// Purge des contacts sans geste depuis trois ans (appelée par la tâche quotidienne des inscriptions).
pub(crate) async fn purger_contacts_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<u64, EntDbError> {
    Ok(sqlx::query(
        "DELETE FROM ent_inscription_contact WHERE etablissement_id = $1 AND maj_le < now() - interval '3 years'",
    )
    .bind(etab)
    .execute(conn)
    .await
    .map_err(db)?
    .rows_affected())
}

impl PgEnt {
    pub(crate) async fn purger_contacts_echus_tache(&self) -> Result<(), EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            ContexteSysteme::JobPlanifie("contacts_inscription_purge"),
            "SELECT DISTINCT etablissement_id FROM ent_inscription_contact WHERE maj_le < now() - interval '3 years'",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            purger_contacts_tx(&mut tx, etab).await?;
            commit(tx).await?;
        }
        Ok(())
    }

    pub async fn contacts_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ContactInscriptionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Ligne> = sqlx::query_as(LISTE)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        commit(tx).await?;
        Ok(l.into_iter()
            .map(|l| ContactInscriptionDto {
                id: l.0,
                nom: l.1,
                prenom: l.2,
                email: l.3,
                telephone: l.4,
                enfant_prenom: l.5,
                niveau_vise: l.6,
                annee_visee: l.7,
                origine: l.8,
                note: l.9,
                etape: l.10,
                cree_le: l.11,
            })
            .collect())
    }

    /// `id` absent : nouveau contact ; sinon la fiche est remplacée.
    pub async fn enregistrer_contact_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Option<Uuid>,
        b: &ContactInscriptionBody,
    ) -> Result<Vec<ContactInscriptionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let s = controler(b)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if id.is_none() {
            "INSERT INTO ent_inscription_contact
                (id, etablissement_id, nom, prenom, email, telephone, enfant_prenom, niveau_vise, annee_visee, origine,
                 note, etape, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)"
        } else {
            "UPDATE ent_inscription_contact
                SET nom = $3, prenom = $4, email = $5, telephone = $6, enfant_prenom = $7, niveau_vise = $8,
                    annee_visee = $9, origine = $10, note = $11, etape = $12, maj_le = now()
              WHERE id = $1 AND etablissement_id = $2 AND $13::uuid IS NOT NULL"
        };
        let n = sqlx::query(sql)
            .bind(id.unwrap_or_else(Uuid::new_v4))
            .bind(etab)
            .bind(s.nom)
            .bind(s.prenom)
            .bind(s.email)
            .bind(s.telephone)
            .bind(s.enfant_prenom)
            .bind(s.niveau_vise)
            .bind(s.annee_visee)
            .bind(s.origine)
            .bind(s.note)
            .bind(s.etape)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await?;
        self.contacts_inscription_for_actor(etab, actor, role).await
    }

    pub async fn supprimer_contact_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<ContactInscriptionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_inscription_contact WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await?;
        self.contacts_inscription_for_actor(etab, actor, role).await
    }
}
