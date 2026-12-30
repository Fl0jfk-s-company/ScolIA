//! Socle 50 (premier degré), suite L35 : alerte de l'appel en retard, liste de classe de l'ATSEM et photos de classe.
//!
//! * **Alerte** : à l'heure limite de l'école, l'enseignant qui tient la classe est prévenu dans l'ENT ; trente
//!   minutes plus tard, le directeur déclaré l'est à son tour. Une fois par personne, classe et demi-journée.
//!   Réglable par école (`alerte_appel_retard`, cochée par défaut).
//! * **ATSEM** : la liste (prénom, nom) des classes où la personne est affectée aujourd'hui. Aucun dossier.
//! * **Photos de classe** : publiées par qui tient la classe (ou la direction). Chaque élève reconnaissable est
//!   désigné et doit avoir une autorisation de droit à l'image valide pour le « fil de la classe ». L'autorisation
//!   est **relue à chaque affichage** : un retrait masque la photo aux familles sans autre geste.

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc, Weekday};
use ent_auth::{Action, Role};
use ent_types::ecole::{ClasseAtsemDto, EleveAtsemDto, ElevePhotoClasseDto, PhotoClasseDto};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::accords::{DemandeVerification, Sujet, Verdict};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::upload::UsageFichier;
use crate::TenantTx;

const OBJET_IMAGE: &str = "droit_image";
const USAGE_IMAGE: &str = "fil_classe";
const PHOTOS_PAR_CLASSE: i64 = 200;
const DELAI_DIRECTEUR_MINUTES: i64 = 30;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_l35", e))
}
fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

/// Identifiant stable d'une alerte : la même demi-journée ne prévient jamais deux fois la même personne.
fn identifiant_alerte(classe: Uuid, jour: NaiveDate, demi: &str) -> Uuid {
    let h = Sha256::digest(format!("ecole_appel_retard:{classe}:{jour}:{demi}").as_bytes());
    let mut o = [0u8; 16];
    o.copy_from_slice(&h[..16]);
    Uuid::from_bytes(o)
}

/// Les demi-journées à signaler à cette heure, avec « le directeur aussi ? ». L'après-midi du mercredi et du samedi
/// n'est jamais réclamée : les écoles qui ouvrent ces jours-là n'ont classe que le matin.
pub(crate) fn demi_journees_en_retard(
    jour: NaiveDate,
    heure: NaiveTime,
    limite_matin: NaiveTime,
    limite_apres_midi: NaiveTime,
) -> Vec<(&'static str, bool)> {
    let matin_seul = matches!(jour.weekday(), Weekday::Wed | Weekday::Sat);
    [
        ("matin", limite_matin, true),
        ("apres_midi", limite_apres_midi, !matin_seul),
    ]
    .into_iter()
    .filter(|(_, limite, ouverte)| *ouverte && heure >= *limite)
    .map(|(demi, limite, _)| {
        (
            demi,
            (heure - limite).num_minutes() >= DELAI_DIRECTEUR_MINUTES,
        )
    })
    .collect()
}

#[derive(Debug, Clone)]
pub struct PhotoSaisie {
    pub legende: String,
    pub content_type: String,
    pub octets: Vec<u8>,
    /// Élèves reconnaissables sur la photo.
    pub eleves: Vec<Uuid>,
    /// La personne atteste qu'aucun autre enfant n'est reconnaissable.
    pub attestation: bool,
}

impl PgEnt {
    /// Passage périodique : prévient des appels en retard dans chaque établissement. Rend le nombre d'avis écrits.
    pub async fn ecole_alerter_appels_en_retard(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("ecole_appels_retard"),
        )
        .await
        .map_err(db)?
        {
            total += self
                .ecole_alerter_appels_etablissement(etab, maintenant)
                .await?;
        }
        Ok(total)
    }

    pub async fn ecole_alerter_appels_etablissement(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let local = domain_eleve::heure_paris(maintenant);
        let (jour, heure) = (local.date(), local.time());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let profils: Vec<(Uuid, Option<Uuid>, NaiveTime, NaiveTime, bool, bool, bool, bool, bool, bool, bool)> =
            sqlx::query_as(
                "SELECT site_id, directeur_user_id, heure_limite_matin, heure_limite_apres_midi,
                        ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim
                   FROM public.ent_ecole_profil WHERE etablissement_id = $1 AND alerte_appel_retard",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut envois = 0;
        for (site, directeur, matin, apres_midi, lun, mar, mer, jeu, ven, sam, dim) in profils {
            let jours = domain_eleve::JoursMasque {
                lun,
                mar,
                mer,
                jeu,
                ven,
                sam,
                dim,
            };
            let jours = crate::ecole_e1b::jours_ecole_le(&mut tx, etab, site, jour, jours).await?;
            let retards = demi_journees_en_retard(jour, heure, matin, apres_midi);
            if retards.is_empty()
                || !jours.actif_le(jour)
                || crate::ecole_tableau::jour_sans_classe(&mut tx, etab, site, jour)
                    .await?
                    .is_some()
            {
                continue;
            }
            for (demi, au_directeur) in retards {
                let classes: Vec<(Uuid, String)> = sqlx::query_as(
                    "SELECT c.id, c.libelle FROM public.ent_classe c
                      WHERE c.etablissement_id = $1 AND c.site_id = $2
                        AND EXISTS (SELECT 1 FROM public.ent_affectation a
                                      JOIN public.ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                                     WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                                       AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                                       AND (e.date_sortie IS NULL OR e.date_sortie > $3))
                        AND NOT EXISTS (SELECT 1 FROM public.ent_ecole_appel x
                                         WHERE x.etablissement_id = c.etablissement_id AND x.classe_id = c.id
                                           AND x.jour = $3 AND x.demi_journee = $4 AND x.cloture_le IS NOT NULL)",
                )
                .bind(etab)
                .bind(site)
                .bind(jour)
                .bind(demi)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for (classe, libelle) in classes {
                    let mut destinataires: Vec<Uuid> = sqlx::query_scalar(
                        "SELECT DISTINCT user_id FROM public.ent_ecole_classe_equipe
                          WHERE etablissement_id = $1 AND classe_id = $2 AND annule_le IS NULL
                            AND fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge')
                            AND du <= $3 AND (au IS NULL OR au >= $3)",
                    )
                    .bind(etab)
                    .bind(classe)
                    .bind(jour)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
                    if au_directeur {
                        if let Some(d) = directeur.filter(|d| !destinataires.contains(d)) {
                            destinataires.push(d);
                        }
                    }
                    // Un membre d'équipe sans compte ne doit pas faire échouer l'alerte des autres.
                    let destinataires: Vec<Uuid> =
                        sqlx::query_scalar("SELECT id FROM public.ent_user WHERE id = ANY($1)")
                            .bind(&destinataires)
                            .fetch_all(&mut *tx)
                            .await
                            .map_err(db)?;
                    let source = identifiant_alerte(classe, jour, demi);
                    let moment = if demi == "matin" {
                        "du matin"
                    } else {
                        "de l'après-midi"
                    };
                    let titre = format!("Appel {moment} à faire");
                    let corps =
                        format!("L'appel {moment} de la classe {libelle} n'est pas clôturé.");
                    for destinataire in destinataires {
                        envois += notifier_personne(
                            &mut tx,
                            EnvoiAPlanifier {
                                etablissement_id: etab,
                                user_id: destinataire,
                                kind: "ecole_appel_retard",
                                titre: &titre,
                                corps: &corps,
                                eleve_id: None,
                                notification_id: None,
                                source_type: "ecole_appel",
                                source_id: classe,
                                cle_dedup: format!("ecole_appel_retard:{source}:{destinataire}"),
                                droit_requis: None,
                                regroupable: false,
                                canaux_voulus: &["push"],
                            },
                            source,
                            maintenant,
                        )
                        .await?;
                    }
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(envois)
    }

    /// Les classes dont la personne est l'ATSEM aujourd'hui, avec les prénoms et noms des élèves.
    pub async fn ecole_atsem_classes_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        user_id: Uuid,
    ) -> Result<Vec<ClasseAtsemDto>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT c.id, c.libelle FROM public.ent_ecole_classe_equipe q
               JOIN public.ent_classe c ON c.etablissement_id = q.etablissement_id AND c.id = q.classe_id
              WHERE q.etablissement_id = $1 AND q.user_id = $2 AND q.fonction = 'atsem' AND q.annule_le IS NULL
                AND q.du <= $3 AND (q.au IS NULL OR q.au >= $3) ORDER BY c.libelle, c.id",
        )
        .bind(etab)
        .bind(user_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // La liste n'est donnée qu'à une personne affectée comme ATSEM aujourd'hui : tout autre membre du personnel est refusé
        // (aucune liste vide qui laisserait croire à un droit), et aucune donnée d'élève n'est lue pour lui.
        if classes.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        let mut sortie = Vec::with_capacity(classes.len());
        for (classe_id, libelle) in classes {
            let eleves: Vec<(String, String)> = sqlx::query_as(
                "SELECT e.prenom, e.nom FROM public.ent_eleve e
                  WHERE e.etablissement_id = $1 AND (e.date_sortie IS NULL OR e.date_sortie > $3)
                    AND EXISTS (SELECT 1 FROM public.ent_affectation a
                                 WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.classe_id = $2
                                   AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3))
                  ORDER BY e.nom, e.prenom, e.id",
            )
            .bind(etab)
            .bind(classe_id)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            sortie.push(ClasseAtsemDto {
                classe_id,
                libelle,
                eleves: eleves
                    .into_iter()
                    .map(|(prenom, nom)| EleveAtsemDto { prenom, nom })
                    .collect(),
            });
        }
        Ok(sortie)
    }

    /// Parmi ces élèves, ceux qui ont aujourd'hui une autorisation d'image valide pour le fil de la classe.
    async fn images_autorisees(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
    ) -> std::collections::HashSet<Uuid> {
        if eleves.is_empty() {
            return Default::default();
        }
        let demande = DemandeVerification {
            objet_code: OBJET_IMAGE.to_string(),
            usage_code: USAGE_IMAGE.to_string(),
            sujets: eleves.iter().map(|e| Sujet::Eleve(*e)).collect(),
            jour: None,
        };
        self.accords_verifier(etab, &demande)
            .await
            .into_iter()
            .filter(|v| v.verdict == Verdict::Autorise)
            .filter_map(|v| match v.sujet {
                Sujet::Eleve(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    /// Les élèves de la classe et, pour chacun, s'il peut figurer sur une photo. Aucun détail sur le refus.
    pub async fn ecole_photo_eleves_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
    ) -> Result<Vec<ElevePhotoClasseDto>, EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::acces_classe(
            &mut tx,
            etab,
            role,
            user_id,
            classe_id,
            jour,
            Action::AppelFaireTout,
        )
        .await?;
        let eleves: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.prenom, e.nom FROM public.ent_eleve e
              WHERE e.etablissement_id = $1 AND (e.date_sortie IS NULL OR e.date_sortie > $3)
                AND EXISTS (SELECT 1 FROM public.ent_affectation a
                             WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.classe_id = $2
                               AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3))
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let autorises = self.images_autorisees(etab, &ids).await;
        Ok(eleves
            .into_iter()
            .map(|(eleve_id, prenom, nom)| ElevePhotoClasseDto {
                eleve_id,
                prenom,
                nom,
                autorise: autorises.contains(&eleve_id),
            })
            .collect())
    }

    pub async fn ecole_photo_publier_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        saisie: PhotoSaisie,
    ) -> Result<PhotoClasseDto, EntDbError> {
        let legende = saisie.legende.trim().to_string();
        if legende.chars().count() > 200 {
            return Err(invalide("légende : 200 caractères au plus"));
        }
        if !saisie.attestation {
            return Err(invalide(
                "confirmez qu'aucun autre enfant n'est reconnaissable sur la photo",
            ));
        }
        let mut eleves = saisie.eleves.clone();
        eleves.sort_unstable();
        eleves.dedup();
        let classe = self
            .ecole_photo_eleves_for_actor(etab, role, user_id, classe_id)
            .await?;
        for e in &eleves {
            match classe.iter().find(|x| x.eleve_id == *e) {
                None => return Err(invalide("un élève désigné n'est pas dans cette classe")),
                Some(x) if !x.autorise => return Err(invalide(
                    "un élève désigné n'a pas d'autorisation d'image : choisissez une autre photo",
                )),
                Some(_) => {}
            }
        }
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::Photo,
                "photo",
                Some(&saisie.content_type),
                &saisie.octets,
            )
            .map_err(EntDbError::Fichier)?;
        // Jamais les métadonnées d'origine (lieu, appareil, date de prise de vue).
        let propre = crate::photo_nettoyage::sans_metadonnees(valide.mime, &saisie.octets)
            .map_err(EntDbError::SaisieInvalide)?;
        let taille = i32::try_from(propre.len()).map_err(|_| invalide("photo trop volumineuse"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM public.ent_ecole_photo
              WHERE etablissement_id = $1 AND classe_id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= PHOTOS_PAR_CLASSE {
            return Err(invalide(
                "trop de photos dans cette classe : retirez-en d'anciennes",
            ));
        }
        let id = Uuid::new_v4();
        let ext = if valide.mime == "image/png" {
            "png"
        } else {
            "jpg"
        };
        let cle = format!("{etab}/ecole-photo/{classe_id}/{id}.{ext}");
        self.stocker_objet(etab, &cle, Some(valide.mime), &propre)
            .await?;
        let publiee_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO public.ent_ecole_photo
                (id, etablissement_id, classe_id, object_key, mime, taille_octets, legende, publiee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING publiee_le",
        )
        .bind(id)
        .bind(etab)
        .bind(classe_id)
        .bind(&cle)
        .bind(valide.mime)
        .bind(taille)
        .bind(&legende)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        for e in &eleves {
            sqlx::query(
                "INSERT INTO public.ent_ecole_photo_eleve (etablissement_id, photo_id, eleve_id) VALUES ($1, $2, $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(e)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(PhotoClasseDto {
            id,
            classe_id,
            legende,
            publiee_le,
            visible_familles: true,
        })
    }

    /// Photos non retirées d'une classe, avec « les familles la voient-elles encore ? ».
    async fn photos_de_classe(
        &self,
        etab: Uuid,
        classe_id: Uuid,
    ) -> Result<Vec<PhotoClasseDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, DateTime<Utc>, Vec<Uuid>)> = sqlx::query_as(
            "SELECT p.id, p.legende, p.publiee_le,
                    ARRAY(SELECT x.eleve_id FROM public.ent_ecole_photo_eleve x
                           WHERE x.etablissement_id = p.etablissement_id AND x.photo_id = p.id)
               FROM public.ent_ecole_photo p
              WHERE p.etablissement_id = $1 AND p.classe_id = $2 AND p.retiree_le IS NULL
              ORDER BY p.publiee_le DESC, p.id",
        )
        .bind(etab)
        .bind(classe_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let mut tous: Vec<Uuid> = lignes.iter().flat_map(|l| l.3.iter().copied()).collect();
        tous.sort_unstable();
        tous.dedup();
        let autorises = self.images_autorisees(etab, &tous).await;
        Ok(lignes
            .into_iter()
            .map(|(id, legende, publiee_le, eleves)| PhotoClasseDto {
                id,
                classe_id,
                legende,
                publiee_le,
                visible_familles: eleves.iter().all(|e| autorises.contains(e)),
            })
            .collect())
    }

    pub async fn ecole_photos_classe_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
    ) -> Result<Vec<PhotoClasseDto>, EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::acces_classe(
            &mut tx,
            etab,
            role,
            user_id,
            classe_id,
            jour,
            Action::AppelFaireTout,
        )
        .await?;
        drop(tx);
        self.photos_de_classe(etab, classe_id).await
    }

    /// La classe actuelle de l'enfant, pour un responsable autorisé (ou l'élève lui-même).
    async fn classe_pour_la_famille(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        self.eva_acces_bulletins(etab, acteur, role, eleve_id)
            .await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar(
            "SELECT classe_id FROM public.ent_affectation
              WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
                AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)
              ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn ecole_photos_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<PhotoClasseDto>, EntDbError> {
        let Some(classe) = self
            .classe_pour_la_famille(etab, acteur, role, eleve_id)
            .await?
        else {
            return Ok(Vec::new());
        };
        let mut photos = self.photos_de_classe(etab, classe).await?;
        photos.retain(|p| p.visible_familles);
        Ok(photos)
    }

    /// Les octets d'une photo. Personnel : qui tient la classe. Famille : `eleve_id` désigne son enfant, et la photo
    /// doit être encore visible pour elle.
    pub async fn ecole_photo_contenu_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        photo: Uuid,
        eleve_id: Option<Uuid>,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (classe, cle, mime): (Uuid, String, String) = sqlx::query_as(
            "SELECT classe_id, object_key, mime FROM public.ent_ecole_photo
              WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(photo)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        drop(tx);
        match eleve_id {
            Some(eleve) => {
                let visibles = self
                    .ecole_photos_famille_for_actor(etab, acteur, role, eleve)
                    .await?;
                if !visibles.iter().any(|p| p.id == photo) {
                    return Err(introuvable());
                }
            }
            None => {
                let jour = domain_eleve::horloge::jour_paris();
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                Self::acces_classe(
                    &mut tx,
                    etab,
                    role,
                    acteur,
                    classe,
                    jour,
                    Action::AppelFaireTout,
                )
                .await?;
            }
        }
        Ok((mime, self.lire_objet(etab, &cle).await?))
    }

    /// Retire une photo (et son fichier) : qui tient la classe ou la direction.
    pub async fn ecole_photo_retirer_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        photo: Uuid,
    ) -> Result<(), EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (classe, cle): (Uuid, String) = sqlx::query_as(
            "SELECT classe_id, object_key FROM public.ent_ecole_photo
              WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(photo)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        Self::acces_classe(
            &mut tx,
            etab,
            role,
            acteur,
            classe,
            jour,
            Action::AppelFaireTout,
        )
        .await?;
        sqlx::query(
            "UPDATE public.ent_ecole_photo SET retiree_le = now(), retiree_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(photo)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if self.objet_supprimer(&cle).await.is_ok() {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retard_puis_directeur_et_mercredi_sans_apres_midi() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let mardi = NaiveDate::from_ymd_opt(2026, 9, 8).unwrap();
        let mercredi = NaiveDate::from_ymd_opt(2026, 9, 9).unwrap();
        let (m, a) = (t(9, 30), t(14, 30));
        assert!(demi_journees_en_retard(mardi, t(9, 29), m, a).is_empty());
        assert_eq!(
            demi_journees_en_retard(mardi, t(9, 30), m, a),
            vec![("matin", false)]
        );
        assert_eq!(
            demi_journees_en_retard(mardi, t(14, 40), m, a),
            vec![("matin", true), ("apres_midi", false)]
        );
        assert_eq!(
            demi_journees_en_retard(mercredi, t(15, 0), m, a),
            vec![("matin", true)]
        );
    }
}
