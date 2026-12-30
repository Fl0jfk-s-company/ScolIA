//! Socle 17, lot AN5 : images des publications et droit à l'image (§13).
//!
//! * Fichier contrôlé par la politique commune (JPEG, PNG, WebP ; **SVG refusé**), réécrit **sans métadonnées**.
//! * L'auteur déclare les élèves reconnaissables (ou atteste « aucune personne »). Aucune reconnaissance faciale.
//! * **L'accord est demandé au socle 18 à chaque affichage** (R-PB4) : une image n'est servie que si **tous** les
//!   élèves déclarés sont `autorise` pour l'usage de l'audience (`fil_classe` ou `fil_etablissement`). Un retrait
//!   d'accord la masque donc dès sa validation, sans tâche ni événement à consommer (R-PB26).
//! * Servie par la seule route authentifiée, aux destinataires et à qui voit la publication côté auteur.
//! * **Signalement** : « je suis dessus / mon enfant y est » par une famille ou un élève destinataire masque
//!   immédiatement (ANN-189) ; la direction examine.
use std::collections::HashMap;

use ent_auth::Role;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::accords::{DemandeVerification, Sujet, Verdict};
use crate::publications::{charger, introuvable, CONDITION_LIEN};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::upload::UsageFichier;

pub const IMAGES_MAX_PAR_PUBLICATION: i64 = 10;
const OBJET_IMAGE: &str = "droit_image";
const OBJET_PRODUCTIONS: &str = "publication_productions";

#[derive(Debug, Clone)]
pub struct AjoutImage {
    pub content_type: String,
    pub octets: Vec<u8>,
    pub texte_alternatif: String,
    /// Attestation « aucune personne reconnaissable » (exclusive de `eleves`).
    pub aucune_personne: bool,
    pub eleves: Vec<Uuid>,
}

/// `etat` : `visible` | `accord_manquant` | `masquee`. Jamais le nom de l'élève ni le motif d'un refus.
#[derive(Debug, Clone, Serialize)]
pub struct ImagePublication {
    pub id: Uuid,
    pub texte_alternatif: String,
    pub etat: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignalementImage {
    pub motif_code: String,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SignalementOuvert {
    pub id: Uuid,
    pub publication_id: Uuid,
    pub image_id: Uuid,
    pub titre: String,
    pub motif_code: String,
    pub commentaire: Option<String>,
    pub masque_image: bool,
}

#[derive(sqlx::FromRow)]
struct LigneImage {
    id: Uuid,
    texte_alternatif: String,
    cle_objet: String,
    mime: String,
    masquee: bool,
}

impl PgEnt {
    /// Usage du droit à l'image selon l'audience : classes et groupes seulement = `fil_classe`, sinon établissement.
    async fn pub_usage_image(
        &self,
        etab: Uuid,
        publication: Uuid,
    ) -> Result<&'static str, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (large,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pub_audience_critere
                             WHERE etablissement_id = $1 AND publication_id = $2 AND sens = 'inclure'
                               AND type NOT IN ('classe', 'groupe'))",
        )
        .bind(etab)
        .bind(publication)
        .fetch_one(&mut *tx)
        .await?;
        Ok(if large {
            "fil_etablissement"
        } else {
            "fil_classe"
        })
    }

    /// Les images dont **chaque** élève déclaré est autorisé pour l'usage. Toute erreur du port donne « non ».
    async fn pub_images_autorisees(
        &self,
        etab: Uuid,
        publication: Uuid,
        images: &[Uuid],
    ) -> Result<HashMap<Uuid, bool>, EntDbError> {
        let usage = self.pub_usage_image(etab, publication).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let liens: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT image_id, eleve_id FROM ent_pub_image_eleve
              WHERE etablissement_id = $1 AND image_id = ANY($2) AND role = 'visible'",
        )
        .bind(etab)
        .bind(images)
        .fetch_all(&mut *tx)
        .await?;
        let auteurs: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT image_id, eleve_id FROM ent_pub_image_eleve
              WHERE etablissement_id = $1 AND image_id = ANY($2) AND role = 'auteur'",
        )
        .bind(etab)
        .bind(images)
        .fetch_all(&mut *tx)
        .await?;
        // « listees » sans aucun élève (ne devrait pas exister) : refusée.
        let listees: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_pub_image WHERE etablissement_id = $1 AND id = ANY($2)
                AND personnes_reconnaissables = 'listees'",
        )
        .bind(etab)
        .bind(images)
        .fetch_all(&mut *tx)
        .await?;
        drop(tx);
        let mut sujets: Vec<Sujet> = liens.iter().map(|(_, e)| Sujet::Eleve(*e)).collect();
        sujets.sort_by_key(|s| match s {
            Sujet::Eleve(i) | Sujet::Personne(i) => *i,
        });
        sujets.dedup();
        let verdicts: HashMap<Sujet, Verdict> = if sujets.is_empty() {
            HashMap::new()
        } else {
            self.accords_verifier(
                etab,
                &DemandeVerification {
                    objet_code: OBJET_IMAGE.into(),
                    usage_code: usage.into(),
                    sujets,
                    jour: None,
                },
            )
            .await
            .into_iter()
            .map(|v| (v.sujet, v.verdict))
            .collect()
        };
        // R-PB27 : productions d'élèves, accord « publication des productions » de chaque auteur.
        let mut sujets_auteurs: Vec<Sujet> =
            auteurs.iter().map(|(_, e)| Sujet::Eleve(*e)).collect();
        sujets_auteurs.sort_by_key(|s| match s {
            Sujet::Eleve(i) | Sujet::Personne(i) => *i,
        });
        sujets_auteurs.dedup();
        let verdicts_auteurs: HashMap<Sujet, Verdict> = if sujets_auteurs.is_empty() {
            HashMap::new()
        } else {
            self.accords_verifier(
                etab,
                &DemandeVerification {
                    objet_code: OBJET_PRODUCTIONS.into(),
                    usage_code: usage.into(),
                    sujets: sujets_auteurs,
                    jour: None,
                },
            )
            .await
            .into_iter()
            .map(|v| (v.sujet, v.verdict))
            .collect()
        };
        Ok(images
            .iter()
            .map(|i| {
                let declares: Vec<Uuid> = liens
                    .iter()
                    .filter(|(x, _)| x == i)
                    .map(|(_, e)| *e)
                    .collect();
                let manque_liste = declares.is_empty() && listees.iter().any(|(x,)| x == i);
                let ok = !manque_liste
                    && declares
                        .iter()
                        .all(|e| verdicts.get(&Sujet::Eleve(*e)) == Some(&Verdict::Autorise));
                let ok = ok
                    && auteurs.iter().filter(|(x, _)| x == i).all(|(_, e)| {
                        verdicts_auteurs.get(&Sujet::Eleve(*e)) == Some(&Verdict::Autorise)
                    });
                (*i, ok)
            })
            .collect())
    }

    /// Qui peut voir les images : un destinataire (lien communicant) d'une publication publiée, ou qui voit la
    /// publication côté auteur. Sinon « introuvable ».
    async fn pub_exiger_lecture_images(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let destinataire: Option<(i32,)> = sqlx::query_as(&format!(
            "SELECT 1 FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                                         AND p.statut = 'publiee' AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
              WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.publication_id = $4 AND d.retire_le IS NULL
                AND {CONDITION_LIEN} LIMIT 1"
        ))
        .bind(etab)
        .bind(user)
        .bind(role)
        .bind(publication)
        .fetch_optional(&mut *tx)
        .await?;
        if destinataire.is_some() {
            return Ok(());
        }
        // Le valideur délégué voit les images de ce qu'on lui soumet : on ne valide pas ce qu'on n'a pas vu.
        let b = charger(&mut tx, etab, publication, false).await?;
        if b.statut == "soumise"
            && b.auteur != user
            && crate::publications_an2b::delegation_couvre(&mut tx, etab, user, publication).await?
        {
            return Ok(());
        }
        drop(tx);
        self.pub_visible(etab, user, role, publication)
            .await
            .map(|_| ())
            .map_err(|_| introuvable())
    }

    async fn pub_images_lignes(
        &self,
        etab: Uuid,
        publication: Uuid,
    ) -> Result<Vec<LigneImage>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes = sqlx::query_as(
            "SELECT id, texte_alternatif, cle_objet, mime, masquee_le IS NOT NULL AS masquee FROM ent_pub_image
              WHERE etablissement_id = $1 AND publication_id = $2 AND supprimee_le IS NULL ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(publication)
        .fetch_all(&mut *tx)
        .await?;
        Ok(lignes)
    }

    /// Ajoute une image à **son** brouillon (ou publication renvoyée) : après soumission, rien ne s'ajoute sans
    /// repasser par le second regard.
    pub async fn pub_image_ajouter_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        a: AjoutImage,
    ) -> Result<ImagePublication, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let alt = a.texte_alternatif.trim().to_string();
        if !(3..=300).contains(&alt.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "texte alternatif obligatoire : 3 à 300 caractères",
            ));
        }
        let mut eleves = a.eleves.clone();
        eleves.sort();
        eleves.dedup();
        if a.aucune_personne == !eleves.is_empty() || eleves.len() > 100 {
            return Err(EntDbError::SaisieInvalide(
                "déclarez les élèves reconnaissables, ou attestez qu'aucune personne ne l'est",
            ));
        }
        if limite
            .as_ref()
            .is_some_and(|p| eleves.iter().any(|e| !p.contains(e)))
        {
            return Err(EntDbError::Forbidden);
        }
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::Photo,
                "image",
                Some(&a.content_type),
                &a.octets,
            )
            .map_err(EntDbError::Fichier)?;
        let propre = crate::photo_nettoyage::sans_metadonnees(valide.mime, &a.octets)
            .map_err(EntDbError::SaisieInvalide)?;
        let ext = match valide.mime {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => "webp",
        };
        let id = Uuid::new_v4();
        let cle = format!("{etab}/publications/{publication}/{id}.{ext}");

        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, publication, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        if !matches!(b.statut.as_str(), "brouillon" | "renvoyee") {
            return Err(EntDbError::ConflitDossier(
                "une image ne s'ajoute qu'à un brouillon ou à une publication renvoyée",
            ));
        }
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_pub_image WHERE etablissement_id = $1 AND publication_id = $2 AND supprimee_le IS NULL",
        )
        .bind(etab)
        .bind(publication)
        .fetch_one(&mut *tx)
        .await?;
        if n >= IMAGES_MAX_PAR_PUBLICATION {
            return Err(EntDbError::ConflitDossier(
                "10 images au plus par publication",
            ));
        }
        let (connus,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_one(&mut *tx)
        .await?;
        if connus != eleves.len() as i64 {
            return Err(introuvable());
        }
        self.stocker_objet(etab, &cle, Some(valide.mime), &propre)
            .await?;
        sqlx::query(
            "INSERT INTO ent_pub_image (id, etablissement_id, publication_id, cle_objet, mime, texte_alternatif,
                                        personnes_reconnaissables, atteste_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(publication)
        .bind(&cle)
        .bind(valide.mime)
        .bind(&alt)
        .bind(if a.aucune_personne { "aucune" } else { "listees" })
        .bind(user)
        .execute(&mut *tx)
        .await?;
        for e in &eleves {
            sqlx::query(
                "INSERT INTO ent_pub_image_eleve (id, etablissement_id, image_id, eleve_id) VALUES ($1,$2,$3,$4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(e)
            .execute(&mut *tx)
            .await?;
        }
        reprendre_validation(&mut tx, etab, publication).await?;
        tx.commit().await?;
        let ok = self.pub_images_autorisees(etab, publication, &[id]).await?;
        Ok(ImagePublication {
            id,
            texte_alternatif: alt,
            etat: etat_image(false, ok.get(&id) == Some(&true)).into(),
        })
    }

    /// Élèves **auteurs** de la production montrée par une image de **son** brouillon (R-PB27) : leur accord
    /// « publication des productions » sera demandé à chaque affichage, en plus du droit à l'image.
    pub async fn pub_image_declarer_auteurs_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        image: Uuid,
        mut eleves: Vec<Uuid>,
    ) -> Result<(), EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() || eleves.len() > 100 {
            return Err(EntDbError::SaisieInvalide(
                "indiquez les élèves auteurs (100 au plus)",
            ));
        }
        if limite
            .as_ref()
            .is_some_and(|p| eleves.iter().any(|e| !p.contains(e)))
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, publication, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        if !matches!(b.statut.as_str(), "brouillon" | "renvoyee") {
            return Err(EntDbError::ConflitDossier(
                "les auteurs se déclarent sur un brouillon",
            ));
        }
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_pub_image WHERE etablissement_id = $1 AND publication_id = $2 AND id = $3
                AND supprimee_le IS NULL",
        )
        .bind(etab)
        .bind(publication)
        .bind(image)
        .fetch_optional(&mut *tx)
        .await?;
        existe.ok_or_else(introuvable)?;
        let (connus,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_one(&mut *tx)
        .await?;
        if connus != eleves.len() as i64 {
            return Err(introuvable());
        }
        sqlx::query("DELETE FROM ent_pub_image_eleve WHERE etablissement_id = $1 AND image_id = $2 AND role = 'auteur'")
            .bind(etab)
            .bind(image)
            .execute(&mut *tx)
            .await?;
        for e in &eleves {
            sqlx::query(
                "INSERT INTO ent_pub_image_eleve (id, etablissement_id, image_id, eleve_id, role)
                 VALUES ($1,$2,$3,$4,'auteur')",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(image)
            .bind(e)
            .execute(&mut *tx)
            .await?;
        }
        reprendre_validation(&mut tx, etab, publication).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Images d'une publication. Un destinataire ne reçoit que les images visibles ; l'auteur voit aussi les
    /// images bloquées (sans pouvoir les afficher).
    pub async fn pub_images_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
    ) -> Result<Vec<ImagePublication>, EntDbError> {
        self.pub_exiger_lecture_images(etab, user, role, publication)
            .await?;
        let auteur = self
            .pub_visible(etab, user, role, publication)
            .await
            .is_ok();
        let lignes = self.pub_images_lignes(etab, publication).await?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
        let ok = self.pub_images_autorisees(etab, publication, &ids).await?;
        Ok(lignes
            .into_iter()
            .map(|l| ImagePublication {
                etat: etat_image(l.masquee, ok.get(&l.id) == Some(&true)).into(),
                id: l.id,
                texte_alternatif: l.texte_alternatif,
            })
            .filter(|i| auteur || i.etat == "visible")
            .collect())
    }

    /// Octets d'une image : droits, masquage et accords revérifiés à **chaque** appel.
    pub async fn pub_image_octets_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        image: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.pub_exiger_lecture_images(etab, user, role, publication)
            .await?;
        let l = self
            .pub_images_lignes(etab, publication)
            .await?
            .into_iter()
            .find(|l| l.id == image && !l.masquee)
            .ok_or_else(introuvable)?;
        if self
            .pub_images_autorisees(etab, publication, &[image])
            .await?
            .get(&image)
            != Some(&true)
        {
            return Err(introuvable());
        }
        let octets = self.lire_objet(etab, &l.cle_objet).await?;
        Ok((l.mime, octets))
    }

    /// L'auteur retire une image ; le fichier est supprimé du magasin.
    pub async fn pub_image_supprimer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        image: Uuid,
    ) -> Result<(), EntDbError> {
        self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, publication, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        let cle: Option<(String,)> = sqlx::query_as(
            "UPDATE ent_pub_image SET supprimee_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND publication_id = $2 AND id = $3 AND supprimee_le IS NULL
              RETURNING cle_objet",
        )
        .bind(etab)
        .bind(publication)
        .bind(image)
        .fetch_optional(&mut *tx)
        .await?;
        let (cle,) = cle.ok_or_else(introuvable)?;
        reprendre_validation(&mut tx, etab, publication).await?;
        crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
        tx.commit().await?;
        self.objet_supprimer(&cle).await
    }

    /// Signalement par quelqu'un qui voit la publication.
    pub async fn pub_image_signaler_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        publication: Uuid,
        image: Uuid,
        s: SignalementImage,
    ) -> Result<(), EntDbError> {
        self.pub_exiger_lecture_images(etab, user, role, publication)
            .await?;
        if !matches!(
            s.motif_code.as_str(),
            "je_suis_dessus" | "mon_enfant_y_est" | "erreur" | "autre"
        ) {
            return Err(EntDbError::SaisieInvalide("motif de signalement inconnu"));
        }
        let commentaire = s
            .commentaire
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if commentaire.is_some_and(|c| c.chars().count() > 500) {
            return Err(EntDbError::SaisieInvalide(
                "commentaire : 500 caractères au plus",
            ));
        }
        let famille = matches!(Role::parse(role), Some(Role::Parent | Role::Eleve));
        let masque =
            famille && matches!(s.motif_code.as_str(), "je_suis_dessus" | "mon_enfant_y_est");
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_pub_image WHERE etablissement_id = $1 AND publication_id = $2 AND id = $3
                AND supprimee_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(publication)
        .bind(image)
        .fetch_optional(&mut *tx)
        .await?;
        existe.ok_or_else(introuvable)?;
        let (deja,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_pub_signalement
              WHERE etablissement_id = $1 AND image_id = $2 AND par_user_id = $3 AND traite_le IS NULL",
        )
        .bind(etab)
        .bind(image)
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        if deja > 0 {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO ent_pub_signalement (id, etablissement_id, publication_id, image_id, par_user_id,
                                              motif_code, commentaire, masque_image)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(publication)
        .bind(image)
        .bind(user)
        .bind(&s.motif_code)
        .bind(commentaire)
        .bind(masque)
        .execute(&mut *tx)
        .await?;
        if masque {
            sqlx::query(
                "UPDATE ent_pub_image SET masquee_le = now(), masquage_code = 'signalement', modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND masquee_le IS NULL",
            )
            .bind(etab)
            .bind(image)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Signalements à examiner : publieurs de portée établissement seulement. Jamais le nom du signalant.
    pub async fn pub_signalements_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<SignalementOuvert>, EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes = sqlx::query_as(
            "SELECT s.id, s.publication_id, s.image_id, v.titre, s.motif_code, s.commentaire, s.masque_image
               FROM ent_pub_signalement s
               JOIN ent_pub_publication p ON p.etablissement_id = s.etablissement_id AND p.id = s.publication_id
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                     AND v.numero = p.version_courante
              WHERE s.etablissement_id = $1 AND s.traite_le IS NULL ORDER BY s.cree_le LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(lignes)
    }

    /// Décision de la direction : `maintenir` rétablit l'image (les accords restent vérifiés), sinon elle reste masquée.
    pub async fn pub_signalement_traiter_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        signalement: Uuid,
        maintenir: bool,
    ) -> Result<(), EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let image: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT s.image_id, p.auteur_user_id FROM ent_pub_signalement s
               JOIN ent_pub_publication p ON p.etablissement_id = s.etablissement_id AND p.id = s.publication_id
              WHERE s.etablissement_id = $1 AND s.id = $2 AND s.traite_le IS NULL FOR UPDATE OF s",
        )
        .bind(etab)
        .bind(signalement)
        .fetch_optional(&mut *tx)
        .await?;
        let (image, auteur) = image.ok_or_else(introuvable)?;
        // L'auteur peut retirer son image, pas écarter seul un signalement qui le vise (sauf la direction).
        if maintenir && auteur == user && Role::parse(role) != Some(Role::Direction) {
            return Err(EntDbError::ConflitDossier(
                "une autre personne doit décider du maintien de votre image",
            ));
        }
        // La décision porte sur l'image : elle solde tous ses signalements ouverts.
        sqlx::query(
            "UPDATE ent_pub_signalement SET traite_le = now(), traite_par_user_id = $3, decision = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND image_id = $2 AND traite_le IS NULL",
        )
        .bind(etab)
        .bind(image)
        .bind(user)
        .bind(if maintenir { "maintenue" } else { "retiree" })
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE ent_pub_image
                SET masquee_le = CASE WHEN $3 THEN NULL ELSE COALESCE(masquee_le, now()) END,
                    masquage_code = CASE WHEN $3 THEN NULL ELSE 'direction' END, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(image)
        .bind(maintenir)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Une image ajoutée ou retirée après la correction du valideur : l'accord de l'auteur ne suffit plus, il soumet de
/// nouveau.
async fn reprendre_validation(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_pub_publication SET accord_version = NULL, modifie_le = now()
          WHERE etablissement_id = $1 AND id = $2 AND statut = 'renvoyee' AND accord_version IS NOT NULL",
    )
    .bind(etab)
    .bind(publication)
    .execute(conn)
    .await?;
    Ok(())
}

fn etat_image(masquee: bool, autorisee: bool) -> &'static str {
    if masquee {
        "masquee"
    } else if autorisee {
        "visible"
    } else {
        "accord_manquant"
    }
}
