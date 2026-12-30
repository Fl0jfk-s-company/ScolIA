//! Socle 36, lot SO5 : **psychologue, coordination** (niveau 1, derrière l'attestation du DPO). Conception :
//! `docs/socles/36_SUIVI_SOCIAL.md` §14.5 (SOC-170 à SOC-175) ; R-SOC6, R-SOC17, R-SOC18 ; DSOC-02, DSOC-03, DSOC-12.
//!
//! * Entretiens (date, durée, nature neutre) **sans note** : la note clinique relève du cabinet (niveau 2, HDS), jamais de ce lot.
//! * Suivis : un seul suivi vivant par élève et par cercle ; l'ouverture et la clôture sont des actes du professionnel.
//! * Consentements des titulaires (bilan, suivi) et opposition de l'élève à une communication à ses parents.
//! * Communications dans l'ENT, texte scellé, **aucun courriel** (remplace `signale_famille`). Le destinataire est un titulaire à
//!   autorité parentale active ; pour un élève qui décide seul (majeur), seul un titulaire que l'élève a lui-même autorisé les reçoit.
//! * Toute opération exige le niveau 1 actif (attestation du DPO) : sans elle, rien n'est possible. Tout est tracé (R-SOC17).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

const T_COMM: &str = "ent_sui_communication";
pub const NATURES_ENTRETIEN: [&str; 5] = [
    "individuel",
    "famille",
    "orientation",
    "urgence",
    "partenaire",
];
pub const OBJETS_CONSENTEMENT: [&str; 2] = ["bilan", "suivi"];
const TEXTE_MAX: usize = 5_000;
const CERCLE: &str = "psy";

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("déjà enregistré")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        _ => db(e),
    }
}

/// Le compte d'un titulaire de l'autorité parentale.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct TitulaireLigne {
    pub user_id: Uuid,
    pub nom: String,
}

/// Un entretien tenu (sans note).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EntretienLigne {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub le: NaiveDate,
    pub duree_minutes: i32,
    pub nature: String,
}

/// Un suivi du professionnel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SuiviLigne {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub eleve_accepte_pastille: bool,
}

/// Un consentement de titulaire.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ConsentementLigne {
    pub id: Uuid,
    pub objet: String,
    pub titulaire_user_id: Uuid,
    pub donne_le: DateTime<Utc>,
    pub retire_le: Option<DateTime<Utc>>,
}

/// Une opposition de l'élève.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OppositionLigne {
    pub id: Uuid,
    pub le: DateTime<Utc>,
    pub leve_le: Option<DateTime<Utc>>,
}

/// Une communication reçue par un titulaire.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CommunicationRecue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub envoye_le: DateTime<Utc>,
    pub texte: String,
}

/// Un accès ouvert par l'élève majeur.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AccesMajeurLigne {
    pub id: Uuid,
    pub titulaire_user_id: Uuid,
    pub du: DateTime<Utc>,
}

impl PgEnt {
    /// Entre dans une opération du lot : droit, niveau 1 actif, transaction ouverte.
    pub(crate) async fn psy_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<TenantTx<'_>, EntDbError> {
        self.dem_exiger(etab, acteur, role, action).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Self::dem_niveau_n1(&mut tx, etab).await? {
            return Err(refus(
                "le suivi psychologique exige le niveau 1 (attestation du DPO)",
            ));
        }
        Ok(tx)
    }

    /// Vrai si l'élève décide seul (majeur, émancipé).
    async fn psy_decide_seul(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar("SELECT ent_eleve_decide_seul($1, $2)")
            .bind(etab)
            .bind(eleve)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)
    }

    /// Les comptes titulaires de l'autorité parentale d'un élève (pour recueillir un accord ou écrire).
    async fn psy_titulaires_de(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<TitulaireLigne>, EntDbError> {
        sqlx::query_as::<_, TitulaireLigne>(
            "SELECT DISTINCT u.id AS user_id, u.display_name AS nom FROM ent_eleve_lien_famille l \
               JOIN ent_user u ON u.id = l.user_id \
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale ORDER BY 2, 1",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
    }

    /// Titulaires d'un élève, pour le psychologue (lecture tracée).
    pub async fn so5_titulaires(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<TitulaireLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let l = Self::psy_titulaires_de(&mut tx, etab, eleve).await?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "titulaires_lus",
            Some(eleve),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Vrai si l'utilisateur est un titulaire à autorité parentale active de l'élève.
    pub(crate) async fn psy_titulaire(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve: Uuid,
        user: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND autorite_parentale)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    /// Enregistre un entretien (SOC-170) : jour (pas dans le futur, pas plus de 60 jours en arrière), durée, nature neutre. Aucune note.
    pub async fn so5_entretien_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        le: NaiveDate,
        duree_minutes: i32,
        nature: &str,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_ENTRETIEN.contains(&nature) || !(5..=480).contains(&duree_minutes) {
            return Err(refus("nature ou durée invalide"));
        }
        let aujourdhui = domain_eleve::horloge::jour_paris();
        if le > aujourdhui || le < aujourdhui - Duration::days(60) {
            return Err(refus("jour invalide : pas dans le futur, 60 jours au plus"));
        }
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_entretien (id, etablissement_id, eleve_id, cercle, professionnel_user_id, le, duree_minutes, nature) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(CERCLE)
        .bind(acteur)
        .bind(le)
        .bind(duree_minutes)
        .bind(nature)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "entretien",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Mes entretiens, les plus récents d'abord (200 au plus), éventuellement pour un élève.
    pub async fn so5_entretiens_mes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<EntretienLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let l: Vec<(Uuid, Uuid, NaiveDate, i32, String)> = sqlx::query_as(
            "SELECT id, eleve_id, le, duree_minutes, nature FROM ent_sui_entretien \
              WHERE etablissement_id = $1 AND professionnel_user_id = $2 AND ($3::uuid IS NULL OR eleve_id = $3) \
              ORDER BY le DESC, id LIMIT 200",
        )
        .bind(etab)
        .bind(acteur)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, eleve_id, le, duree_minutes, nature)| EntretienLigne {
                id,
                eleve_id,
                le,
                duree_minutes,
                nature,
            })
            .collect())
    }

    /// Ouvre un suivi (SOC-171) : un seul suivi vivant par élève.
    pub async fn so5_suivi_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        eleve_accepte_pastille: bool,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_suivi (id, etablissement_id, eleve_id, cercle, professionnel_user_id, eleve_accepte_pastille) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(CERCLE)
        .bind(acteur)
        .bind(eleve_accepte_pastille)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "suivi_ouvert",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Clôt un de mes suivis (une seule fois).
    pub async fn so5_suivi_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let r = sqlx::query(
            "UPDATE ent_sui_suivi SET clos_le = now() WHERE etablissement_id = $1 AND id = $2 AND professionnel_user_id = $3 AND cercle = 'psy' AND clos_le IS NULL",
        )
        .bind(etab)
        .bind(suivi)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "suivi_clos",
            Some(suivi),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Mes suivis (vivants d'abord).
    pub async fn so5_suivis_mes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SuiviLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let l: Vec<(Uuid, Uuid, DateTime<Utc>, Option<DateTime<Utc>>, bool)> = sqlx::query_as(
            "SELECT id, eleve_id, ouvert_le, clos_le, eleve_accepte_pastille FROM ent_sui_suivi \
              WHERE etablissement_id = $1 AND professionnel_user_id = $2 AND cercle = 'psy' \
              ORDER BY (clos_le IS NOT NULL), ouvert_le DESC, id LIMIT 200",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, ouvert_le, clos_le, eleve_accepte_pastille)| SuiviLigne {
                    id,
                    eleve_id,
                    ouvert_le,
                    clos_le,
                    eleve_accepte_pastille,
                },
            )
            .collect())
    }

    /// Enregistre l'accord d'un titulaire à un bilan ou à un suivi (SOC-172). Le titulaire doit avoir l'autorité parentale active.
    pub async fn so5_consentement_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        objet: &str,
        titulaire: Uuid,
    ) -> Result<Uuid, EntDbError> {
        if !OBJETS_CONSENTEMENT.contains(&objet) {
            return Err(refus("objet inconnu"));
        }
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        if !Self::psy_titulaire(&mut tx, etab, eleve, titulaire).await? {
            return Err(refus(
                "ce compte n'est pas titulaire de l'autorité parentale",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_consentement (id, etablissement_id, eleve_id, objet, titulaire_user_id, enregistre_par) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(objet)
        .bind(titulaire)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "consentement",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Enregistre le retrait d'un consentement (une seule fois).
    pub async fn so5_consentement_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        consentement: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let r = sqlx::query(
            "UPDATE ent_sui_consentement SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(consentement)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "consentement_retire",
            Some(consentement),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Consentements d'un élève (journalisé : ce sont des données du cercle).
    pub async fn so5_consentements_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<ConsentementLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let l: Vec<(Uuid, String, Uuid, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, objet, titulaire_user_id, donne_le, retire_le FROM ent_sui_consentement \
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY donne_le DESC, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "consentements_lus",
            Some(eleve),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, objet, titulaire_user_id, donne_le, retire_le)| ConsentementLigne {
                    id,
                    objet,
                    titulaire_user_id,
                    donne_le,
                    retire_le,
                },
            )
            .collect())
    }

    /// Enregistre l'opposition de l'élève à une communication à ses parents (SOC-175).
    pub async fn so5_opposition_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_opposition_eleve (id, etablissement_id, eleve_id, cercle, enregistre_par) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(CERCLE)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "opposition",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Lève une opposition (une seule fois).
    pub async fn so5_opposition_lever(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        opposition: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let r = sqlx::query(
            "UPDATE ent_sui_opposition_eleve SET leve_le = now() WHERE etablissement_id = $1 AND id = $2 AND cercle = 'psy' AND leve_le IS NULL",
        )
        .bind(etab)
        .bind(opposition)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "opposition_levee",
            Some(opposition),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Oppositions d'un élève (journalisé).
    pub async fn so5_oppositions_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<OppositionLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let l: Vec<(Uuid, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, le, leve_le FROM ent_sui_opposition_eleve WHERE etablissement_id = $1 AND eleve_id = $2 AND cercle = 'psy' ORDER BY le DESC, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "oppositions_lues",
            Some(eleve),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, le, leve_le)| OppositionLigne { id, le, leve_le })
            .collect())
    }

    /// Envoie une communication à un titulaire, dans l'ENT (SOC-174), jamais par courriel. Refusée si l'élève s'oppose, sauf décision
    /// expresse du professionnel (`malgre_opposition`), qui est alors enregistrée.
    pub async fn so5_communication_envoyer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        destinataire: Uuid,
        texte: &str,
        malgre_opposition: bool,
    ) -> Result<Uuid, EntDbError> {
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus("texte vide ou trop long"));
        }
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let autorise = if Self::psy_decide_seul(&mut tx, etab, eleve).await? {
            Self::psy_acces_majeur_vivant(&mut tx, etab, eleve, destinataire).await?
        } else {
            Self::psy_titulaire(&mut tx, etab, eleve, destinataire).await?
        };
        if !autorise {
            return Err(refus(
                "ce destinataire n'est pas habilité à recevoir une communication sur cet élève",
            ));
        }
        let opposition: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_opposition_eleve WHERE etablissement_id = $1 AND eleve_id = $2 AND cercle = 'psy' AND leve_le IS NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if opposition && !malgre_opposition {
            return Err(conflit("l'élève s'oppose à cette communication"));
        }
        let id = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_COMM, "texte", id, texte)?;
        sqlx::query(
            "INSERT INTO ent_sui_communication (id, etablissement_id, eleve_id, cercle, auteur_user_id, destinataire_user_id, texte, malgre_opposition) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(CERCLE)
        .bind(acteur)
        .bind(destinataire)
        .bind(scelle)
        .bind(opposition && malgre_opposition)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "communication",
            Some(id),
            (opposition && malgre_opposition).then_some("malgre_opposition"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn psy_acces_majeur_vivant(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve: Uuid,
        titulaire: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_acces_majeur WHERE etablissement_id = $1 AND eleve_id = $2 AND titulaire_user_id = $3 AND revoque_le IS NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(titulaire)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    /// Les communications reçues par un titulaire, tant qu'il est habilité (autorité parentale active ; ou accès ouvert par l'élève
    /// majeur). Lecture tracée.
    pub async fn so5_communications_recues(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CommunicationRecue>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviCommunicationLire)
            .await?;
        let l: Vec<(Uuid, Uuid, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, c.envoye_le, c.texte FROM ent_sui_communication c \
              WHERE c.etablissement_id = $1 AND c.destinataire_user_id = $2 AND c.cercle = 'psy' \
                AND ((NOT ent_eleve_decide_seul(c.etablissement_id, c.eleve_id) AND EXISTS ( \
                        SELECT 1 FROM ent_eleve_lien_famille l WHERE l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id \
                           AND l.user_id = c.destinataire_user_id AND l.autorite_parentale)) \
                  OR (ent_eleve_decide_seul(c.etablissement_id, c.eleve_id) AND EXISTS ( \
                        SELECT 1 FROM ent_sui_acces_majeur a WHERE a.etablissement_id = c.etablissement_id AND a.eleve_id = c.eleve_id \
                           AND a.titulaire_user_id = c.destinataire_user_id AND a.revoque_le IS NULL))) \
              ORDER BY c.envoye_le DESC, c.id LIMIT 100",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::with_capacity(l.len());
        for (id, eleve_id, envoye_le, texte) in l {
            let texte = self
                .infirmerie_repo()
                .champs()
                .ouvrir(T_COMM, "texte", id, &texte)?;
            sortie.push(CommunicationRecue {
                id,
                eleve_id,
                envoye_le,
                texte,
            });
        }
        if !sortie.is_empty() {
            Self::suivi_tracer(
                &mut tx,
                etab,
                acteur,
                role,
                CERCLE,
                "communications_lues",
                None,
                None,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// L'élève qui décide seul (majeur) ouvre l'accès d'un de ses titulaires aux communications.
    pub async fn so5_acces_majeur_accorder(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        titulaire: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviAccesMajeurGerer)
            .await?;
        let eleve = Self::dem_eleve_du_compte(&mut tx, etab, acteur).await?;
        if !Self::psy_decide_seul(&mut tx, etab, eleve).await? {
            return Err(refus("réservé à l'élève qui décide seul"));
        }
        let lie: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(titulaire)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !lie {
            return Err(refus("ce compte n'est pas un de vos responsables"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_acces_majeur (id, etablissement_id, eleve_id, titulaire_user_id) VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(titulaire)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// L'élève retire un accès.
    pub async fn so5_acces_majeur_revoquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        acces: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviAccesMajeurGerer)
            .await?;
        let eleve = Self::dem_eleve_du_compte(&mut tx, etab, acteur).await?;
        let r = sqlx::query(
            "UPDATE ent_sui_acces_majeur SET revoque_le = now() WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND revoque_le IS NULL",
        )
        .bind(etab)
        .bind(acces)
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les accès que l'élève a ouverts.
    pub async fn so5_acces_majeur_mes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AccesMajeurLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviAccesMajeurGerer)
            .await?;
        let eleve = Self::dem_eleve_du_compte(&mut tx, etab, acteur).await?;
        let l: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, titulaire_user_id, du FROM ent_sui_acces_majeur WHERE etablissement_id = $1 AND eleve_id = $2 AND revoque_le IS NULL ORDER BY du, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, titulaire_user_id, du)| AccesMajeurLigne {
                id,
                titulaire_user_id,
                du,
            })
            .collect())
    }
}
