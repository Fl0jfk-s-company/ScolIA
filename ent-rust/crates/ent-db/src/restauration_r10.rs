//! Socle 40 (restauration), lot R10 et carte avec photo : QR du jour, liste de secours du self sans réseau, envoi
//! des gestes gardés sur l'appareil, émission des cartes d'une classe.
//!
//! * le serveur reste juge : un geste envoyé plus tard repasse par les règles du passage (`self_passage_interne`) ;
//! * la liste de secours ne porte que les élèves concernés ce jour, sans photo, sans motif d'absence, sans argent ;
//!   les consignes sont leurs libellés codés (lecture journalisée) ; un élève protégé n'est jamais nommé ;
//! * la photo d'une carte suit les règles du dossier (élève protégé, refus de photo, droit à l'image) : l'écran ne
//!   reçoit qu'un oui ou un non, l'image passe par la route authentifiée des photos.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::{
    charge_qr_repas, empreinte_badge, geste_self_dans_les_temps, verifier_qr_repas, CauseFinBadge,
    CausePassage, DomainError, RepasActiviteKind, StatutDroit,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Jours de QR remis d'un coup à l'élève (son téléphone peut être sans réseau à midi).
const JOURS_QR: i64 = 5;
/// Cartes émises en une fois.
const CARTES_PAR_LOT: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageSelfMobile {
    pub qr_appli_actif: bool,
    pub hors_ligne_actif: bool,
    pub photo_sur_carte: bool,
}

impl Default for ReglageSelfMobile {
    fn default() -> Self {
        Self {
            qr_appli_actif: true,
            hors_ligne_actif: true,
            photo_sur_carte: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QrJour {
    pub jour: NaiveDate,
    pub charge: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceSecours {
    pub kind: String,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EleveSecours {
    pub eleve_id: Uuid,
    /// Absent pour un élève protégé.
    pub nom: Option<String>,
    pub prenom: Option<String>,
    pub classe: Option<String>,
    pub empreintes: Vec<String>,
    /// Service → `du`, `non_du` ou `rien`.
    pub droits: BTreeMap<String, &'static str>,
    pub consignes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsignesSecours {
    Disponibles,
    SanteDesactivee,
    Indisponibles,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeSecours {
    pub etablissement_id: Uuid,
    pub jour: NaiveDate,
    /// Au-delà, l'appareil efface la liste (fin du jour).
    pub expire_le: DateTime<Utc>,
    pub servir_hors_droit: bool,
    pub consignes: ConsignesSecours,
    pub services: Vec<ServiceSecours>,
    pub eleves: Vec<EleveSecours>,
}

/// Réponse à un geste : sans consigne ni donnée de santé (elle peut être conservée pour un nouvel essai).
#[derive(Debug, Clone, Serialize)]
pub struct ResultatGeste {
    pub enregistre: bool,
    pub verte: bool,
    pub raisons: Vec<&'static str>,
    pub nom: Option<String>,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarteLot {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub code: String,
    /// La photo peut être imprimée (`/eleves/{id}/photo`, qui revérifie les mêmes règles).
    pub photo: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LotCartes {
    pub cartes: Vec<CarteLot>,
    /// Élèves qui ont déjà une carte (non remplacée).
    pub deja_cartes: u32,
    /// Élèves qui restent à traiter (un lot est borné).
    pub restants: u32,
}

impl PgEnt {
    /// Réglages du lot (lecture interne).
    async fn repas_reglage_mobile(&self, etab: Uuid) -> Result<ReglageSelfMobile, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT qr_appli_actif, hors_ligne_actif, photo_sur_carte FROM ent_repas_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map(|r| ReglageSelfMobile {
            qr_appli_actif: r.get("qr_appli_actif"),
            hors_ligne_actif: r.get("hors_ligne_actif"),
            photo_sur_carte: r.get("photo_sur_carte"),
        })
        .unwrap_or_default())
    }

    pub async fn repas_reglage_mobile_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<ReglageSelfMobile, EntDbError> {
        Self::exiger_self(role)?;
        self.repas_reglage_mobile(etab).await
    }

    pub async fn repas_reglage_mobile_poser_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        r: ReglageSelfMobile,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_reglage (etablissement_id, qr_appli_actif, hors_ligne_actif, photo_sur_carte,
                                            modifie_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id) DO UPDATE SET qr_appli_actif = EXCLUDED.qr_appli_actif,
                 hors_ligne_actif = EXCLUDED.hors_ligne_actif, photo_sur_carte = EXCLUDED.photo_sur_carte,
                 modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.qr_appli_actif)
        .bind(r.hors_ligne_actif)
        .bind(r.photo_sur_carte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Secret du QR, créé au premier besoin.
    async fn repas_qr_secret(&self, etab: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let secret: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_repas_reglage (etablissement_id, qr_secret) VALUES ($1, $2)
             ON CONFLICT (etablissement_id) DO UPDATE
                 SET qr_secret = COALESCE(ent_repas_reglage.qr_secret, EXCLUDED.qr_secret)
             RETURNING qr_secret",
        )
        .bind(etab)
        .bind(Uuid::new_v4())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(secret)
    }

    /// L'élève d'un QR lu au self, pour le jour du geste. `None` : périmé, faux, ou QR de l'appli désactivé.
    pub(crate) async fn repas_qr_resoudre(
        &self,
        etab: Uuid,
        saisi: &str,
        jour: NaiveDate,
    ) -> Result<Option<Uuid>, EntDbError> {
        if !self.repas_reglage_mobile(etab).await?.qr_appli_actif {
            return Ok(None);
        }
        let secret = self.repas_qr_secret(etab).await?;
        Ok(verifier_qr_repas(saisi, secret, jour))
    }

    /// Les QR de l'élève connecté, d'aujourd'hui aux jours suivants. Vide si l'établissement ne les utilise pas.
    pub async fn repas_qr_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<QrJour>, EntDbError> {
        if role != "eleve" {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let eleve = eleve.ok_or(DomainError::NotFound)?;
        if !self.repas_reglage_mobile(etab).await?.qr_appli_actif {
            return Ok(Vec::new());
        }
        let secret = self.repas_qr_secret(etab).await?;
        let aujourdhui = domain_eleve::horloge::date_paris(maintenant);
        Ok((0..JOURS_QR)
            .map(|i| {
                let jour = aujourdhui + Duration::days(i);
                QrJour {
                    jour,
                    charge: charge_qr_repas(secret, eleve, jour),
                }
            })
            .collect())
    }

    /// La liste du jour que l'appareil du self garde, chiffrée, pour servir sans réseau.
    pub async fn repas_liste_self_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ListeSecours, EntDbError> {
        Self::exiger_self(role)?;
        let reglage_mobile = self.repas_reglage_mobile(etab).await?;
        if !reglage_mobile.hors_ligne_actif {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "l'établissement n'autorise pas la liste du self sur les téléphones",
            ));
        }
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let mut services = Vec::new();
        let mut eleves: BTreeMap<Uuid, EleveSecours> = BTreeMap::new();
        let activites = self.repas.list_activites(etab).await?;
        for kind in [RepasActiviteKind::Midi, RepasActiviteKind::Soir] {
            let Some(a) = activites.iter().find(|a| a.actif && a.kind == kind) else {
                continue;
            };
            let (libelle, ouverture) = self.repas_service(etab, a.id).await?;
            services.push(ServiceSecours {
                kind: kind.as_str().to_string(),
                libelle,
            });
            for e in self
                .repas_eleves_du_jour(etab, a.id, jour, ouverture)
                .await?
            {
                let statut = match e.statut {
                    StatutDroit::Du => "du",
                    StatutDroit::NonDu => "non_du",
                    _ => "rien",
                };
                eleves
                    .entry(e.eleve_id)
                    .or_insert_with(|| EleveSecours {
                        eleve_id: e.eleve_id,
                        nom: Some(e.nom),
                        prenom: Some(e.prenom),
                        classe: e.classe,
                        empreintes: Vec::new(),
                        droits: BTreeMap::new(),
                        consignes: Vec::new(),
                    })
                    .droits
                    .insert(kind.as_str().to_string(), statut);
            }
        }
        let ids: Vec<Uuid> = eleves.keys().copied().collect();

        // Empreintes : carte de restauration active, ancien badge du dossier, QR du jour.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for r in sqlx::query(
            "SELECT eleve_id, empreinte FROM ent_repas_badge
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND actif_au IS NULL",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            if let Some(e) = eleves.get_mut(&r.get("eleve_id")) {
                e.empreintes.push(r.get("empreinte"));
            }
        }
        // Un badge contesté ne sert pas : il n'entre pas dans la liste.
        for r in sqlx::query(
            "SELECT eleve_id, valeur FROM ent_eleve_identifiant i
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND systeme = 'BADGE' AND valide_au IS NULL
                AND statut IN ('declare', 'a_verifier', 'confirme')
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_identifiant c
                                 WHERE c.etablissement_id = i.etablissement_id AND c.systeme = 'BADGE'
                                   AND c.valide_au IS NULL AND c.statut = 'conteste' AND lower(c.valeur) = lower(i.valeur))",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let valeur: String = r.get("valeur");
            if let Some(e) = eleves.get_mut(&r.get("eleve_id")) {
                e.empreintes.push(empreinte_badge(etab, &valeur));
            }
        }
        drop(tx);
        if reglage_mobile.qr_appli_actif {
            let secret = self.repas_qr_secret(etab).await?;
            for (id, e) in eleves.iter_mut() {
                e.empreintes
                    .push(empreinte_badge(etab, &charge_qr_repas(secret, *id, jour)));
            }
        }

        let consignes = match self
            .consignes_du_jour_repas_for_actor(etab, role, acteur)
            .await
        {
            Ok(Ok(liste)) => {
                for ligne in liste {
                    if let Some(e) = eleves.get_mut(&ligne.eleve_id) {
                        e.consignes = ligne.contraintes.into_iter().map(|c| c.libelle).collect();
                    }
                }
                ConsignesSecours::Disponibles
            }
            Ok(Err(())) => ConsignesSecours::SanteDesactivee,
            // Droit ou panne : l'écran renvoie à la liste de l'infirmerie, jamais « aucune consigne ».
            Err(_) => ConsignesSecours::Indisponibles,
        };

        for id in self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?
        {
            if let Some(e) = eleves.get_mut(&id) {
                e.nom = None;
                e.prenom = None;
                e.classe = None;
            }
        }
        let mut eleves: Vec<EleveSecours> = eleves.into_values().collect();
        eleves
            .sort_by(|a, b| (&a.nom, &a.prenom, a.eleve_id).cmp(&(&b.nom, &b.prenom, b.eleve_id)));

        // Minuit à Paris, fin du jour de la liste.
        let fin = (jour + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .map(|m| {
                let utc = m.and_utc();
                utc - Duration::hours(domain_eleve::horloge::decalage_paris_heures(utc))
            })
            .unwrap_or_else(|| maintenant + Duration::hours(12));
        Ok(ListeSecours {
            etablissement_id: etab,
            jour,
            expire_le: fin,
            servir_hors_droit: self.repas_reglage(etab).await?.servir_hors_droit,
            consignes,
            services,
            eleves,
        })
    }

    /// Un passage envoyé par l'appareil, avec son heure : mêmes règles qu'au self, au jour du geste.
    #[allow(clippy::too_many_arguments)]
    pub async fn self_geste_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        code: Option<&str>,
        eleve_choisi: Option<Uuid>,
        kind: RepasActiviteKind,
        geste: DateTime<Utc>,
        maintenant: DateTime<Utc>,
    ) -> Result<ResultatGeste, EntDbError> {
        Self::exiger_self(role)?;
        if !geste_self_dans_les_temps(geste, maintenant) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "geste trop ancien ou daté du futur : à saisir sur le web par le responsable",
            ));
        }
        let apres_coup = (domain_eleve::horloge::date_paris(geste)
            < domain_eleve::horloge::date_paris(maintenant))
        .then_some(CausePassage::PanneLecteur);
        let c = self
            .self_passage_interne(
                etab,
                role,
                acteur,
                code,
                eleve_choisi,
                kind,
                geste,
                apres_coup,
            )
            .await?;
        let cache = self
            .eleves_caches_au_tiers(etab, acteur, role, &[c.eleve_id])
            .await?
            .contains(&c.eleve_id);
        // Les consignes ne repartent pas dans la réponse d'un envoi différé.
        Ok(ResultatGeste {
            enregistre: c.enregistre,
            verte: c.verte,
            raisons: c.raisons,
            nom: (!cache).then_some(c.nom),
            prenom: (!cache).then_some(c.prenom),
        })
    }

    /// Émet les cartes d'une classe (en remplaçant les cartes en cours si demandé) ; les codes ne sont rendus
    /// qu'ici. Un élève protégé caché à l'acteur n'est pas traité.
    pub async fn cartes_lot_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        classe: &str,
        remplacer: bool,
    ) -> Result<LotCartes, EntDbError> {
        Self::exiger_restauration(role)?;
        let classe = classe.trim();
        if classe.is_empty() || classe.chars().count() > 40 {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "indiquez une classe",
            ));
        }
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<String>, bool, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.classe, (b.id IS NOT NULL), b.actif_du
               FROM ent_eleve e
               LEFT JOIN ent_repas_badge b
                 ON b.etablissement_id = e.etablissement_id AND b.eleve_id = e.id AND b.actif_au IS NULL
              WHERE e.etablissement_id = $1 AND e.classe = $2 AND e.status = 'actif'
                AND (e.date_sortie IS NULL OR e.date_sortie >= $3)
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(classe)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let photo_voulue = self.repas_reglage_mobile(etab).await?.photo_sur_carte;
        let mut lot = LotCartes::default();
        for (id, nom, prenom, classe, a_carte, depuis) in lignes {
            if caches.contains(&id) {
                continue;
            }
            // Un remplacement déjà fait aujourd'hui n'est pas refait au lot suivant.
            let fait_ce_jour =
                depuis.is_some_and(|d| domain_eleve::horloge::date_paris(d) == aujourdhui);
            if a_carte && (!remplacer || fait_ce_jour) {
                lot.deja_cartes += 1;
                continue;
            }
            if lot.cartes.len() >= CARTES_PAR_LOT {
                lot.restants += 1;
                continue;
            }
            let emis = if a_carte {
                self.badge_remplacer_for_actor(etab, role, acteur, id, CauseFinBadge::Remplace)
                    .await
            } else {
                self.badge_emettre_for_actor(etab, role, acteur, id).await
            };
            // Un échec ne fait pas perdre les codes déjà émis, montrés cette seule fois : l'élève reste à traiter.
            let emis = match emis {
                Ok(e) => e,
                Err(e) if lot.cartes.is_empty() => return Err(e),
                Err(e) => {
                    tracing::warn!("cartes d'une classe : une carte non émise, à relancer : {e}");
                    lot.restants += 1;
                    continue;
                }
            };
            // Une photo illisible ou refusée donne une carte sans photo, jamais un échec du lot.
            let photo = photo_voulue
                && matches!(
                    self.photo_cle_for_actor(etab, acteur, role, id).await,
                    Ok(Some(_))
                );
            lot.cartes.push(CarteLot {
                eleve_id: id,
                nom,
                prenom,
                classe,
                code: emis.code,
                photo,
            });
        }
        Ok(lot)
    }
}
