//! Socle 39 (stages), lot ST9 : **mobilité internationale** (`39_STAGES.md` §13.6, STG-311).
//!
//! * Organisme étranger : pas de SIRET, un identifiant national et un pays (`stages.organismes.gerer`).
//! * Mobilité d'un stage : pays, seconde langue de la convention, pièces exigées, contacts d'urgence
//!   (écriture `stages.preparer` ; contacts et références lus du référent, de `stages.preparer` et de la direction).
//! * **Départ bloqué** tant qu'une pièce exigée manque : la liste vient de la seule fonction SQL
//!   `ent_stage_mobilite_manquants`. Tant qu'il manque quelque chose et que le départ n'est pas enregistré, l'appel
//!   attend l'élève au lycée (`assiduite_attendus.rs`).
//! * La convention bilingue n'est pas fabriquée par ScolIA : la version signée se constate comme une pièce.

use ent_auth::Action;
use ent_types::stages_mobilite::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{evenement, fin, introuvable, tenant};

type R<T> = Result<T, EntDbError>;

const EV_MOBILITE: &str = "stages.mobilite";

/// Les pièces, dans l'ordre de l'écran.
const PIECES: [&str; 5] = [
    "ast",
    "assurance_rapatriement",
    "assurance_rc",
    "ariane",
    "convention_bilingue",
];
const ETATS: [&str; 4] = ["manquante", "recue", "verifiee", "sans_objet"];
const MAX_CONTACTS: usize = 5;

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn invalide(message: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, message)
}

/// Texte obligatoire borné.
fn requis(s: &str, max: usize, message: &'static str) -> R<String> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > max {
        return Err(invalide(message));
    }
    Ok(s.to_string())
}

fn facultatif(s: Option<&str>, max: usize, message: &'static str) -> R<Option<String>> {
    match s.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => requis(s, max, message).map(Some),
        None => Ok(None),
    }
}

fn pays_etranger(s: &str) -> R<String> {
    let p = s.trim().to_ascii_uppercase();
    if p.len() != 2 || !p.chars().all(|c| c.is_ascii_uppercase()) || p == "FR" {
        return Err(invalide(
            "indiquez le code à deux lettres d'un pays étranger",
        ));
    }
    Ok(p)
}

async fn manquants(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<Vec<String>> {
    let l: Vec<(String,)> = sqlx::query_as("SELECT code FROM ent_stage_mobilite_manquants($1, $2)")
        .bind(etab)
        .bind(stage)
        .fetch_all(conn)
        .await
        .map_err(ecriture)?;
    Ok(l.into_iter().map(|(c,)| c).collect())
}

/// État du dossier, verrouillé ; une mobilité ne s'écrit plus sur un stage annulé, rompu ou clos.
async fn exiger_modifiable(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<()> {
    let e: Option<(String,)> = sqlx::query_as(
        "SELECT etat FROM ent_stage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    let (e,) = e.ok_or_else(introuvable)?;
    if matches!(e.as_str(), "annule" | "rompu" | "clos") {
        return Err(refus(
            RefusMetier::Conflit,
            "ce stage n'est plus modifiable",
        ));
    }
    Ok(())
}

async fn exiger_declaree(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<()> {
    let ok: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_stage_mobilite WHERE etablissement_id = $1 AND stage_id = $2 AND retiree_le IS NULL",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    if ok.is_none() {
        return Err(refus(
            RefusMetier::Conflit,
            "déclarez d'abord la mobilité de ce stage",
        ));
    }
    Ok(())
}

impl PgEnt {
    /// Ouvre une écriture de mobilité : `stages.preparer`, élève visible de l'acteur, stage modifiable.
    async fn ecrire_mobilite(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
    ) -> R<crate::tenant_tx::TenantTx<'static>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let (d, _) = self.droits_suivi(a, stage).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, d.eleve_id)
            .await?;
        exiger_modifiable(&mut tx, etab, stage).await?;
        Ok(tx)
    }

    /// La mobilité d'un dossier, ses pièces et ce qui manque.
    pub async fn mobilite_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<MobiliteDto> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            return Err(EntDbError::Forbidden);
        }
        let interne = droits.suivre || droits.valider;
        let peut_agir = self
            .a_action_etablissement(
                a.etablissement_id,
                a.user_id,
                a.role,
                Action::StagesPreparer,
            )
            .await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, d.eleve_id)
            .await?;
        let organisme = sqlx::query(
            "SELECT o.id, o.pays, o.identifiant_type, o.identifiant_national
               FROM ent_stage s
               JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let m = sqlx::query(
            "SELECT pays, convention_langue, depart_le FROM ent_stage_mobilite
              WHERE etablissement_id = $1 AND stage_id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mut sortie = MobiliteDto {
            declaree: m.is_some(),
            pays: m.as_ref().map(|r| r.get("pays")),
            convention_langue: m.as_ref().and_then(|r| r.get("convention_langue")),
            organisme_id: organisme.as_ref().map(|r| r.get("id")),
            organisme_pays: organisme.as_ref().map(|r| r.get("pays")),
            organisme_identifiant_type: organisme.as_ref().and_then(|r| r.get("identifiant_type")),
            organisme_identifiant: organisme
                .as_ref()
                .and_then(|r| r.get("identifiant_national")),
            pieces: Vec::new(),
            contacts: Vec::new(),
            manquants: Vec::new(),
            depart_possible: false,
            depart_le: m.as_ref().and_then(|r| r.get("depart_le")),
            peut_agir,
        };
        if !sortie.declaree {
            fin(tx).await?;
            return Ok(sortie);
        }
        sortie.manquants = manquants(&mut tx, etab, stage).await?;
        sortie.depart_possible = sortie.manquants.is_empty();
        let lignes = sqlx::query(
            "SELECT code, etat, reference, valide_jusqu_au, motif FROM ent_stage_mobilite_piece
              WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        for code in PIECES {
            let ligne = lignes.iter().find(|r| r.get::<String, _>("code") == code);
            let exigee = match code {
                "assurance_rapatriement" | "assurance_rc" | "ariane" => true,
                "convention_bilingue" => sortie.convention_langue.is_some(),
                // L'âge est jugé par la base : exigée si elle manque, ou si une ligne existe déjà.
                _ => ligne.is_some() || sortie.manquants.iter().any(|x| x == code),
            };
            if !exigee && ligne.is_none() && code != "ast" {
                continue;
            }
            sortie.pieces.push(PieceMobiliteDto {
                code: code.to_string(),
                exigee,
                etat: ligne.map_or_else(|| "manquante".to_string(), |r| r.get("etat")),
                reference: ligne.filter(|_| interne).and_then(|r| r.get("reference")),
                valide_jusqu_au: ligne.and_then(|r| r.get("valide_jusqu_au")),
                motif: ligne.filter(|_| interne).and_then(|r| r.get("motif")),
            });
        }
        if interne {
            let l: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
                "SELECT nom, lien, telephone, email FROM ent_stage_contact_urgence
                  WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY ordre",
            )
            .bind(etab)
            .bind(stage)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?;
            sortie.contacts = l
                .into_iter()
                .map(|(nom, lien, telephone, email)| ContactUrgenceDto {
                    nom,
                    lien,
                    telephone,
                    email,
                })
                .collect();
        }
        fin(tx).await?;
        Ok(sortie)
    }

    /// Déclare (ou corrige) la mobilité d'un dossier.
    pub async fn declarer_mobilite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: DeclarerMobiliteBody,
    ) -> R<()> {
        let pays = pays_etranger(&b.pays)?;
        let langue = b
            .convention_langue
            .as_deref()
            .map(|l| l.trim().to_ascii_lowercase())
            .filter(|l| !l.is_empty() && l != "fr");
        if langue
            .as_deref()
            .is_some_and(|l| l.len() != 2 || !l.chars().all(|c| c.is_ascii_lowercase()))
        {
            return Err(invalide(
                "indiquez la seconde langue par son code à deux lettres",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = self.ecrire_mobilite(a, stage).await?;
        sqlx::query(
            "INSERT INTO ent_stage_mobilite (id, etablissement_id, stage_id, pays, convention_langue, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET pays = EXCLUDED.pays,
                convention_langue = EXCLUDED.convention_langue, retiree_le = NULL, retiree_par = NULL,
                retrait_motif = NULL, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(pays)
        .bind(langue)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_MOBILITE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// Retire une mobilité déclarée à tort (rien ne s'efface ; refusé une fois l'élève parti).
    pub async fn retirer_mobilite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: RetirerMobiliteBody,
    ) -> R<()> {
        let motif = requis(&b.motif, 500, "dites pourquoi la mobilité est retirée")?;
        let etab = a.etablissement_id;
        let mut tx = self.ecrire_mobilite(a, stage).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_mobilite SET retiree_le = now(), retiree_par = $3, retrait_motif = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND stage_id = $2 AND retiree_le IS NULL AND depart_le IS NULL",
        )
        .bind(etab)
        .bind(stage)
        .bind(a.user_id)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(refus(
                RefusMetier::Conflit,
                "aucune mobilité à retirer, ou le départ est déjà enregistré",
            ));
        }
        evenement(
            &mut tx,
            etab,
            EV_MOBILITE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    pub async fn piece_mobilite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        code: &str,
        b: PieceMobiliteBody,
    ) -> R<()> {
        if !PIECES.contains(&code) || !ETATS.contains(&b.etat.as_str()) {
            return Err(invalide("pièce ou état inconnu"));
        }
        let reference = facultatif(b.reference.as_deref(), 120, "la référence est trop longue")?;
        let motif = facultatif(b.motif.as_deref(), 500, "le motif est trop long")?;
        if b.etat == "sans_objet" && (code != "ariane" || motif.is_none()) {
            return Err(invalide(
                "seule l'inscription Ariane peut être sans objet, avec son motif",
            ));
        }
        if b.etat == "verifiee"
            && matches!(code, "assurance_rapatriement" | "assurance_rc")
            && b.valide_jusqu_au.is_none()
        {
            return Err(invalide("indiquez la fin de validité de l'assurance"));
        }
        let etab = a.etablissement_id;
        let mut tx = self.ecrire_mobilite(a, stage).await?;
        exiger_declaree(&mut tx, etab, stage).await?;
        sqlx::query(
            "INSERT INTO ent_stage_mobilite_piece
                (id, etablissement_id, stage_id, code, etat, reference, valide_jusqu_au, motif, maj_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id, stage_id, code) DO UPDATE SET etat = EXCLUDED.etat,
                reference = EXCLUDED.reference, valide_jusqu_au = EXCLUDED.valide_jusqu_au,
                motif = EXCLUDED.motif, maj_par = EXCLUDED.maj_par, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(code)
        .bind(&b.etat)
        .bind(reference)
        .bind(b.valide_jusqu_au)
        .bind(motif)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_MOBILITE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage, "piece": code, "etat": b.etat }),
        )
        .await?;
        fin(tx).await
    }

    pub async fn contacts_urgence_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: ContactsUrgenceBody,
    ) -> R<()> {
        if b.contacts.len() > MAX_CONTACTS {
            return Err(invalide("cinq contacts d'urgence au plus"));
        }
        let mut contacts = Vec::with_capacity(b.contacts.len());
        for c in &b.contacts {
            let telephone = requis(&c.telephone, 30, "chaque contact a un numéro de téléphone")?;
            if telephone.chars().filter(char::is_ascii_digit).count() < 4 {
                return Err(invalide("chaque contact a un numéro de téléphone"));
            }
            contacts.push((
                requis(&c.nom, 120, "chaque contact a un nom")?,
                requis(&c.lien, 60, "dites le lien de chaque contact avec l'élève")?,
                telephone,
                facultatif(c.email.as_deref(), 200, "l'adresse est trop longue")?,
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = self.ecrire_mobilite(a, stage).await?;
        exiger_declaree(&mut tx, etab, stage).await?;
        sqlx::query(
            "DELETE FROM ent_stage_contact_urgence WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(stage)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        for (i, (nom, lien, telephone, email)) in contacts.into_iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_stage_contact_urgence (id, etablissement_id, stage_id, ordre, nom, lien, telephone, email)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(stage)
            .bind(i as i16)
            .bind(nom)
            .bind(lien)
            .bind(telephone)
            .bind(email)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        evenement(
            &mut tx,
            etab,
            EV_MOBILITE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// Enregistre le départ. Refusé tant que la convention n'est pas signée ou qu'une pièce exigée manque.
    pub async fn depart_mobilite_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<()> {
        let etab = a.etablissement_id;
        let mut tx = self.ecrire_mobilite(a, stage).await?;
        exiger_declaree(&mut tx, etab, stage).await?;
        let (signee,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_stage_convention
                             WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'signee')",
        )
        .bind(etab)
        .bind(stage)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if !signee {
            return Err(refus(
                RefusMetier::Conflit,
                "départ impossible : la convention n'est pas signée",
            ));
        }
        if !manquants(&mut tx, etab, stage).await?.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "départ impossible : une pièce obligatoire manque",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query(
            "UPDATE ent_stage_mobilite SET depart_le = $3, depart_par = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND stage_id = $2 AND depart_le IS NULL",
        )
        .bind(etab)
        .bind(stage)
        .bind(jour)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_MOBILITE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// Organisme étranger : pays et identifiant national à la place du SIRET. `stages.organismes.gerer`.
    pub async fn organisme_etranger_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        organisme: Uuid,
        b: OrganismeEtrangerBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesOrganismesGerer)
            .await?;
        let pays = pays_etranger(&b.pays)?;
        let type_id = requis(
            &b.identifiant_type,
            60,
            "dites de quel identifiant il s'agit",
        )?;
        let identifiant = requis(&b.identifiant, 60, "indiquez l'identifiant national")?;
        let mut tx = tenant(self.pool(), etab).await?;
        let o: Option<(Option<String>, i32)> = sqlx::query_as(
            "SELECT siret, version FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(organisme)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (siret, version) = o.ok_or_else(introuvable)?;
        if siret.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "cet organisme a un SIRET : il n'est pas étranger",
            ));
        }
        if version != b.version {
            return Err(refus(
                RefusMetier::Conflit,
                "la fiche a changé entre-temps : rechargez-la",
            ));
        }
        sqlx::query(
            "UPDATE ent_entreprise SET type = 'etranger', pays = $3, identifiant_type = $4, identifiant_national = $5,
                    version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(organisme)
        .bind(pays)
        .bind(type_id)
        .bind(identifiant)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.organisme_modifie",
            organisme,
            a.user_id,
            serde_json::json!({ "organisme_id": organisme }),
        )
        .await?;
        fin(tx).await
    }
}
