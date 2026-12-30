//! I10 (contacts et entonnoir). Données de prospects : minimales, supprimables à la demande, purgées trois ans après
//! le dernier geste (durée usuelle pour un prospect qui n'a pas donné suite).

use ent_auth::Action;
use ent_types::inscriptions_contacts::{
    CampagnePubliqueDto, ContactInscriptionBody, ContactInscriptionDto, DemandeInformationBody,
    ORIGINES_CONTACT,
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

    /// Page publique d'inscription : les campagnes ouvertes que l'établissement a choisi d'y montrer.
    pub async fn inscriptions_publiques(&self, etab: Uuid) -> Result<Vec<CampagnePubliqueDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, Option<chrono::NaiveDate>, Option<String>, Vec<String>)> = sqlx::query_as(
            "SELECT c.libelle, c.annee_cible, COALESCE(c.date_cloture_depot, c.date_cloture), c.message_famille,
                    ARRAY(SELECT DISTINCT o.niveau_code FROM ent_inscription_offre o
                           WHERE o.etablissement_id = c.etablissement_id AND o.campagne_id = c.id
                             AND o.archivee_le IS NULL ORDER BY 1)
               FROM ent_inscription_campagne c
              WHERE c.etablissement_id = $1 AND c.page_publique AND c.statut = 'ouverte'
                AND c.nature IN ('admission', 'en_cours_annee')
                AND (c.date_ouverture IS NULL OR c.date_ouverture <= ent_aujourdhui_etab($1))
                AND (c.date_cloture IS NULL OR c.date_cloture >= ent_aujourdhui_etab($1))
              ORDER BY c.annee_cible, c.libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.into_iter()
            .map(|l| CampagnePubliqueDto {
                libelle: l.0,
                annee_cible: l.1,
                date_limite: l.2,
                message: l.3,
                niveaux: l.4,
            })
            .collect())
    }

    /// Montre ou retire une campagne d'admission de la page publique.
    pub async fn publier_campagne_sur_le_site_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        visible: bool,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_inscription_campagne SET page_publique = $3, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2 AND nature IN ('admission', 'en_cours_annee')",
        )
        .bind(etab)
        .bind(campagne)
        .bind(visible)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await
    }

    /// Demande d'information sans compte. Une seule par adresse et par jour ; un robot piégé est ignoré sans le savoir.
    pub async fn demander_information_publique(
        &self,
        etab: Uuid,
        b: &DemandeInformationBody,
    ) -> Result<(), EntDbError> {
        if !b.site_web.is_empty() {
            return Ok(());
        }
        let s = controler(&ContactInscriptionBody {
            nom: b.nom.clone(),
            email: Some(b.email.clone()),
            telephone: b.telephone.clone(),
            enfant_prenom: b.enfant_prenom.clone(),
            niveau_vise: b.niveau_vise.clone(),
            note: b.message.clone(),
            origine: "site".into(),
            ..Default::default()
        })?;
        let Some(email) = s.email else {
            return Err(invalide("l'adresse e-mail est obligatoire"));
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind(format!("demande_info:{etab}:{email}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_inscription_contact
                (id, etablissement_id, nom, email, telephone, enfant_prenom, niveau_vise, origine, note, etape)
             SELECT $1,$2,$3,$4,$5,$6,$7,'site',$8,'nouveau'
              WHERE NOT EXISTS (SELECT 1 FROM ent_inscription_contact
                                 WHERE etablissement_id = $2 AND email = $4 AND maj_le > now() - interval '1 day')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(s.nom)
        .bind(email)
        .bind(s.telephone)
        .bind(s.enfant_prenom)
        .bind(s.niveau_vise)
        .bind(s.note)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await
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
