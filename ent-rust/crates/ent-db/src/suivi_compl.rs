//! Socle 36, compléments de la protection, des préoccupations, des liaisons et de la conservation
//! (`docs/socles/36_SUIVI_SOCIAL.md` §10, §14, §30 ; migrations 8640 et 8642).
//!
//! * Pièces et accusés d'une IP déposés depuis l'écran (SOC-133, SOC-137) ; modèles départementaux (SOC-105) ;
//!   exemplaire PDF filigrané au nom du lecteur (SOC-136, SOC-145).
//! * Mesure de protection connue (SOC-309, SOC-310, R-SOC36) : le secrétariat ne voit que la personne à joindre, sans motif.
//! * Captures jointes à une préoccupation par son émetteur (SOC-302), lues par le seul destinataire.
//! * Billet de sortie neutre d'un rendez-vous (SOC-155, R-SOC7) : l'appel affiche « sortie autorisée ».
//! * Notes héritées du psychologue (SOC-182, SOC-183) ; réquisitions, périmètre de fuite, lecture massive (SOC-244 à 246).
//!
//! Chaque lecture et chaque geste laissent une trace dans `ent_sui_acces`, dans la même transaction (R-SOC17).

use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::suivi_so3::Voie;
use crate::tenant_tx::TenantTx;
use crate::upload::{ErreurFichier, TypeFichier, UsageFichier};
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_object::ObjectStore;
use uuid::Uuid;

const TEXTE_MODELE_MAX: usize = 20_000;
/// Au-delà de ce nombre de dossiers distincts lus en une heure, la cellule est prévenue (S-2727).
pub const SEUIL_LECTURE_MASSIVE: i64 = 20;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn texte_borne(v: &str, max: usize, quoi: &'static str) -> Result<String, EntDbError> {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > max {
        return Err(refus(quoi));
    }
    Ok(v.to_string())
}

/// Un fichier à remettre au navigateur.
pub struct FichierSuivi {
    pub nom: String,
    pub mime: String,
    pub contenu: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct ModeleIp {
    pub id: Uuid,
    pub nature: String,
    pub numero: i32,
    pub libelle: String,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct MesureConnue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_code: String,
    pub contact_nom: String,
    pub contact_telephone: Option<String>,
    pub contact_courriel: Option<String>,
    pub depuis: NaiveDate,
    pub fin_le: Option<NaiveDate>,
}

/// Ce que voit le secrétariat : qui joindre, et rien d'autre.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct ContactAse {
    pub contact_nom: String,
    pub contact_telephone: Option<String>,
    pub contact_courriel: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct MesureSaisie {
    pub eleve_id: Uuid,
    pub type_code: String,
    pub contact_nom: String,
    pub contact_telephone: Option<String>,
    pub contact_courriel: Option<String>,
    pub depuis: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct ResponsableAcces {
    pub user_id: Uuid,
    pub nom: String,
    pub acces_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct NoteHeritee {
    pub source: String,
    pub source_id: Uuid,
    pub eleve_id: Uuid,
    pub jour: Option<NaiveDate>,
    /// Déchiffrée pour le seul psychologue.
    pub note: String,
    pub conservee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct Requisition {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub reference: String,
    pub autorite: String,
    pub recue_le: NaiveDate,
    pub repondue_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct LignePerimetre {
    pub cercle: String,
    pub categorie: String,
    pub acces: i64,
    pub objets: i64,
}

/// Périmètre d'un compte compromis (SOC-245) : ce qu'il a consulté sur la période, sans contenu.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PerimetreFuite {
    pub lignes: Vec<LignePerimetre>,
    pub eleves: Vec<Uuid>,
}

impl PgEnt {
    // ─────────────────────────── Fichiers ───────────────────────────

    /// Contrôle (antivirus, type, PDF désarmé, JPEG nettoyé), écrit l'objet et l'enregistre dans la transaction.
    async fn suivi_deposer_fichier(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        prefixe: &str,
        nom: &str,
        octets: Vec<u8>,
    ) -> Result<Uuid, EntDbError> {
        let v = match self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, &octets)
        {
            Ok(v) => v,
            Err(ErreurFichier::Infecte(_)) => {
                return Err(refus("fichier refusé par le contrôle antivirus"))
            }
            Err(e) => return Err(EntDbError::Fichier(e)),
        };
        if !matches!(
            v.type_fichier,
            TypeFichier::Pdf | TypeFichier::Png | TypeFichier::Jpeg
        ) {
            return Err(refus("PDF, PNG ou JPEG seulement"));
        }
        let contenu = match v.type_fichier {
            TypeFichier::Pdf => {
                ent_pdf::piece::desarmer_pdf(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?
                    .octets
            }
            TypeFichier::Jpeg => {
                ent_pdf::piece::jpeg_nettoye(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?
                    .octets
            }
            _ => octets,
        };
        let cle = ObjectStore::key_for(etab, prefixe, Uuid::new_v4(), v.type_fichier.extension());
        let info = self.objet_put(&cle, &contenu).await?;
        crate::objets::enregistrer_objet(&mut **tx, etab, &info, Some(v.mime)).await?;
        sqlx::query_scalar(
            "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
        )
        .bind(etab)
        .bind(&cle)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)
    }

    async fn suivi_lire_fichier(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        objet: Uuid,
        base: &str,
    ) -> Result<FichierSuivi, EntDbError> {
        let r: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT cle_objet, mime FROM ent_objet WHERE etablissement_id = $1 AND id = $2 AND supprime_le IS NULL")
                .bind(etab)
                .bind(objet)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
        let (cle, mime) = r.ok_or_else(introuvable)?;
        let extension = cle.rsplit('.').next().unwrap_or("bin").to_string();
        Ok(FichierSuivi {
            nom: format!("{base}.{extension}"),
            mime: mime.unwrap_or_else(|| "application/octet-stream".to_string()),
            contenu: self.objet_get(&cle).await?,
        })
    }

    // ─────────────────────────── IP : pièces, accusé, exemplaire ───────────────────────────

    /// Joint une pièce déposée depuis l'écran (SOC-133).
    pub async fn ip_piece_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        nom: &str,
        octets: Vec<u8>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Contrôle d'accès avant d'écrire quoi que ce soit au coffre.
        let (_, etat, _, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, false)
            .await?;
        if etat == "close" {
            return Err(conflit("dossier clos"));
        }
        let objet = self
            .suivi_deposer_fichier(&mut tx, etab, "sui_ip_piece", nom, octets)
            .await?;
        tx.commit().await.map_err(db)?;
        self.ip_piece_ajouter(etab, acteur, role, dossier, objet)
            .await
    }

    /// Dépose l'accusé de réception d'une transmission depuis l'écran (SOC-137).
    pub async fn ip_accuse_fichier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        transmission: Uuid,
        nom: &str,
        octets: Vec<u8>,
    ) -> Result<(), EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpTransmettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dossier: Uuid = sqlx::query_scalar(
            "SELECT dossier_id FROM ent_ip_transmission WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(transmission)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (_, _, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, false)
            .await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        let objet = self
            .suivi_deposer_fichier(&mut tx, etab, "sui_ip_accuse", nom, octets)
            .await?;
        tx.commit().await.map_err(db)?;
        self.ip_accuse_deposer(etab, acteur, role, transmission, objet)
            .await
    }

    /// Une pièce d'un dossier : réservée à la cellule (les pièces font partie des suites, R-SOC12).
    pub async fn ip_piece_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        objet: Uuid,
    ) -> Result<FichierSuivi, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, _, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, false)
            .await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ip_piece WHERE etablissement_id = $1 AND dossier_id = $2 AND objet_id = $3)")
            .bind(etab)
            .bind(dossier)
            .bind(objet)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let f = self
            .suivi_lire_fichier(&mut tx, etab, objet, "piece")
            .await?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_piece_lecture",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }

    /// Exemplaire PDF de la dernière version (SOC-136, SOC-145), marqué au nom de qui le produit. Cellule seulement ;
    /// ScolIA ne l'envoie nulle part.
    pub async fn ip_exemplaire_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<FichierSuivi, EntDbError> {
        let versions = self.ip_versions_lire(etab, acteur, role, dossier).await?;
        let v = versions.last().ok_or_else(|| refus("aucune version"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, _, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, false)
            .await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        let nom: String = sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let titre = if nature == "ip" {
            "Information préoccupante"
        } else {
            "Signalement au procureur de la République"
        };
        let marque = format!(
            "CONFIDENTIEL — exemplaire de {nom}, produit le {} — ne pas reproduire",
            jour.format("%d/%m/%Y")
        );
        let mut lignes = vec![
            titre.to_string(),
            marque.clone(),
            format!(
                "Version {}{}",
                v.numero,
                if v.validee {
                    ", validée"
                } else {
                    ", NON VALIDÉE : projet"
                }
            ),
            format!("Empreinte : {}", v.empreinte),
            "---".to_string(),
        ];
        lignes.extend(v.texte.lines().map(str::to_string));
        let meta = ent_pdf::Meta {
            titre: titre.to_string(),
            auteur: "ScolIA".into(),
            creation: None,
        };
        let contenu = ent_pdf::rendre_lignes(meta, &marque, &lignes);
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_impression",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(FichierSuivi {
            nom: format!("exemplaire-v{}.pdf", v.numero),
            mime: "application/pdf".into(),
            contenu,
        })
    }

    // ─────────────────────────── Modèles d'IP ───────────────────────────

    /// Charge une nouvelle version du modèle du département (SOC-105). Les IP déjà rédigées ne changent pas.
    pub async fn ip_modele_charger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: &str,
        libelle: &str,
        texte: &str,
    ) -> Result<i32, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        if !crate::suivi_so2::NATURES.contains(&nature) {
            return Err(refus("démarche inconnue (ip ou signalement)"));
        }
        let libelle = texte_borne(libelle, 200, "intitulé du modèle vide ou trop long")?;
        let texte = texte_borne(texte, TEXTE_MODELE_MAX, "modèle vide ou trop long")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let numero: i32 = sqlx::query_scalar("SELECT COALESCE(max(numero), 0) + 1 FROM ent_ip_modele WHERE etablissement_id = $1 AND nature = $2")
            .bind(etab)
            .bind(nature)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_ip_modele (id, etablissement_id, nature, numero, libelle, texte, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(nature)
            .bind(numero)
            .bind(libelle)
            .bind(texte)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(numero)
    }

    /// Modèle en vigueur d'une démarche, pour qui rédige ou paramètre.
    pub async fn ip_modele_courant(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: &str,
    ) -> Result<Option<ModeleIp>, EntDbError> {
        let droit = if nature == "signalement" {
            Action::SuiviSignalementRediger
        } else {
            Action::SuiviIpRediger
        };
        if !self
            .a_action_etablissement(etab, acteur, role, droit)
            .await?
            && !self
                .a_action_etablissement(etab, acteur, role, Action::SuiviParametrer)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let m = sqlx::query_as::<_, ModeleIp>(
            "SELECT id, nature, numero, libelle, texte, cree_le FROM ent_ip_modele WHERE etablissement_id = $1 AND nature = $2 \
              ORDER BY numero DESC LIMIT 1",
        )
        .bind(etab)
        .bind(nature)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(m)
    }

    // ─────────────────────────── Mesure de protection connue ───────────────────────────

    /// Membre de la cellule, droit de lecture des IP, et pas un proche de l'élève.
    async fn mesure_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<TenantTx<'_>, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        if !Self::ip_position(&mut tx, etab, acteur, jour).await?.membre {
            return Err(EntDbError::Forbidden);
        }
        if let Some(e) = eleve {
            if Self::eleves_proches(&mut tx, etab, acteur)
                .await?
                .contains(&e)
            {
                return Err(introuvable());
            }
        }
        Ok(tx)
    }

    pub async fn mesure_connue_saisir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: &MesureSaisie,
    ) -> Result<Uuid, EntDbError> {
        if !["placement", "mesure_educative"].contains(&s.type_code.as_str()) {
            return Err(refus("type de mesure inconnu"));
        }
        let nom = texte_borne(&s.contact_nom, 200, "indiquer la personne à joindre")?;
        let option = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let (tel, mel) = (option(&s.contact_telephone), option(&s.contact_courriel));
        if tel.is_none() && mel.is_none() {
            return Err(refus("indiquer un téléphone ou un courriel"));
        }
        let mut tx = self
            .mesure_ouvrir(etab, acteur, role, Some(s.eleve_id))
            .await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_mesure_connue (id, etablissement_id, eleve_id, type_code, contact_nom, contact_telephone, contact_courriel, depuis, saisi_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.eleve_id)
        .bind(&s.type_code)
        .bind(nom)
        .bind(tel)
        .bind(mel)
        .bind(s.depuis)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
            _ => db(e),
        })?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "mesure_saisie",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn mesure_connue_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mesure: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.mesure_ouvrir(etab, acteur, role, None).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let r = sqlx::query("UPDATE ent_sui_mesure_connue SET fin_le = $3 WHERE etablissement_id = $1 AND id = $2 AND fin_le IS NULL AND NOT (eleve_id = ANY ($4))")
            .bind(etab)
            .bind(mesure)
            .bind(jour)
            .bind(&proches)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "mesure_fin",
            Some(mesure),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les mesures en cours, pour la cellule.
    pub async fn mesures_connues(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MesureConnue>, EntDbError> {
        let mut tx = self.mesure_ouvrir(etab, acteur, role, None).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let v = sqlx::query_as::<_, MesureConnue>(
            "SELECT id, eleve_id, type_code, contact_nom, contact_telephone, contact_courriel, depuis, fin_le FROM ent_sui_mesure_connue \
              WHERE etablissement_id = $1 AND fin_le IS NULL AND NOT (eleve_id = ANY ($2)) ORDER BY depuis DESC, id",
        )
        .bind(etab)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "mesure_liste",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Au secrétariat : la personne à joindre pour cet élève, sans motif ni type de mesure (SOC-310).
    pub async fn contacts_ase(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<ContactAse>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::DossierLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if Self::eleves_proches(&mut tx, etab, acteur)
            .await?
            .contains(&eleve)
        {
            return Ok(Vec::new());
        }
        let v = sqlx::query_as::<_, ContactAse>(
            "SELECT contact_nom, contact_telephone, contact_courriel FROM ent_sui_mesure_connue \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND fin_le IS NULL ORDER BY depuis DESC, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !v.is_empty() {
            Self::suivi_tracer(
                &mut tx,
                etab,
                acteur,
                role,
                "protection",
                "contact_ase",
                Some(eleve),
                None,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ─────────────────────────── Captures jointes à une préoccupation ───────────────────────────

    /// L'émetteur joint une capture à sa propre préoccupation (SOC-302), tant qu'elle n'est pas prise en charge.
    pub async fn preoccupation_capture_joindre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
        nom: &str,
        octets: Vec<u8>,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::SuiviPreoccupationSignaler)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouverte: Option<bool> = sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM ent_sui_preoccupation_prise t WHERE t.etablissement_id = p.etablissement_id AND t.preoccupation_id = p.id) \
               FROM ent_sui_preoccupation p WHERE p.etablissement_id = $1 AND p.id = $2 AND p.emetteur_user_id = $3",
        )
        .bind(etab)
        .bind(pre)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !ouverte.ok_or_else(introuvable)? {
            return Err(conflit(
                "la préoccupation est déjà prise en charge : remettre la pièce au destinataire",
            ));
        }
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sui_preoccupation_piece WHERE etablissement_id = $1 AND preoccupation_id = $2")
            .bind(etab)
            .bind(pre)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja >= 5 {
            return Err(refus("cinq captures au plus"));
        }
        let objet = self
            .suivi_deposer_fichier(&mut tx, etab, "sui_preoccupation", nom, octets)
            .await?;
        sqlx::query("INSERT INTO ent_sui_preoccupation_piece (id, etablissement_id, preoccupation_id, objet_id, ajoutee_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(pre)
            .bind(objet)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_piece",
            Some(pre),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Identifiants des captures, pour le seul destinataire.
    pub async fn preoccupation_captures(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (voie, ..) = self.pre_voie(&mut tx, etab, acteur, role, pre).await?;
        if !matches!(voie, Voie::Destinataire { .. }) {
            return Err(EntDbError::Forbidden);
        }
        let v: Vec<Uuid> = sqlx::query_scalar(
            "SELECT objet_id FROM ent_sui_preoccupation_piece WHERE etablissement_id = $1 AND preoccupation_id = $2 ORDER BY le, id",
        )
        .bind(etab)
        .bind(pre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn preoccupation_capture_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
        objet: Uuid,
    ) -> Result<FichierSuivi, EntDbError> {
        if !self
            .preoccupation_captures(etab, acteur, role, pre)
            .await?
            .contains(&objet)
        {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self
            .suivi_lire_fichier(&mut tx, etab, objet, "capture")
            .await?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_piece_lecture",
            Some(pre),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }

    // ─────────────────────────── Billet de sortie neutre ───────────────────────────

    /// Émet le billet de sortie d'un de ses rendez-vous confirmés (SOC-155) : l'appel affiche « sortie autorisée », sans
    /// motif, sans lieu, sans auteur. Rejouable : un seul billet par rendez-vous.
    pub async fn rdv_billet_sortie(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        rdv: Uuid,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::SuiviRdvGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT eleve_id, (debut AT TIME ZONE {f})::date, (debut AT TIME ZONE {f})::time, (fin AT TIME ZONE {f})::time \
               FROM ent_sui_rdv WHERE etablissement_id = $1 AND id = $2 AND professionnel_user_id = $3 AND etat = 'confirme'",
            f = crate::sante_s2::FUSEAU
        );
        let r: Option<(Uuid, NaiveDate, chrono::NaiveTime, chrono::NaiveTime)> =
            sqlx::query_as(&sql)
                .bind(etab)
                .bind(rdv)
                .bind(acteur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (eleve, jour, debut, fin) =
            r.ok_or_else(|| refus("le rendez-vous doit être confirmé par l'élève"))?;
        if jour < self.aujourdhui_etablissement_conn(&mut tx, etab).await? {
            return Err(refus("ce rendez-vous est passé"));
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_asd_situation (id, etablissement_id, eleve_id, nature, debut_jour, debut_heure, fin_jour, fin_heure, \
                                            source, lieu_code, origine_ref_type, origine_ref_id, canal) \
             VALUES ($1,$2,$3,'localisation',$4,$5,$4,$6,'socle','autre_activite','socle_suivi_sortie',$7,'systeme') \
             ON CONFLICT (etablissement_id, origine_ref_type, origine_ref_id) WHERE origine_ref_id IS NOT NULL DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .bind(debut)
        .bind(fin)
        .bind(rdv)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 1 {
            sqlx::query("INSERT INTO ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres) VALUES ($1,$2,$3,NULL,'active')")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            Self::suivi_tracer(
                &mut tx,
                etab,
                acteur,
                role,
                "psy",
                "billet_sortie",
                Some(rdv),
                None,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ─────────────────────────── Accès d'un parent, ouvert par l'élève majeur ───────────────────────────

    /// Les responsables de l'élève qui décide seul, avec l'accès qu'il leur a ouvert le cas échéant (SOC-251).
    pub async fn acces_majeur_responsables(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ResponsableAcces>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviAccesMajeurGerer)
            .await?;
        let eleve = Self::dem_eleve_du_compte(&mut tx, etab, acteur).await?;
        let seul: bool = sqlx::query_scalar("SELECT ent_eleve_decide_seul($1, $2)")
            .bind(etab)
            .bind(eleve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !seul {
            return Err(refus("réservé à l'élève qui décide seul"));
        }
        let v = sqlx::query_as::<_, ResponsableAcces>(
            "SELECT DISTINCT u.id AS user_id, u.display_name AS nom, a.id AS acces_id \
               FROM ent_eleve_lien_famille l JOIN ent_user u ON u.id = l.user_id \
               LEFT JOIN ent_sui_acces_majeur a ON a.etablissement_id = l.etablissement_id AND a.eleve_id = l.eleve_id \
                    AND a.titulaire_user_id = l.user_id AND a.revoque_le IS NULL \
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 ORDER BY 2, 1",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ─────────────────────────── Notes héritées (041, 051) ───────────────────────────

    /// Notes cliniques restées dans la base principale, lisibles du seul psychologue membre du cercle (SOC-182).
    pub async fn heritage_notes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<NoteHeritee>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        if !Self::fs_membre(&mut tx, etab, acteur, "psy").await? {
            return Err(EntDbError::Forbidden);
        }
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let lignes = sqlx::query_as::<_, NoteHeritee>(
            "SELECT s.source, s.source_id, s.eleve_id, s.jour, s.note, \
                    (SELECT max(d.le) FROM ent_sui_heritage_decision d WHERE d.etablissement_id = $1 AND d.source_id = s.source_id) AS conservee_le \
               FROM (SELECT 'dossier'::text AS source, id AS source_id, eleve_id, NULL::date AS jour, note_confidentielle AS note \
                       FROM ent_psy_dossier WHERE etablissement_id = $1 AND note_confidentielle <> '' \
                     UNION ALL SELECT 'entretien', id, eleve_id, jour, note_confidentielle \
                       FROM ent_psy_entretien WHERE etablissement_id = $1 AND note_confidentielle <> '') s \
              WHERE NOT (s.eleve_id = ANY ($2)) ORDER BY s.eleve_id, s.jour NULLS FIRST, s.source_id",
        )
        .bind(etab)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut v = Vec::with_capacity(lignes.len());
        for mut l in lignes {
            let table = if l.source == "dossier" {
                "ent_psy_dossier"
            } else {
                "ent_psy_entretien"
            };
            l.note = champs.ouvrir(table, "note_confidentielle", l.source_id, &l.note)?;
            if l.note.is_empty() {
                continue;
            }
            v.push(l);
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "psy",
            "heritage_lecture",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Décide du sort d'une note héritée (SOC-183) : la conserver jusqu'au cabinet, ou la détruire (procès-verbal sans contenu).
    pub async fn heritage_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        source: &str,
        source_id: Uuid,
        detruire: bool,
    ) -> Result<(), EntDbError> {
        let (lire, vider) = match source {
            "dossier" => (
                "SELECT eleve_id FROM ent_psy_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
                "UPDATE ent_psy_dossier SET note_confidentielle = '' WHERE etablissement_id = $1 AND id = $2",
            ),
            "entretien" => (
                "SELECT eleve_id FROM ent_psy_entretien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
                "UPDATE ent_psy_entretien SET note_confidentielle = '' WHERE etablissement_id = $1 AND id = $2",
            ),
            _ => return Err(refus("source inconnue")),
        };
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        if !Self::fs_membre(&mut tx, etab, acteur, "psy").await? {
            return Err(EntDbError::Forbidden);
        }
        let eleve: Uuid = sqlx::query_scalar(lire)
            .bind(etab)
            .bind(source_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if Self::eleves_proches(&mut tx, etab, acteur)
            .await?
            .contains(&eleve)
        {
            return Err(introuvable());
        }
        if detruire {
            sqlx::query("SELECT set_config('ent.sui_destruction', 'on', true)")
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query(vider)
                .bind(etab)
                .bind(source_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            if source == "dossier" {
                sqlx::query("UPDATE ent_psy_dossier_instantane SET note_confidentielle = '' WHERE etablissement_id = $1 AND dossier_id = $2 AND note_confidentielle <> ''")
                    .bind(etab)
                    .bind(source_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        sqlx::query("INSERT INTO ent_sui_heritage_decision (id, etablissement_id, eleve_id, source, source_id, decision, par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(source)
            .bind(source_id)
            .bind(if detruire { "detruite" } else { "conservee" })
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "psy",
            "heritage_traite",
            Some(source_id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ─────────────────────────── Réquisitions, fuite, lecture massive ───────────────────────────

    async fn requisition_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<TenantTx<'_>, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        if !Self::ip_position(&mut tx, etab, acteur, jour)
            .await?
            .decideur
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(tx)
    }

    /// Inscrit une réquisition judiciaire reçue (SOC-244) : référence, autorité, date ; aucun contenu.
    pub async fn requisition_inscrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        reference: &str,
        autorite: &str,
        recue_le: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let reference = texte_borne(reference, 100, "référence vide ou trop longue")?;
        let autorite = texte_borne(autorite, 200, "autorité vide ou trop longue")?;
        let mut tx = self.requisition_ouvrir(etab, acteur, role).await?;
        if recue_le > self.aujourdhui_etablissement_conn(&mut tx, etab).await? {
            return Err(refus("date de réception dans le futur"));
        }
        if Self::eleves_proches(&mut tx, etab, acteur)
            .await?
            .contains(&eleve)
        {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_requisition (id, etablissement_id, eleve_id, reference, autorite, recue_le, saisie_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(reference)
            .bind(autorite)
            .bind(recue_le)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "requisition",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Consigne la réponse (une fois), sous session passkey.
    pub async fn requisition_repondre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        requisition: Uuid,
        moyen: &str,
        session: Uuid,
        passkey: bool,
    ) -> Result<(), EntDbError> {
        if !passkey {
            return Err(refus(
                "la réponse à une réquisition exige une session ouverte avec une passkey",
            ));
        }
        if !["courrier", "main_propre", "courriel_securise"].contains(&moyen) {
            return Err(refus("moyen inconnu"));
        }
        let mut tx = self.requisition_ouvrir(etab, acteur, role).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        sqlx::query("INSERT INTO ent_sui_requisition_reponse (id, etablissement_id, requisition_id, repondue_le, moyen, preuve_session_id, par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(requisition)
            .bind(jour)
            .bind(moyen)
            .bind(session)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("réponse déjà consignée"),
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
                _ => db(e),
            })?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "requisition_reponse",
            Some(requisition),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn requisitions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Requisition>, EntDbError> {
        let mut tx = self.requisition_ouvrir(etab, acteur, role).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let v = sqlx::query_as::<_, Requisition>(
            "SELECT r.id, r.eleve_id, r.reference, r.autorite, r.recue_le, x.repondue_le FROM ent_sui_requisition r \
               LEFT JOIN ent_sui_requisition_reponse x ON x.etablissement_id = r.etablissement_id AND x.requisition_id = r.id \
              WHERE r.etablissement_id = $1 AND NOT (r.eleve_id = ANY ($2)) ORDER BY r.recue_le DESC, r.id",
        )
        .bind(etab)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "requisition_liste",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Périmètre d'une fuite (SOC-245) : ce qu'un compte a consulté entre deux dates, sans contenu.
    pub async fn fuite_perimetre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        compte: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<PerimetreFuite, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviJournalLire)
            .await?;
        if au < du {
            return Err(refus("période invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query_as::<_, LignePerimetre>(
            "SELECT cercle, categorie, count(*) AS acces, count(DISTINCT objet_id) AS objets FROM ent_sui_acces \
              WHERE etablissement_id = $1 AND acteur_user_id = $2 AND ent_aujourdhui_etab($1, le) BETWEEN $3 AND $4 \
              GROUP BY cercle, categorie ORDER BY cercle, categorie",
        )
        .bind(etab)
        .bind(compte)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Tout objet du suivi rattaché à un élève, et l'élève lui-même quand il est l'objet de la trace. Jamais un proche de l'acteur.
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT o.eleve_id FROM ent_sui_acces j JOIN ( \
                 SELECT etablissement_id, id, eleve_id FROM ent_ip_dossier \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_preoccupation \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_demande \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_rdv \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_mesure_connue \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_requisition \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_social_entretien \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_sui_accompagnement \
                 UNION ALL SELECT etablissement_id, id, eleve_id FROM ent_fs_aide_nature \
                 UNION ALL SELECT etablissement_id, id, id FROM ent_eleve) o \
               ON o.etablissement_id = j.etablissement_id AND o.id = j.objet_id \
              WHERE j.etablissement_id = $1 AND j.acteur_user_id = $2 AND ent_aujourdhui_etab($1, j.le) BETWEEN $3 AND $4 \
                AND NOT (o.eleve_id = ANY ($5))",
        )
        .bind(etab)
        .bind(compte)
        .bind(du)
        .bind(au)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "fuite_evaluee",
            Some(compte),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PerimetreFuite { lignes, eleves })
    }

    /// Passage du worker (SOC-246) : un avis par compte et par heure quand il a ouvert trop de dossiers.
    pub async fn suivi_alerter_lectures_massives(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lecteurs: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT acteur_user_id FROM ent_sui_acces WHERE etablissement_id = $1 AND le > now() - interval '1 hour' \
                AND categorie LIKE '%lecture%' AND objet_id IS NOT NULL GROUP BY acteur_user_id HAVING count(DISTINCT objet_id) >= $2",
        )
        .bind(etab)
        .bind(SEUIL_LECTURE_MASSIVE)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut envoyes = 0;
        for (lecteur,) in lecteurs {
            let comptes: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT pe.user_id FROM ent_sui_cercle_membre m \
                   JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id \
                   JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id \
                  WHERE m.etablissement_id = $1 AND m.cercle = 'protection' AND m.au IS NULL AND pe.user_id IS NOT NULL AND pe.user_id <> $2",
            )
            .bind(etab)
            .bind(lecteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let avis = Avis {
                etablissement_id: etab,
                kind: "suivi.lecture_massive",
                titre: "Consultations inhabituelles à vérifier",
                corps: "Ouvrez ScolIA et consultez le journal des accès du suivi.",
                eleve_id: None,
                objet_id: lecteur,
                cle: format!(
                    "suivi:massive:{lecteur}:{}",
                    Utc::now().format("%Y-%m-%dT%H")
                ),
            };
            envoyes += notifier_comptes(&mut tx, &avis, &comptes).await? as u64;
        }
        tx.commit().await.map_err(db)?;
        Ok(envoyes)
    }

    /// Tous les établissements où le journal du suivi a bougé dans l'heure.
    pub async fn suivi_lectures_massives_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("suivi_lecture_massive"),
            "SELECT DISTINCT etablissement_id FROM ent_sui_acces WHERE le > now() - interval '1 hour'",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.suivi_alerter_lectures_massives(etab).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(etablissement = %etab, erreur = %e, "alerte de lecture massive en échec")
                }
            }
        }
        Ok(total)
    }
}
