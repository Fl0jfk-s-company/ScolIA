//! Socle 46, lot DEM5 : le dossier de séance (pièces jointes), le secrétaire, les arrivées et départs, l'amendement
//! et la diffusion du projet de procès-verbal. Les pièces ne sont lues que par le personnel autorisé et les membres ;
//! un membre élève ne reçoit jamais une pièce nominative (R-IVD41).

use ent_auth::Action;
use ent_object::presign::Disposition;
use ent_object::upload::UsageFichier;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::seances_instances::{comptes_des_membres, exiger_etat};
use crate::service::{EntDbError, LienFichier, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Une pièce du dossier : « annoncée » tant que le fichier manque.
#[derive(Debug, Clone, Serialize)]
pub struct PieceSeance {
    pub id: Uuid,
    pub intitule: String,
    pub nominative: bool,
    pub fournie: bool,
    /// Type du fichier déposé ; absent tant que la pièce n'est qu'annoncée.
    pub mime: Option<String>,
}

/// Durée de vie d'un lien de pièce, en secondes.
const LIEN_PIECE_SECS: u64 = 60;
const PIECES_MAX: i64 = 40;

pub(crate) async fn pieces_de_seance(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<Vec<PieceSeance>, EntDbError> {
    let r: Vec<(Uuid, String, bool, bool, Option<String>)> = sqlx::query_as(
        "SELECT id, intitule, nominative, storage_key IS NOT NULL, mime FROM ent_seance_piece
          WHERE etablissement_id = $1 AND seance_id = $2 ORDER BY ajoutee_le, id",
    )
    .bind(etab)
    .bind(seance)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .map(|(id, intitule, nominative, fournie, mime)| PieceSeance {
            id,
            intitule,
            nominative,
            fournie,
            mime,
        })
        .collect())
}

/// Vrai si le compte ne siège dans l'instance, à la date de la séance, qu'en tant qu'élève.
pub(crate) async fn siege_comme_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    seance: Uuid,
) -> Result<bool, EntDbError> {
    let (eleve, autre): (bool, bool) = sqlx::query_as(
        "SELECT COALESCE(bool_or(p.eleve_id IS NOT NULL), false), COALESCE(bool_or(p.eleve_id IS NULL), false)
           FROM ent_seance s
           JOIN ent_mandat m ON m.etablissement_id = s.etablissement_id AND m.instance_id = s.instance_id
                AND m.du <= s.date_seance AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > s.date_seance
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
          WHERE s.etablissement_id = $1 AND s.id = $2
            AND (p.user_id = $3 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3))",
    )
    .bind(etab)
    .bind(seance)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(eleve && !autre)
}

async fn mandat_en_exercice(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    mandat: Uuid,
) -> Result<(), EntDbError> {
    let (ok,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_mandat m JOIN ent_seance s ON s.etablissement_id = m.etablissement_id AND s.instance_id = m.instance_id
          WHERE m.etablissement_id = $1 AND s.id = $2 AND m.id = $3 AND m.du <= s.date_seance AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > s.date_seance)",
    )
    .bind(etab)
    .bind(seance)
    .bind(mandat)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

impl PgEnt {
    /// Ajoute une pièce au dossier. Sans fichier, elle est seulement annoncée : la convocation l'attendra (R-IVD42).
    #[allow(clippy::too_many_arguments)]
    pub async fn seance_piece_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        intitule: &str,
        nominative: bool,
        fichier: Option<(String, Vec<u8>)>,
    ) -> Result<Uuid, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !texte_ligne(intitule, 1, 200) {
            return Err(refus(
                RefusMetier::Invalide,
                "intitulé de la pièce : 1 à 200 caractères, sur une ligne",
            ));
        }
        // Un fichier refusé ne laisse pas derrière lui une pièce annoncée qui bloquerait la convocation.
        if let Some((nom, octets)) = &fichier {
            self.politique_fichiers()
                .valider(UsageFichier::Document, nom, None, octets)
                .map_err(EntDbError::Fichier)?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["preparation", "convoquee"],
            "le dossier de séance ne change plus",
        )
        .await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_seance_piece WHERE etablissement_id = $1 AND seance_id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= PIECES_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "le dossier de séance est plein (40 pièces)",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_seance_piece (id, etablissement_id, seance_id, intitule, nominative, ajoutee_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(seance_id)
            .bind(intitule.trim())
            .bind(nominative)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let Some((nom, octets)) = fichier {
            self.seance_piece_fournir_for_actor(etab, acteur, role, id, &nom, octets)
                .await?;
        }
        Ok(id)
    }

    /// Dépose le fichier d'une pièce annoncée (PDF ou photo, contrôlés à l'entrée). Une pièce déjà fournie ne se remplace pas.
    pub async fn seance_piece_fournir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        piece_id: Uuid,
        nom: &str,
        octets: Vec<u8>,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let valide = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, &octets)
            .map_err(EntDbError::Fichier)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (seance, deja): (Uuid, bool) = sqlx::query_as("SELECT seance_id, storage_key IS NOT NULL FROM ent_seance_piece WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(piece_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        exiger_etat(
            &mut tx,
            etab,
            seance,
            &["preparation", "convoquee"],
            "le dossier de séance ne change plus",
        )
        .await?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "cette pièce a déjà son fichier : retirez-la pour la remplacer",
            ));
        }
        let cle =
            ent_object::ObjectStore::key_for(etab, "instances-seances", piece_id, valide.extension);
        let info = self.objet_put(&cle, &octets).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        sqlx::query("UPDATE ent_seance_piece SET storage_key = $3, mime = $4, taille = $5, sha256 = $6 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(piece_id)
            .bind(&cle)
            .bind(valide.mime)
            .bind(octets.len() as i64)
            .bind(ent_object::sha256_hex(&octets))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn seance_piece_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        piece_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (seance, cle): (Uuid, Option<String>) = sqlx::query_as("SELECT seance_id, storage_key FROM ent_seance_piece WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(piece_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        exiger_etat(
            &mut tx,
            etab,
            seance,
            &["preparation", "convoquee"],
            "le dossier de séance ne change plus",
        )
        .await?;
        sqlx::query("DELETE FROM ent_seance_piece WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(piece_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Le fichier est retiré après coup ; un échec laisse un objet orphelin, sans autre effet.
        if let Some(cle) = cle {
            if self.objet_supprimer(&cle).await.is_ok() {
                if let Ok(mut tx) = TenantTx::begin(self.pool(), etab).await {
                    if crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle)
                        .await
                        .is_ok()
                    {
                        let _ = tx.commit().await;
                    }
                }
            }
        }
        Ok(())
    }

    /// Lien court vers une pièce : le personnel autorisé, ou un membre de l'instance (jamais une pièce nominative pour un
    /// membre élève). Le refus est le même pour une pièce inconnue.
    pub async fn seance_piece_lien_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        piece_id: Uuid,
    ) -> Result<LienFichier, EntDbError> {
        let personnel = self
            .sea_exiger(etab, acteur, role, Action::InstancesLire)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (seance, intitule, nominative, cle, mime, etat): (Uuid, String, bool, Option<String>, Option<String>, String) = sqlx::query_as(
            "SELECT p.seance_id, p.intitule, p.nominative, p.storage_key, p.mime, s.etat FROM ent_seance_piece p
               JOIN ent_seance s ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_id
              WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(piece_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !personnel {
            let (membre,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_seance s
                   JOIN ent_mandat m ON m.etablissement_id = s.etablissement_id AND m.instance_id = s.instance_id
                        AND m.du <= s.date_seance AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > s.date_seance
                   JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
                  WHERE s.etablissement_id = $1 AND s.id = $2
                    AND (p.user_id = $3 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3)))",
            )
            .bind(etab)
            .bind(seance)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !membre
                || !["convoquee", "ouverte", "close"].contains(&etat.as_str())
                || (nominative && siege_comme_eleve(&mut tx, etab, acteur, seance).await?)
            {
                return Err(introuvable());
            }
        }
        let (Some(cle), Some(mime)) = (cle, mime) else {
            return Err(introuvable());
        };
        let ext = cle.rsplit_once('.').map_or("bin", |(_, e)| e).to_string();
        let nom: String = intitule
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .take(60)
            .collect();
        self.emettre_lien_application_borne(
            &cle,
            acteur,
            etab,
            Disposition::Attachment,
            &format!("{nom}.{ext}"),
            &mime,
            LIEN_PIECE_SECS,
        )
    }

    /// Désigne le secrétaire de séance parmi les membres (IVD-274) ; `None` retire la désignation.
    pub async fn seance_secretaire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        mandat_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["preparation", "convoquee", "ouverte", "close"],
            "cette séance est annulée",
        )
        .await?;
        if let Some(m) = mandat_id {
            mandat_en_exercice(&mut tx, etab, s.id, m).await?;
        }
        let n = sqlx::query("UPDATE ent_seance SET secretaire_mandat_id = $3 WHERE etablissement_id = $1 AND id = $2 AND pv_etat <> 'approuve'")
            .bind(etab)
            .bind(seance_id)
            .bind(mandat_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "le procès-verbal est approuvé : le secrétaire ne change plus",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Arrivée ou départ d'un membre pendant la séance (IVD-186) : le quorum et les voix suivent.
    pub async fn seance_mouvement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        mandat_id: Uuid,
        depart: bool,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["ouverte"],
            "les arrivées et départs se notent en séance ouverte",
        )
        .await?;
        mandat_en_exercice(&mut tx, etab, seance_id, mandat_id).await?;
        if depart {
            let n = sqlx::query("UPDATE ent_seance_presence SET parti_a = now(), saisi_par = $4, saisi_le = now() WHERE etablissement_id = $1 AND seance_id = $2 AND mandat_id = $3 AND statut = 'present' AND parti_a IS NULL")
                .bind(etab)
                .bind(seance_id)
                .bind(mandat_id)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(refus(
                    RefusMetier::Conflit,
                    "ce membre n'est pas noté présent",
                ));
            }
        } else {
            let n = sqlx::query(
                "INSERT INTO ent_seance_presence (etablissement_id, seance_id, mandat_id, statut, saisi_par, arrive_a) VALUES ($1,$2,$3,'present',$4,now())
                 ON CONFLICT (seance_id, mandat_id) DO UPDATE SET statut = 'present', represente_par = NULL, arrive_a = now(), parti_a = NULL, saisi_par = EXCLUDED.saisi_par, saisi_le = now()
                  WHERE ent_seance_presence.statut <> 'present' OR ent_seance_presence.parti_a IS NOT NULL",
            )
            .bind(etab)
            .bind(seance_id)
            .bind(mandat_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(refus(RefusMetier::Conflit, "ce membre est déjà présent"));
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Amende en séance le projet de délibération avant le vote (IVD-191) ; le texte d'origine est gardé.
    pub async fn seance_point_amender_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        point_id: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let t = texte.trim();
        if t.is_empty() || t.chars().count() > 20_000 {
            return Err(refus(
                RefusMetier::Invalide,
                "texte amendé : 1 à 20 000 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (seance, nature, vote): (Uuid, String, bool) = sqlx::query_as(
            "SELECT p.seance_id, p.nature, EXISTS (SELECT 1 FROM ent_vote v WHERE v.etablissement_id = p.etablissement_id AND v.point_id = p.id)
               FROM ent_seance_point p WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(point_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        exiger_etat(
            &mut tx,
            etab,
            seance,
            &["ouverte"],
            "on n'amende qu'en séance ouverte",
        )
        .await?;
        if nature != "vote" || vote {
            return Err(refus(
                RefusMetier::Conflit,
                "seul un projet pas encore voté s'amende",
            ));
        }
        let (scrutin,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_seance_scrutin WHERE etablissement_id = $1 AND point_id = $2 AND etat = 'ouvert')")
            .bind(etab)
            .bind(point_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if scrutin {
            return Err(refus(
                RefusMetier::Conflit,
                "un vote sur tablette est ouvert pour ce point",
            ));
        }
        sqlx::query(
            "UPDATE ent_seance_point SET texte_amende = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(point_id)
        .bind(t)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Diffuse le projet de procès-verbal aux membres (IVD-195) : avant cela, ils ne le voient pas. Rend le nombre prévenus.
    pub async fn seance_pv_diffuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<u32, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["close"],
            "la séance n'est pas close",
        )
        .await?;
        let (pret,): (bool,) = sqlx::query_as("SELECT pv_etat = 'projet' AND pv_texte IS NOT NULL AND pv_diffuse_le IS NULL FROM ent_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(seance_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !pret {
            return Err(refus(
                RefusMetier::Conflit,
                "enregistrez d'abord le projet ; il ne se diffuse qu'une fois",
            ));
        }
        sqlx::query(
            "UPDATE ent_seance SET pv_diffuse_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ids = comptes_des_membres(&mut tx, etab, &s).await?;
        let corps = format!("Projet de procès-verbal de la séance du {} : il est dans « Mes instances » et sera approuvé à la prochaine séance.", s.date_seance.format("%d/%m/%Y"));
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "instances.pv_projet",
                titre: "Projet de procès-verbal à relire",
                corps: &corps,
                eleve_id: None,
                objet_id: seance_id,
                cle: format!("instances.pv_projet:{seance_id}"),
            },
            &ids,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u32)
    }
}
