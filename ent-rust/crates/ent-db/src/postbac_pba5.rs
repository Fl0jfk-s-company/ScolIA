//! Socle 51 (post-bac et apprentissage), lot PBA5 (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §11, §20.4 ; PBA-151, 153 à 158 ;
//! R-PBA19 à R-PBA21) : étudiants boursiers, dispenses d'assiduité, procédure contradictoire, liste CROUS signée puis figée.
//!
//! * un boursier est **déclaré** (secrétariat, étudiant ou CROUS) **sans échelon** (minimisation) ;
//! * un défaut d'assiduité ne figure sur la liste qu'après une **demande de justificatif datée** (délai en jours, 8 par
//!   défaut) conclue « non justifié » ou « sans réponse » (cette dernière seulement l'échéance passée) ;
//! * **aucun signalement pour une absence de moins d'un mois** (R-PBA19) et **aucun** pendant une dispense (R-PBA21) ;
//! * la liste est préparée par la vie scolaire (`postbac.crous`), **signée par la direction** (`postbac.crous.signer`, R-PBA20)
//!   après une nouvelle vérification de chaque ligne, puis **figée** (base) ; la transmission se constate ensuite ;
//! * dispenses : direction. Lecture de la liste : journalisée.
//!
//! Seuil d'assiduité, alerte, information préalable, libre-service et désignations : `postbac_pba5_suite`. Le jour est celui
//! de l'établissement (base).

use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba5_suite::{lire_reglage, prevenir};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

pub const NATURES_LIGNE: [&str; 5] = [
    "defaut_assiduite",
    "abandon",
    "reorientation",
    "alternance",
    "absence_examen",
];
pub const SOURCES_BOURSE: [&str; 3] = ["etudiant", "crous", "secretariat"];
pub const MOTIFS_DISPENSE: [&str; 4] = [
    "stage_etranger",
    "situation_particuliere",
    "amenagement_decide",
    "autre",
];

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneCrous {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub date_fait: NaiveDate,
    pub demande_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ListeCrous {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub signee: bool,
    pub transmise: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct DemandeJustificatif {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub echeance: NaiveDate,
    pub issue: Option<String>,
}

/// Ligne d'une liste telle que lue à l'écran : avec l'identité de l'étudiant, que la direction signe.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneCrousLue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: String,
    pub date_fait: NaiveDate,
    pub demande_id: Option<Uuid>,
    /// Information préalable de l'étudiant (R-PBA42).
    pub informe_le: Option<NaiveDate>,
    pub repondre_avant: Option<NaiveDate>,
    /// Le délai laissé à l'étudiant est écoulé : la signature est possible pour cette ligne.
    pub delai_ecoule: bool,
    pub observation: Option<String>,
}

/// Demande de justificatif suivie : toutes celles en cours, et les conclues des boursiers de l'année.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct DemandeSuivie {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub echeance: NaiveDate,
    pub repondue: bool,
    /// Réponse écrite de l'étudiant (libre-service).
    pub reponse_texte: Option<String>,
    /// Échéance dépassée au jour de l'établissement.
    pub echue: bool,
    pub issue: Option<String>,
    /// Une pièce est jointe (relue par le gestionnaire).
    pub piece: bool,
}

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

pub(crate) async fn jour(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    let (j,): (NaiveDate,) = sqlx::query_as("SELECT ent_jour_etablissement($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(j)
}

/// Un défaut d'assiduité ne se signale pas pour une absence de moins d'un mois (R-PBA19).
async fn assez_ancien(
    conn: &mut PgConnection,
    date_fait: NaiveDate,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    let (ok,): (bool,) = sqlx::query_as("SELECT $1::date <= ($2::date - INTERVAL '1 month')::date")
        .bind(date_fait)
        .bind(jour)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(ok)
}

/// Contrôle d'une ligne (à l'ajout ET à la signature) : boursier, dispense, ancienneté, procédure contradictoire.
async fn controler_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    l: &LigneCrous,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    let b: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_postbac_boursier WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(l.eleve_id)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if b.is_none() {
        return Err(conflit("l'étudiant n'est pas déclaré boursier cette année"));
    }
    if l.date_fait > jour {
        return Err(refus("la date du fait est dans le futur"));
    }
    let d: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_postbac_dispense_assiduite WHERE etablissement_id = $1 AND eleve_id = $2 AND du <= $3 AND au >= $3",
    )
    .bind(etab)
    .bind(l.eleve_id)
    .bind(l.date_fait)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if d.is_some() {
        return Err(conflit(
            "une dispense d'assiduité couvre la date du fait (R-PBA21)",
        ));
    }
    if l.nature == "defaut_assiduite" {
        if !assez_ancien(conn, l.date_fait, jour).await? {
            return Err(conflit(
                "aucun signalement pour une absence de moins d'un mois (R-PBA19)",
            ));
        }
        let demande = l
            .demande_id
            .ok_or_else(|| refus("un défaut d'assiduité exige la demande de justificatif"))?;
        let r: Option<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT eleve_id, issue FROM ent_postbac_justificatif_demande WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (eleve_demande, issue) = r.ok_or_else(introuvable)?;
        if eleve_demande != l.eleve_id {
            return Err(refus(
                "la demande de justificatif concerne un autre étudiant",
            ));
        }
        if !matches!(
            issue.as_deref(),
            Some("non_justifie") | Some("sans_reponse")
        ) {
            return Err(conflit(
                "la procédure contradictoire n'est pas conclue en défaveur de l'étudiant",
            ));
        }
    } else if l.demande_id.is_some() {
        return Err(refus(
            "seule la nature « défaut d'assiduité » cite une demande de justificatif",
        ));
    }
    Ok(())
}

/// Une pièce jointe CROUS ne peut désigner qu'un fichier déposé sous `{etablissement}/postbac-crous/` : elle est détruite
/// avec la liste, elle ne doit donc jamais pouvoir désigner le document d'un autre domaine.
async fn piece_crous_verifier(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    objet: Option<Uuid>,
) -> Result<(), EntDbError> {
    let Some(objet) = objet else { return Ok(()) };
    let connu: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM ent_objet WHERE etablissement_id = $1 AND id = $2 AND supprime_le IS NULL
                        AND cle_objet LIKE $1::text || '/postbac-crous/%')",
    )
    .bind(etab)
    .bind(objet)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if connu {
        Ok(())
    } else {
        Err(refus(
            "cette pièce jointe n'est pas un fichier déposé pour le CROUS",
        ))
    }
}

impl PgEnt {
    /// Contrôle un fichier CROUS (type réel, taille) et l'écrit sous `{etablissement}/postbac-crous/`. Rend l'identifiant du
    /// registre : tant que rien ne le désigne, le balayage quotidien le détruit après le délai de grâce.
    async fn crous_stocker(
        &self,
        etab: Uuid,
        nom: &str,
        content_type: Option<&str>,
        octets: &[u8],
    ) -> Result<Uuid, EntDbError> {
        let valide = self
            .politique_fichiers()
            .valider(
                ent_object::upload::UsageFichier::Document,
                nom,
                content_type,
                octets,
            )
            .map_err(EntDbError::Fichier)?;
        let cle = format!(
            "{etab}/postbac-crous/{}.{}",
            Uuid::new_v4(),
            valide.extension
        );
        self.stocker_objet(etab, &cle, Some(valide.mime), octets)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar(
            "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
        )
        .bind(etab)
        .bind(&cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)
    }

    /// PBA-153, 158 : le gestionnaire dépose une pièce (à citer ensuite dans une dispense ou une transmission de liste).
    pub async fn postbac_crous_piece_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nom: &str,
        content_type: Option<&str>,
        octets: &[u8],
    ) -> Result<Uuid, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        self.crous_stocker(etab, nom, content_type, octets).await
    }

    /// PBA-154 : le gestionnaire joint à une demande la pièce reçue de l'étudiant.
    pub async fn postbac_justificatif_piece_joindre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        nom: &str,
        content_type: Option<&str>,
        octets: &[u8],
    ) -> Result<(), EntDbError> {
        let objet = self
            .postbac_crous_piece_deposer(etab, acteur, role, nom, content_type, octets)
            .await?;
        self.postbac_justificatif_reponse(etab, acteur, role, demande, Some(objet))
            .await
    }

    /// PBA-154 : l'étudiant joint lui-même sa pièce à sa demande (une seule, tant que la procédure est ouverte).
    pub async fn postbac_mon_justificatif_piece(
        &self,
        etab: Uuid,
        user: Uuid,
        demande: Uuid,
        nom: &str,
        content_type: Option<&str>,
        octets: &[u8],
    ) -> Result<(), EntDbError> {
        const OUVERTE: &str = "d.etablissement_id = $1 AND d.id = $2 AND d.issue IS NULL AND d.objet_id IS NULL \
             AND EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.user_id = $3 AND c.eleve_id = d.eleve_id)";
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouverte: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM ent_postbac_justificatif_demande d WHERE {OUVERTE})"
        ))
        .bind(etab)
        .bind(demande)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        if !ouverte {
            return Err(introuvable());
        }
        let objet = self.crous_stocker(etab, nom, content_type, octets).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(&format!(
            "UPDATE ent_postbac_justificatif_demande d SET repondu_le = COALESCE(d.repondu_le, now()), objet_id = $4 WHERE {OUVERTE}"
        ))
        .bind(etab)
        .bind(demande)
        .bind(user)
        .bind(objet)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("demande déjà close ou pièce déjà jointe"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Relit la pièce d'une demande de justificatif (contenu, type) ; consultation journalisée.
    pub async fn postbac_justificatif_piece_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<(Vec<u8>, String), EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let piece: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT o.cle_objet, o.mime FROM ent_postbac_justificatif_demande d \
               JOIN ent_objet o ON o.etablissement_id = d.etablissement_id AND o.id = d.objet_id AND o.supprime_le IS NULL \
              WHERE d.etablissement_id = $1 AND d.id = $2",
        )
        .bind(etab)
        .bind(demande)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let (cle, mime) = piece.ok_or_else(introuvable)?;
        let octets = self.lire_objet(etab, &cle).await?;
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "justificatifs_crous",
            "Lecture d'une pièce de justificatif CROUS",
            false,
        )
        .await?;
        Ok((
            octets,
            mime.unwrap_or_else(|| "application/octet-stream".to_string()),
        ))
    }

    pub(crate) async fn crous_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        signer: bool,
    ) -> Result<(), EntDbError> {
        let a = if signer {
            Action::PostbacCrousSigner
        } else {
            Action::PostbacCrous
        };
        if self.a_action_etablissement(etab, acteur, role, a).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-151 : déclare un étudiant boursier pour l'année (sans échelon). Idempotent pour un boursier déjà actif.
    pub async fn postbac_boursier_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Uuid,
        source: &str,
    ) -> Result<Uuid, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        if !SOURCES_BOURSE.contains(&source) {
            return Err(refus("source de la déclaration inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ex: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_postbac_boursier WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((id,)) = ex {
            return Ok(id);
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_postbac_boursier (id, etablissement_id, eleve_id, annee_id, source, declare_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .bind(source)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire la déclaration de boursier (fin de bourse, erreur) : l'historique reste.
    pub async fn postbac_boursier_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Uuid,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_postbac_boursier SET retire_le = now() WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-155 : enregistre une dispense d'assiduité (direction) ; elle exclut le signalement sur sa période (R-PBA21).
    pub async fn postbac_dispense_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif_code: &str,
        objet_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.crous_exiger(etab, acteur, role, true).await?;
        if !MOTIFS_DISPENSE.contains(&motif_code) {
            return Err(refus("motif de dispense inconnu"));
        }
        if au < du {
            return Err(refus("la fin de la dispense précède son début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_postbac_dispense_assiduite (id, etablissement_id, eleve_id, du, au, motif_code, objet_id, decide_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .bind(motif_code)
        .bind(objet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-153 : demande un justificatif d'assiduité à un étudiant boursier (délai en jours, 1 à 60 ; par défaut celui du
    /// réglage de l'établissement, 8 jours). L'étudiant est prévenu.
    pub async fn postbac_justificatif_demander(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Uuid,
        delai_jours: Option<i64>,
    ) -> Result<DemandeJustificatif, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        if delai_jours.is_some_and(|d| !(1..=60).contains(&d)) {
            return Err(refus("délai de réponse : de 1 à 60 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let delai = match delai_jours {
            Some(d) => d,
            None => i64::from(lire_reglage(&mut tx, etab).await?.delai_justificatif_jours),
        };
        let b: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_postbac_boursier WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if b.is_none() {
            return Err(conflit("l'étudiant n'est pas déclaré boursier cette année"));
        }
        let ouverte: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_postbac_justificatif_demande WHERE etablissement_id = $1 AND eleve_id = $2 AND issue IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte.is_some() {
            return Err(conflit(
                "une demande de justificatif est déjà en cours pour cet étudiant",
            ));
        }
        let j = jour(&mut tx, etab).await?;
        let (id, echeance): (Uuid, NaiveDate) = sqlx::query_as(
            "INSERT INTO ent_postbac_justificatif_demande (id, etablissement_id, eleve_id, demande_par_user_id, echeance) \
             VALUES ($1,$2,$3,$4,$5 + $6::int) RETURNING id, echeance",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .bind(j)
        .bind(delai as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        prevenir(
            &mut tx,
            etab,
            eleve,
            id,
            j,
            "Bourse : justificatif demandé",
            "Un justificatif d'assiduité vous est demandé. Ouvrez « Mon assiduité de boursier » pour répondre avant la date indiquée.",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DemandeJustificatif {
            id,
            eleve_id: eleve,
            echeance,
            issue: None,
        })
    }

    /// PBA-154 (côté gestionnaire) : enregistre la réponse reçue de l'étudiant (pièce facultative). Ne conclut pas.
    pub async fn postbac_justificatif_reponse(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        objet_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        piece_crous_verifier(&mut tx, etab, objet_id).await?;
        let n = sqlx::query(
            "UPDATE ent_postbac_justificatif_demande SET repondu_le = COALESCE(repondu_le, now()), objet_id = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND issue IS NULL \
                AND (repondu_le IS NULL OR (objet_id IS NULL AND $3::uuid IS NOT NULL))",
        )
        .bind(etab)
        .bind(demande)
        .bind(objet_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("demande introuvable, déjà répondue ou conclue"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Conclut la procédure : `justifie` (clôt sans signalement), `non_justifie` (une réponse a été reçue et rejetée) ou
    /// `sans_reponse` (échéance passée, aucune réponse).
    pub async fn postbac_justificatif_conclure(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        issue: &str,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        if !matches!(issue, "justifie" | "non_justifie" | "sans_reponse") {
            return Err(refus("issue inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(NaiveDate, bool, Option<String>)> = sqlx::query_as(
            "SELECT echeance, repondu_le IS NOT NULL, issue FROM ent_postbac_justificatif_demande \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(demande)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (echeance, repondu, deja) = r.ok_or_else(introuvable)?;
        if deja.is_some() {
            return Err(conflit("la procédure est déjà conclue"));
        }
        let j = jour(&mut tx, etab).await?;
        match issue {
            "sans_reponse" if repondu => {
                return Err(conflit(
                    "l'étudiant a répondu : conclure « justifié » ou « non justifié »",
                ))
            }
            "sans_reponse" if j <= echeance => {
                return Err(conflit("le délai de réponse n'est pas échu"))
            }
            "non_justifie" if !repondu && j <= echeance => {
                return Err(conflit(
                    "ni réponse ni échéance atteinte : l'étudiant peut encore répondre",
                ))
            }
            _ => {}
        }
        sqlx::query(
            "UPDATE ent_postbac_justificatif_demande SET issue = $3, conclu_par_user_id = $4, conclu_le = now() \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .bind(issue)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-156 : ouvre la liste CROUS en préparation de l'année (une seule non signée par année).
    pub async fn postbac_liste_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ex: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_postbac_liste_crous WHERE etablissement_id = $1 AND annee_id = $2 AND signe_le IS NULL",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((id,)) = ex {
            return Ok(id);
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_postbac_liste_crous (id, etablissement_id, annee_id, prepare_par_user_id) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(etab)
            .bind(annee)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Ajoute un étudiant à la liste en préparation, après contrôle (boursier, dispense, un mois, procédure contradictoire).
    pub async fn postbac_liste_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste: Uuid,
        eleve: Uuid,
        nature: &str,
        date_fait: NaiveDate,
        demande_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        if !NATURES_LIGNE.contains(&nature) {
            return Err(refus("nature de signalement inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT annee_id, signe_le IS NOT NULL FROM ent_postbac_liste_crous WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(liste)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, signee) = l.ok_or_else(introuvable)?;
        if signee {
            return Err(conflit("liste signée : figée"));
        }
        let ligne = LigneCrous {
            id: Uuid::new_v4(),
            eleve_id: eleve,
            nature: nature.into(),
            date_fait,
            demande_id,
        };
        let j = jour(&mut tx, etab).await?;
        controler_ligne(&mut tx, etab, annee, &ligne, j).await?;
        sqlx::query(
            "INSERT INTO ent_postbac_liste_crous_ligne (id, etablissement_id, liste_id, eleve_id, nature, date_fait, demande_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(ligne.id)
        .bind(etab)
        .bind(liste)
        .bind(eleve)
        .bind(nature)
        .bind(date_fait)
        .bind(demande_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("cet étudiant figure déjà sur la liste pour cette nature"),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(ligne.id)
    }

    /// Retire une ligne de la liste en préparation.
    pub async fn postbac_liste_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ligne: Uuid,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_postbac_liste_crous_ligne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ligne)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.message().contains("figées") => {
                conflit("liste signée : figée")
            }
            _ => db(e),
        })?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-157 : la direction signe la liste (R-PBA20). Chaque ligne est revérifiée (une dispense accordée depuis, un
    /// boursier retiré) ; une liste vide ne se signe pas. La liste est ensuite figée.
    pub async fn postbac_liste_signer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste: Uuid,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, true).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT annee_id, signe_le IS NOT NULL FROM ent_postbac_liste_crous WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(liste)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, signee) = l.ok_or_else(introuvable)?;
        if signee {
            return Err(conflit("liste déjà signée"));
        }
        let lignes: Vec<LigneCrous> = sqlx::query_as(
            "SELECT id, eleve_id, nature, date_fait, demande_id FROM ent_postbac_liste_crous_ligne WHERE etablissement_id = $1 AND liste_id = $2",
        )
        .bind(etab)
        .bind(liste)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.is_empty() {
            return Err(conflit("une liste vide ne se signe pas"));
        }
        let j = jour(&mut tx, etab).await?;
        for l in &lignes {
            controler_ligne(&mut tx, etab, annee, l, j).await?;
            // R-PBA42 : informé avant la signature, et son délai écoulé.
            let info: Option<(bool,)> = sqlx::query_as(
                "SELECT delai_jours = 0 OR repondre_avant < $6 FROM ent_postbac_info_crous \
                  WHERE etablissement_id = $1 AND liste_id = $2 AND eleve_id = $3 AND nature = $4 AND date_fait = $5",
            )
            .bind(etab)
            .bind(liste)
            .bind(l.eleve_id)
            .bind(&l.nature)
            .bind(l.date_fait)
            .bind(j)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match info {
                None => {
                    return Err(conflit(
                        "un étudiant n'a pas été informé de sa présence sur la liste (R-PBA42)",
                    ))
                }
                Some((false,)) => {
                    return Err(conflit(
                        "le délai de réponse d'un étudiant informé n'est pas écoulé",
                    ))
                }
                Some((true,)) => {}
            }
        }
        sqlx::query("UPDATE ent_postbac_liste_crous SET signe_le = now(), signe_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(liste)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-158 : constate la transmission au CROUS (hors ScolIA ou par un échange déclaré) ; seulement après signature.
    pub async fn postbac_liste_transmettre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste: Uuid,
        objet_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, true).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        piece_crous_verifier(&mut tx, etab, objet_id).await?;
        let n = sqlx::query(
            "UPDATE ent_postbac_liste_crous SET transmis_le = now(), transmis_par_user_id = $3, objet_id = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND signe_le IS NOT NULL AND transmis_le IS NULL",
        )
        .bind(etab)
        .bind(liste)
        .bind(acteur)
        .bind(objet_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("liste inconnue, non signée ou déjà transmise"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Année scolaire courante (identifiant et libellé), pour les écrans CROUS.
    pub async fn postbac_crous_annee(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Option<(Uuid, String)>, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, libelle FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)
    }

    /// Demandes de justificatif à suivre pour l'année : sans elle, une demande en cours serait introuvable (consultation
    /// journalisée).
    pub async fn postbac_justificatif_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<DemandeSuivie>, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = jour(&mut conn, etab).await?;
        let demandes: Vec<DemandeSuivie> = sqlx::query_as(
            "SELECT d.id, d.eleve_id, e.nom, e.prenom, d.echeance, d.repondu_le IS NOT NULL AS repondue, d.reponse_texte, d.echeance < $3 AS echue, d.issue, d.objet_id IS NOT NULL AS piece \
               FROM ent_postbac_justificatif_demande d \
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id \
              WHERE d.etablissement_id = $1 AND (d.issue IS NULL OR EXISTS (SELECT 1 FROM ent_postbac_boursier b \
                     WHERE b.etablissement_id = d.etablissement_id AND b.eleve_id = d.eleve_id AND b.annee_id = $2)) \
              ORDER BY (d.issue IS NULL) DESC, d.echeance DESC, d.id LIMIT 500",
        )
        .bind(etab)
        .bind(annee)
        .bind(j)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        drop(conn);
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "justificatifs_crous",
            "Consultation des demandes de justificatif CROUS",
            false,
        )
        .await?;
        Ok(demandes)
    }

    /// Lit une liste et ses lignes (consultation journalisée).
    pub async fn postbac_liste_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste: Uuid,
    ) -> Result<(ListeCrous, Vec<LigneCrousLue>), EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<ListeCrous> = sqlx::query_as(
            "SELECT id, annee_id, signe_le IS NOT NULL AS signee, transmis_le IS NOT NULL AS transmise \
               FROM ent_postbac_liste_crous WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(liste)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let l = l.ok_or_else(introuvable)?;
        let j = jour(&mut conn, etab).await?;
        let lignes: Vec<LigneCrousLue> = sqlx::query_as(
            "SELECT l.id, l.eleve_id, e.nom, e.prenom, l.nature, l.date_fait, l.demande_id, i.informe_le, i.repondre_avant, \
                    COALESCE(i.delai_jours = 0 OR i.repondre_avant < $3, false) AS delai_ecoule, i.observation \
               FROM ent_postbac_liste_crous_ligne l \
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
          LEFT JOIN ent_postbac_info_crous i ON i.etablissement_id = l.etablissement_id AND i.liste_id = l.liste_id \
                AND i.eleve_id = l.eleve_id AND i.nature = l.nature AND i.date_fait = l.date_fait \
              WHERE l.etablissement_id = $1 AND l.liste_id = $2 ORDER BY e.nom, e.prenom, l.date_fait, l.id",
        )
        .bind(etab)
        .bind(liste)
        .bind(j)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        drop(conn);
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "liste_crous",
            "Consultation d'une liste CROUS",
            false,
        )
        .await?;
        Ok((l, lignes))
    }
}
