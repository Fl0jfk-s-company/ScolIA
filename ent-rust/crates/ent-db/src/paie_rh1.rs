//! Socle 49 (paie et administration du personnel), lot RH1a (`docs/socles/49_PAIE.md` §10, §22, §25 ; RHP-100, RHP-247,
//! R-CG47) : l'employeur, les salariés (un agent du socle 6 devient salarié d'un employeur), leur NIR et leur IBAN.
//!
//! * **NIR et IBAN scellés** (`champs_chiffres`, AES-256-GCM, AAD liée à la table, à la colonne et à la ligne) ; en base et
//!   dans toute liste, seuls les **masques** existent en clair ; la valeur n'est rendue que par un geste qui la demande
//!   (`lire_nir_a`, `lire_iban_a`), **journalisé** dans `ent_rh_journal` (ajout seul, codes et identifiants, jamais la valeur) ;
//! * **validité** : clé du NIR, clé mod 97 de l'IBAN (`domain_eleve::paie_rh`) ; un refus ne cite jamais la valeur ;
//! * **IBAN à deux personnes** : une demande (`rh.dossier.gerer`) puis une décision (`paie.iban.valider`) d'une AUTRE personne ;
//!   l'IBAN du salarié ne change qu'à l'acceptation ; une nouvelle demande remplace celle qui attend (la contrainte de la base
//!   garantit une seule demande en attente par salarié) ;
//! * **droits** (§22.1) : `rh.parametrer` (employeur), `rh.dossier.gerer` / `rh.dossier.lire` (salariés, masques),
//!   `paie.iban.valider` (décision, lecture de l'IBAN) ; aucun rôle historique ne les détient par défaut (RH0) ;
//! * un agent n'est salarié qu'une fois par employeur ; le matricule est unique par employeur ; tout est cloisonné par
//!   établissement (clé composite et RLS).
//!
//! Hors de ce lot : dossier et pièces (RH1b), espace salarié, empreinte HMAC des IBAN (48 R-CG47, migration 2995), contrats (RH2).

use crate::champs_chiffres::ChampsSensibles;
use crate::internat_nuit::{conflit, db, refus};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::paie_rh::{iban_masque, iban_valide, nir_masque, nir_valide};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

const T_SALARIE: &str = "ent_rh_salarie";
const T_DEMANDE: &str = "ent_rh_salarie_iban_demande";

/// Le salarié apprend que son IBAN de paie a changé (anti-détournement), sur tous ses comptes ; jamais de chiffre.
async fn avertir_iban_change(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    demande: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let compte: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT p.user_id FROM ent_rh_salarie s \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(compte) = compte.flatten() else {
        return Ok(());
    };
    for u in crate::individu::comptes_de(&mut *conn, etab, compte).await? {
        notifier_personne(
            &mut *conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: u,
                kind: "rh_iban_change",
                titre: "Votre IBAN de paie a changé",
                corps: "L'IBAN sur lequel votre salaire est versé vient d'être modifié. Vous n'avez rien demandé ? \
                        Prévenez tout de suite la direction.",
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: demande,
                cle_dedup: format!("rh_iban_change:{demande}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            demande,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

pub const LOGICIELS_PAIE: [&str; 6] = ["silae", "sage", "ebp", "charlemagne", "cabinet", "autre"];
pub const MOTIFS_REFUS_IBAN: [&str; 4] = [
    "iban_illisible",
    "titulaire_different",
    "piece_manquante",
    "autre",
];

fn coffre() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn unique(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

pub(crate) async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    action: &str,
    salarie: Option<Uuid>,
    objet: Option<Uuid>,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    journaliser_detail(conn, etab, acteur, action, salarie, objet, None, le).await
}

/// Comme `journaliser`, avec un détail court et codé (type de contrat, nature de pièce : jamais une valeur personnelle).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn journaliser_detail(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: impl Into<Option<Uuid>>,
    action: &str,
    salarie: Option<Uuid>,
    objet: Option<Uuid>,
    detail: Option<&str>,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    // Vide : geste automatique, dit en détail par l'appelant.
    let acteur: Option<Uuid> = acteur.into();
    sqlx::query(
        "INSERT INTO ent_rh_journal (id, etablissement_id, le, acteur_user_id, action, salarie_id, objet_id, detail) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(le)
    .bind(acteur)
    .bind(action)
    .bind(salarie)
    .bind(objet)
    .bind(detail)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct LigneSalarie {
    id: Uuid,
    agent_id: Uuid,
    employeur_id: Uuid,
    matricule: String,
    nom: Option<String>,
    nir_masque: String,
    iban_masque: Option<String>,
    opposition_bulletin_electronique: bool,
    cree_le: DateTime<Utc>,
    iban_en_attente: bool,
}

impl From<LigneSalarie> for SalarieDto {
    fn from(l: LigneSalarie) -> Self {
        SalarieDto {
            id: l.id,
            agent_id: l.agent_id,
            employeur_id: l.employeur_id,
            matricule: l.matricule,
            nom: l.nom,
            nir_masque: l.nir_masque,
            iban_masque: l.iban_masque,
            iban_en_attente: l.iban_en_attente,
            opposition_bulletin_electronique: l.opposition_bulletin_electronique,
            cree_le: l.cree_le,
        }
    }
}

/// Prénom et nom d'un salarié `s`. Une personne créée depuis un compte porte son nom entier dans `nom`, sans prénom.
macro_rules! sql_nom_salarie {
    () => {
        "(SELECT nullif(btrim(concat_ws(' ', nullif(btrim(p.prenom), ''), nullif(btrim(p.nom), ''))), '') \
            FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
           WHERE a.etablissement_id = s.etablissement_id AND a.id = s.agent_id)"
    };
}
pub(crate) use sql_nom_salarie;

const SQL_SALARIE: &str = concat!(
    "SELECT s.id, s.agent_id, s.employeur_id, s.matricule, s.nir_masque, s.iban_masque, \
        s.opposition_bulletin_electronique, s.cree_le, \
        EXISTS (SELECT 1 FROM ent_rh_salarie_iban_demande d WHERE d.etablissement_id = s.etablissement_id \
                  AND d.salarie_id = s.id AND d.etat = 'en_attente') AS iban_en_attente, ",
    sql_nom_salarie!(),
    " AS nom \
   FROM ent_rh_salarie s WHERE s.etablissement_id = $1"
);

impl PgEnt {
    // ───────────────────────── Employeur (RHP-100) ─────────────────────────

    /// Déclare l'employeur (`rh.parametrer`) : raison sociale, SIRET (14 chiffres), convention (EPNL seule), logiciel de paie.
    pub async fn rh_declarer_employeur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        saisie: &DeclarerEmployeurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EmployeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let raison = saisie.raison_sociale.trim();
        if raison.is_empty() || raison.chars().count() > 160 || raison.chars().any(char::is_control)
        {
            return Err(refus("raison sociale obligatoire (160 caractères au plus)"));
        }
        let siret: String = saisie
            .siret
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if siret.len() != 14 || !siret.chars().all(|c| c.is_ascii_digit()) {
            return Err(refus("le SIRET compte 14 chiffres"));
        }
        if saisie.idcc.as_deref().is_some_and(|i| i != "3218") {
            return Err(refus(
                "seule la convention EPNL (IDCC 3218) est prise en charge",
            ));
        }
        let logiciel = saisie.logiciel_paie.as_deref().unwrap_or("autre");
        if !LOGICIELS_PAIE.contains(&logiciel) {
            return Err(refus("logiciel de paie inconnu"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_employeur (id, etablissement_id, raison_sociale, siret, idcc, logiciel_paie, \
                    gestionnaire_etablissement, cree_par_user_id, cree_le, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(raison)
        .bind(&siret)
        .bind(saisie.idcc.as_deref())
        .bind(logiciel)
        .bind(saisie.gestionnaire_etablissement.unwrap_or(true))
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if unique(&e) {
                conflit("un employeur de cet établissement porte déjà ce SIRET")
            } else {
                db(e)
            }
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "employeur_declare",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EmployeurDto {
            id,
            raison_sociale: raison.to_string(),
            siret,
            idcc: saisie.idcc.clone(),
            logiciel_paie: logiciel.to_string(),
            gestionnaire_etablissement: saisie.gestionnaire_etablissement.unwrap_or(true),
            cree_le: maintenant,
            adresse: None,
            code_ape: None,
            conges_mode: "ouvrables".to_string(),
            feries_travailles: Vec::new(),
        })
    }

    /// Employeurs de l'établissement (`rh.parametrer` ou `rh.dossier.lire`).
    pub async fn rh_employeurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EmployeurDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhParametrer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(Uuid, String, String, Option<String>, String, bool, DateTime<Utc>, String, Vec<String>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT id, raison_sociale, siret, idcc, logiciel_paie, gestionnaire_etablissement, cree_le, conges_mode, \
                    ARRAY(SELECT f.code FROM ent_rh_ferie_travaille f WHERE f.etablissement_id = e.etablissement_id \
                             AND f.employeur_id = e.id AND f.retire_le IS NULL ORDER BY f.code), adresse, code_ape \
               FROM ent_rh_employeur e WHERE etablissement_id = $1 ORDER BY raison_sociale, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    raison_sociale,
                    siret,
                    idcc,
                    logiciel_paie,
                    gestionnaire_etablissement,
                    cree_le,
                    conges_mode,
                    feries_travailles,
                    adresse,
                    code_ape,
                )| EmployeurDto {
                    id,
                    raison_sociale,
                    siret,
                    idcc,
                    logiciel_paie,
                    gestionnaire_etablissement,
                    cree_le,
                    adresse,
                    code_ape,
                    conges_mode,
                    feries_travailles,
                },
            )
            .collect())
    }

    // ───────────────────────── Salariés ─────────────────────────

    /// Fait d'un agent un salarié d'un employeur (`rh.dossier.gerer`) : NIR contrôlé et scellé, matricule unique.
    pub async fn rh_enroler_salarie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        saisie: &EnrolerSalarieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SalarieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let matricule = saisie.matricule.trim();
        let bon_matricule = !matricule.is_empty()
            && matricule.len() <= 30
            && matricule
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            && matricule
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !bon_matricule {
            return Err(refus(
                "matricule : 30 caractères au plus, lettres, chiffres, point, tiret",
            ));
        }
        let nir = nir_valide(&saisie.nir).map_err(refus)?;
        let id = Uuid::new_v4();
        let scelle = coffre()
            .sceller(T_SALARIE, "nir_chiffre", id, &nir)
            .map_err(EntDbError::Domain)?;
        let masque = nir_masque(&nir);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(saisie.agent_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let employeur_ok: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(saisie.employeur_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if !agent_ok || !employeur_ok {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_rh_salarie (id, etablissement_id, agent_id, employeur_id, matricule, nir_chiffre, nir_masque, \
                    cree_par_user_id, cree_le, modifie_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(saisie.agent_id)
        .bind(saisie.employeur_id)
        .bind(matricule)
        .bind(&scelle)
        .bind(&masque)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if unique(&e) {
                conflit("cet agent est déjà salarié de cet employeur, ou ce matricule est déjà pris")
            } else {
                db(e)
            }
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "salarie_enrole",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let nom: Option<String> = sqlx::query_scalar(concat!(
            "SELECT ",
            sql_nom_salarie!(),
            " FROM ent_rh_salarie s WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(SalarieDto {
            id,
            agent_id: saisie.agent_id,
            employeur_id: saisie.employeur_id,
            matricule: matricule.to_string(),
            nom,
            nir_masque: masque,
            iban_masque: None,
            iban_en_attente: false,
            opposition_bulletin_electronique: false,
            cree_le: maintenant,
        })
    }

    /// Salariés (`rh.dossier.lire`), masques seulement ; `employeur` filtre.
    pub async fn rh_salaries_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Option<Uuid>,
    ) -> Result<Vec<SalarieDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneSalarie> = sqlx::query_as(&format!(
            "{SQL_SALARIE} AND ($2::uuid IS NULL OR s.employeur_id = $2) ORDER BY s.matricule, s.id"
        ))
        .bind(etab)
        .bind(employeur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(SalarieDto::from).collect())
    }

    /// Un salarié (`rh.dossier.lire`), masques seulement.
    pub async fn rh_salarie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<SalarieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: LigneSalarie = sqlx::query_as(&format!("{SQL_SALARIE} AND s.id = $2"))
            .bind(etab)
            .bind(salarie)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// NIR en clair d'un salarié (`rh.dossier.gerer`) ; **journalisé** (RHP-247).
    pub async fn rh_lire_nir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<IdentifiantClairDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let scelle: String = sqlx::query_scalar(
            "SELECT nir_chiffre FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let valeur = coffre()
            .ouvrir(T_SALARIE, "nir_chiffre", salarie, &scelle)
            .map_err(EntDbError::Domain)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "nir_lu",
            Some(salarie),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IdentifiantClairDto { valeur })
    }

    /// IBAN en clair d'un salarié (`paie.iban.valider` ou `paie.payer`) ; **journalisé** (RHP-247).
    pub async fn rh_lire_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<IdentifiantClairDto, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::PaiePayer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::PaieIbanValider)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let scelle: Option<String> = sqlx::query_scalar(
            "SELECT iban_chiffre FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let scelle = scelle.ok_or_else(introuvable)?;
        let valeur = coffre()
            .ouvrir(T_SALARIE, "iban_chiffre", salarie, &scelle)
            .map_err(EntDbError::Domain)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "iban_lu",
            Some(salarie),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IdentifiantClairDto { valeur })
    }

    // ───────────────────────── IBAN à deux personnes ─────────────────────────

    /// Demande un nouvel IBAN pour un salarié (`rh.dossier.gerer`). L'IBAN du salarié ne change pas avant la décision d'une
    /// autre personne ; une demande qui attend est remplacée.
    pub async fn rh_demander_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        saisie: &DemanderIbanBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeIbanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        self.rh_enregistrer_demande_iban(etab, actor, salarie, saisie, maintenant)
            .await
    }

    /// Le corps d'une demande d'IBAN ; l'appelant a vérifié le droit (gestionnaire, ou le salarié pour sa propre fiche).
    pub(crate) async fn rh_enregistrer_demande_iban(
        &self,
        etab: Uuid,
        actor: Uuid,
        salarie: Uuid,
        saisie: &DemanderIbanBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeIbanDto, EntDbError> {
        let iban = iban_valide(&saisie.iban).map_err(refus)?;
        let id = Uuid::new_v4();
        let scelle = coffre()
            .sceller(T_DEMANDE, "iban_chiffre", id, &iban)
            .map_err(EntDbError::Domain)?;
        let masque = iban_masque(&iban);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR SHARE)")
            .bind(etab)
            .bind(salarie)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        sqlx::query(
            "UPDATE ent_rh_salarie_iban_demande SET etat = 'remplace' \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND etat = 'en_attente'",
        )
        .bind(etab)
        .bind(salarie)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_salarie_iban_demande (id, etablissement_id, salarie_id, iban_chiffre, iban_masque, \
                    demande_par_user_id, demande_le) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(&scelle)
        .bind(&masque)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "iban_demande",
            Some(salarie),
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DemandeIbanDto {
            id,
            salarie_id: salarie,
            iban_masque: masque,
            etat: "en_attente".into(),
            demande_par_user_id: actor,
            demande_le: maintenant,
            decide_le: None,
            refus_motif: None,
        })
    }

    /// Demandes d'IBAN en attente (`paie.iban.valider`) : masques seulement.
    pub async fn rh_demandes_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeIbanDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieIbanValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, Uuid, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT id, salarie_id, iban_masque, etat, demande_par_user_id, demande_le, decide_le, refus_motif \
               FROM ent_rh_salarie_iban_demande WHERE etablissement_id = $1 AND etat = 'en_attente' ORDER BY demande_le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    salarie_id,
                    iban_masque,
                    etat,
                    demande_par_user_id,
                    demande_le,
                    decide_le,
                    refus_motif,
                )| DemandeIbanDto {
                    id,
                    salarie_id,
                    iban_masque,
                    etat,
                    demande_par_user_id,
                    demande_le,
                    decide_le,
                    refus_motif,
                },
            )
            .collect())
    }

    /// Accepte ou refuse une demande d'IBAN (`paie.iban.valider`), **par une autre personne que le demandeur**. À
    /// l'acceptation, l'IBAN du salarié est remplacé (scellé de nouveau pour la ligne du salarié) ; au refus, un motif codé.
    pub async fn rh_decider_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande: Uuid,
        decision: &DecisionIbanBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeIbanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieIbanValider)
            .await?;
        if !decision.accepter
            && !decision
                .motif
                .as_deref()
                .is_some_and(|m| MOTIFS_REFUS_IBAN.contains(&m))
        {
            return Err(refus("un refus porte un motif : iban_illisible, titulaire_different, piece_manquante ou autre"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, scelle, masque, demandeur, etat, demande_le): (Uuid, String, String, Uuid, String, DateTime<Utc>) =
            sqlx::query_as(
                "SELECT salarie_id, iban_chiffre, iban_masque, demande_par_user_id, etat, demande_le \
                   FROM ent_rh_salarie_iban_demande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(demande)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if etat != "en_attente" {
            return Err(conflit("cette demande a déjà été traitée ou remplacée"));
        }
        // Ni le demandeur ni le salarié lui-même, à quelque compte que ce soit.
        if crate::individu::meme_individu(&mut tx, etab, demandeur, actor).await?
            || crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await?
        {
            return Err(EntDbError::Forbidden);
        }
        if decision.accepter {
            let coffre = coffre();
            let iban = coffre
                .ouvrir(T_DEMANDE, "iban_chiffre", demande, &scelle)
                .map_err(EntDbError::Domain)?;
            let neuf = coffre
                .sceller(T_SALARIE, "iban_chiffre", salarie, &iban)
                .map_err(EntDbError::Domain)?;
            sqlx::query(
                "UPDATE ent_rh_salarie SET iban_chiffre = $3, iban_masque = $4, modifie_le = $5 \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(salarie)
            .bind(&neuf)
            .bind(&masque)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            avertir_iban_change(&mut tx, etab, salarie, demande, maintenant).await?;
        }
        let nouvel_etat = if decision.accepter {
            "valide"
        } else {
            "refuse"
        };
        let motif = if decision.accepter {
            None
        } else {
            decision.motif.as_deref()
        };
        sqlx::query(
            "UPDATE ent_rh_salarie_iban_demande SET etat = $3, decide_par_user_id = $4, decide_le = $5, refus_motif = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .bind(nouvel_etat)
        .bind(actor)
        .bind(maintenant)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            if decision.accepter {
                "iban_valide"
            } else {
                "iban_refuse"
            },
            Some(salarie),
            Some(demande),
            maintenant,
        )
        .await?;
        if !decision.accepter {
            let avis = crate::paie_rh_avis::Avis {
                kind: "rh_iban_refuse",
                titre: "Votre demande de changement d'IBAN n'est pas retenue",
                corps: "Le motif est dans « Mon espace salarié ».",
            };
            crate::paie_rh_avis::avertir_salarie(&mut tx, etab, salarie, avis, demande, maintenant).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(DemandeIbanDto {
            id: demande,
            salarie_id: salarie,
            iban_masque: masque,
            etat: nouvel_etat.into(),
            demande_par_user_id: demandeur,
            demande_le,
            decide_le: Some(maintenant),
            refus_motif: motif.map(str::to_string),
        })
    }
}
