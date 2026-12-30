//! Socle 4, lot A6 (ADM-11) — organismes tiers : service gardien, collectivité, employeur, mutuelle… avec leurs
//! personnes de contact et le rattachement d'un compte payeur d'organisme (socle 24). Toute écriture est journalisée
//! (sans valeur). Aucune coordonnée d'une personne à adresse protégée n'est servie ici.

use chrono::Utc;
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::organismes::{
    AjouterContactOrganismeBody, OrganismeCompteDto, OrganismeContactDto, OrganismeDto,
    OrganismeSaisieBody, OrganismesDto,
};
use uuid::Uuid;

use crate::eleve_confidentialite::journaliser_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const TYPES: [&str; 7] = [
    "ase",
    "collectivite",
    "employeur",
    "association",
    "mutuelle_assurance",
    "etablissement_scolaire",
    "autre",
];

fn facultatif(
    v: &Option<String>,
    max: usize,
    message: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.chars().count() > max => Err(EntDbError::SaisieInvalide(message)),
        s => Ok(s.map(str::to_string)),
    }
}

struct Valide {
    type_: String,
    nom: String,
    siret: Option<String>,
    adresse: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
    actif: bool,
}

fn valider(b: &OrganismeSaisieBody) -> Result<Valide, EntDbError> {
    if !TYPES.contains(&b.type_.as_str()) {
        return Err(EntDbError::SaisieInvalide("type d'organisme inconnu"));
    }
    let nom = b.nom.trim();
    if nom.is_empty() || nom.chars().count() > 200 {
        return Err(EntDbError::SaisieInvalide(
            "nom de l'organisme obligatoire (200 caractères)",
        ));
    }
    let siret = b
        .siret
        .as_deref()
        .map(|s| s.chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|s| !s.is_empty());
    if siret
        .as_ref()
        .is_some_and(|s| s.len() != 14 || !s.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(EntDbError::SaisieInvalide("SIRET invalide (14 chiffres)"));
    }
    Ok(Valide {
        type_: b.type_.clone(),
        nom: nom.to_string(),
        siret,
        adresse: facultatif(&b.adresse, 500, "adresse trop longue")?,
        email: facultatif(&b.email, 254, "e-mail trop long")?,
        telephone: facultatif(&b.telephone, 40, "téléphone trop long")?,
        actif: b.actif,
    })
}

#[derive(sqlx::FromRow)]
struct LigneOrganisme {
    id: Uuid,
    type_: String,
    nom: String,
    siret: Option<String>,
    adresse: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
    actif: bool,
}

#[derive(sqlx::FromRow)]
struct LigneContact {
    id: Uuid,
    organisme_id: Uuid,
    personne_id: Uuid,
    nom: String,
    fonction: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
}

impl PgEnt {
    async fn exiger_organismes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        actions: &[Action],
    ) -> Result<(), EntDbError> {
        for a in actions {
            if self.a_action_etablissement(etab, acteur, role, *a).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    async fn journal_organisme(
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: &str,
        libelle: &str,
    ) -> Result<(), EntDbError> {
        journaliser_tx(
            tx,
            etab,
            None,
            acteur,
            "dossier_administratif",
            action,
            libelle,
            role,
            Utc::now(),
        )
        .await?;
        Ok(())
    }

    /// Organismes, contacts en cours et comptes payeurs (les comptes : droits de facturation ou des payeurs).
    pub async fn organismes_payeurs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<OrganismesDto, EntDbError> {
        self.exiger_organismes(
            etab,
            acteur,
            role,
            &[
                Action::PersonnesGerer,
                Action::PayeursDefinir,
                Action::FacturationEngagements,
            ],
        )
        .await?;
        let finances = self
            .a_action_etablissement(etab, acteur, role, Action::FacturationEngagements)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::PayeursDefinir)
                .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let organismes: Vec<LigneOrganisme> = sqlx::query_as(
            "SELECT id, type AS type_, nom, siret, adresse, email, telephone, actif FROM ent_organisme
              WHERE etablissement_id = $1 ORDER BY actif DESC, lower(nom), id LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let contacts: Vec<LigneContact> = sqlx::query_as(
            "SELECT c.id, c.organisme_id, p.id AS personne_id,
                    btrim(COALESCE(p.prenom, '') || ' ' || p.nom) AS nom, c.fonction,
                    CASE WHEN x.protegee THEN NULL ELSE p.email END AS email,
                    CASE WHEN x.protegee THEN NULL ELSE p.telephone END AS telephone
               FROM ent_organisme_contact c
               JOIN ent_personne q ON q.etablissement_id = c.etablissement_id AND q.id = c.personne_id
               JOIN ent_personne p ON p.etablissement_id = q.etablissement_id AND p.id = COALESCE(q.fusionnee_dans, q.id)
              CROSS JOIN LATERAL (SELECT EXISTS (SELECT 1 FROM ent_adresse_protegee a
                                  WHERE a.etablissement_id = p.etablissement_id AND a.personne_id = p.id) AS protegee) x
              WHERE c.etablissement_id = $1 AND c.au IS NULL
              ORDER BY lower(p.nom), c.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let comptes: Vec<(Uuid, Option<Uuid>, String)> = if finances {
            sqlx::query_as(
                "SELECT id, organisme_id, libelle_facturation FROM ent_fin_compte
                  WHERE etablissement_id = $1 AND type_debiteur = 'organisme' AND etat = 'actif'
                  ORDER BY lower(libelle_facturation), id",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await?
        } else {
            Vec::new()
        };
        // R-A18 : les coordonnées d'un proche en conflit restent fermées ici aussi.
        let personnes: Vec<Uuid> = contacts.iter().map(|c| c.personne_id).collect();
        let conflit = self
            .personnes_en_conflit(etab, acteur, role, &personnes)
            .await?;
        let organismes = organismes
            .into_iter()
            .map(|o| OrganismeDto {
                contacts: contacts
                    .iter()
                    .filter(|c| c.organisme_id == o.id)
                    .map(|c| OrganismeContactDto {
                        id: c.id,
                        personne_id: c.personne_id,
                        nom: c.nom.clone(),
                        fonction: c.fonction.clone(),
                        email: c
                            .email
                            .clone()
                            .filter(|_| !conflit.contains(&c.personne_id)),
                        telephone: c
                            .telephone
                            .clone()
                            .filter(|_| !conflit.contains(&c.personne_id)),
                    })
                    .collect(),
                comptes: comptes
                    .iter()
                    .filter(|(_, org, _)| *org == Some(o.id))
                    .map(|(id, _, libelle)| OrganismeCompteDto {
                        id: *id,
                        libelle: libelle.clone(),
                    })
                    .collect(),
                id: o.id,
                type_: o.type_,
                nom: o.nom,
                siret: o.siret,
                adresse: o.adresse,
                email: o.email,
                telephone: o.telephone,
                actif: o.actif,
            })
            .collect();
        let comptes_libres = comptes
            .into_iter()
            .filter(|(_, org, _)| org.is_none())
            .map(|(id, _, libelle)| OrganismeCompteDto { id, libelle })
            .collect();
        Ok(OrganismesDto {
            organismes,
            comptes_libres,
        })
    }

    pub async fn creer_organisme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &OrganismeSaisieBody,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_organismes(
            etab,
            acteur,
            role,
            &[Action::PersonnesGerer, Action::FacturationEngagements],
        )
        .await?;
        let v = valider(b)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_organisme (id, etablissement_id, type, nom, siret, adresse, email, telephone, actif, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(v.type_)
        .bind(v.nom)
        .bind(v.siret)
        .bind(v.adresse)
        .bind(v.email)
        .bind(v.telephone)
        .bind(v.actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await?;
        Self::journal_organisme(
            &mut tx,
            etab,
            acteur,
            role,
            "organisme_cree",
            "Organisme créé",
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn modifier_organisme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: &OrganismeSaisieBody,
    ) -> Result<(), EntDbError> {
        self.exiger_organismes(
            etab,
            acteur,
            role,
            &[Action::PersonnesGerer, Action::FacturationEngagements],
        )
        .await?;
        let v = valider(b)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_organisme SET type = $3, nom = $4, siret = $5, adresse = $6, email = $7, telephone = $8,
                    actif = $9, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(v.type_)
        .bind(v.nom)
        .bind(v.siret)
        .bind(v.adresse)
        .bind(v.email)
        .bind(v.telephone)
        .bind(v.actif)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        Self::journal_organisme(
            &mut tx,
            etab,
            acteur,
            role,
            "organisme_modifie",
            "Organisme modifié",
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn ajouter_contact_organisme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        organisme: Uuid,
        b: &AjouterContactOrganismeBody,
    ) -> Result<(), EntDbError> {
        self.exiger_organismes(etab, acteur, role, &[Action::PersonnesGerer])
            .await?;
        // R-A18 : rattacher la fiche d'un proche en conflit ouvrirait ses coordonnées.
        self.exiger_pas_de_conflit_personne(etab, acteur, role, b.personne_id)
            .await?;
        let fonction = facultatif(&b.fonction, 80, "fonction trop longue")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_organisme WHERE etablissement_id = $1 AND id = $2)
                AND EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND id = $3 AND fusionnee_dans IS NULL)",
        )
        .bind(etab)
        .bind(organisme)
        .bind(b.personne_id)
        .fetch_one(&mut *tx)
        .await?;
        if !existe {
            return Err(DomainError::NotFound.into());
        }
        let n = sqlx::query(
            "INSERT INTO ent_organisme_contact (id, etablissement_id, organisme_id, personne_id, fonction, du, cree_par)
             VALUES ($1, $2, $3, $4, $5, ent_jour_etablissement($2), $6)
             ON CONFLICT (etablissement_id, organisme_id, personne_id) WHERE au IS NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(organisme)
        .bind(b.personne_id)
        .bind(fonction)
        .bind(acteur)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier(
                "cette personne est déjà un contact de l'organisme",
            ));
        }
        Self::journal_organisme(
            &mut tx,
            etab,
            acteur,
            role,
            "organisme_contact_ajoute",
            "Contact d'organisme ajouté",
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn clore_contact_organisme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contact: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_organismes(etab, acteur, role, &[Action::PersonnesGerer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_organisme_contact SET au = greatest(du, ent_jour_etablissement($1))
              WHERE etablissement_id = $1 AND id = $2 AND au IS NULL",
        )
        .bind(etab)
        .bind(contact)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        Self::journal_organisme(
            &mut tx,
            etab,
            acteur,
            role,
            "organisme_contact_clos",
            "Contact d'organisme clos",
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Rattache un compte payeur d'organisme encore libre.
    pub async fn rattacher_compte_organisme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        organisme: Uuid,
        compte: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_organismes(etab, acteur, role, &[Action::FacturationEngagements])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_organisme WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(organisme)
        .fetch_one(&mut *tx)
        .await?;
        if !existe {
            return Err(DomainError::NotFound.into());
        }
        // Un organisme porte au plus un compte (index unique de la migration 522).
        let pris: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_compte WHERE etablissement_id = $1 AND organisme_id = $2)",
        )
        .bind(etab)
        .bind(organisme)
        .fetch_one(&mut *tx)
        .await?;
        if pris {
            return Err(EntDbError::ConflitDossier(
                "cet organisme a déjà un compte payeur",
            ));
        }
        if !crate::facturation_comptes::rattacher_organisme_tx(&mut tx, etab, compte, organisme)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        Self::journal_organisme(
            &mut tx,
            etab,
            acteur,
            role,
            "organisme_compte_rattache",
            "Compte payeur rattaché",
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
