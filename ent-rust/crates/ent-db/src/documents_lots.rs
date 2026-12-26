//! Socle 7, lot D7 : **envois par lot** — le certificat de scolarité ou l'attestation d'inscription d'une classe, d'un
//! niveau ou d'une liste d'élèves, tout de suite ou à une date choisie, puis l'impression des plis pour les familles.
//!
//! * L'aperçu dit qui recevra et qui est écarté, et pourquoi, avant toute émission.
//! * L'exécution avance élément par élément : une coupure reprend où elle en était, et un document déjà émis pour le lot
//!   n'est jamais émis deux fois.
//! * Le droit d'émettre est relu à chaque élément : un droit retiré arrête le lot pour les élèves concernés.
//! * Impression : un pli par adresse (deux parents séparés reçoivent chacun le leur), jamais d'adresse protégée ; les
//!   personnes sans adresse sont listées pour une remise en main propre.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use ent_auth::Action;
use sqlx::Row;
use uuid::Uuid;

use crate::documents::{nature, NatureDecl, ATTESTATION_INSCRIPTION, CERTIFICAT_SCOLARITE};
use crate::documents_repo::{journaliser, Moteur};
use crate::documents_zip::EcrivainZip;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Plafond d'un lot (conception §9.8).
pub const LOT_MAX: usize = 2000;
/// Plafond d'une impression en une fois.
const IMPRESSION_MAX_OCTETS: usize = 200 * 1024 * 1024;
const NATURES_LOT: [&NatureDecl; 2] = [&CERTIFICAT_SCOLARITE, &ATTESTATION_INSCRIPTION];

#[derive(Debug, Clone, Default)]
pub struct CritereLot {
    pub classe: Option<String>,
    pub niveau: Option<String>,
    pub eleve_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EleveLot {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ApercuLot {
    pub prets: Vec<EleveLot>,
    pub ecartes: Vec<(EleveLot, String)>,
}

#[derive(Debug, Clone)]
pub struct EtatLot {
    pub id: Uuid,
    pub nature_code: String,
    pub libelle: String,
    pub etat: String,
    pub programme_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
    pub total: i64,
    pub emis: i64,
    pub ecartes: i64,
}

#[derive(Debug, Clone)]
pub struct DetailLot {
    pub lot: EtatLot,
    pub ecartes: Vec<(EleveLot, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BilanTraitement {
    pub emis: usize,
    pub ecartes: usize,
    pub restants: i64,
}

fn nature_de_lot(code: &str) -> Result<&'static NatureDecl, EntDbError> {
    nature(code)
        .filter(|n| NATURES_LOT.iter().any(|x| x.code == n.code))
        .ok_or(EntDbError::SaisieInvalide(
            "cette nature de document ne s'envoie pas par lot",
        ))
}

fn motif_de(e: &EntDbError) -> Option<String> {
    match e {
        EntDbError::Refus(_, m) => Some((*m).to_string()),
        EntDbError::SaisieInvalide(m) => Some((*m).to_string()),
        EntDbError::Forbidden => {
            Some("vous n'avez plus le droit d'émettre pour cet élève".to_string())
        }
        _ => None,
    }
}

impl PgEnt {
    async fn exiger_emission(
        &self,
        a: &Acteur<'_>,
        n: &NatureDecl,
        eleve: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        for action in std::iter::once(&Action::DocumentsEmettre).chain(n.actions_emission.iter()) {
            if !self.doc_peut_sur_sujet(a, *action, eleve).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(())
    }

    async fn eleves_du_critere(
        &self,
        etab: Uuid,
        c: &CritereLot,
    ) -> Result<Vec<EleveLot>, EntDbError> {
        let classe = c.classe.as_deref().map(str::trim).filter(|x| !x.is_empty());
        let niveau = c.niveau.as_deref().map(str::trim).filter(|x| !x.is_empty());
        if classe.is_none() && niveau.is_none() && c.eleve_ids.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "choisissez une classe, un niveau ou des élèves",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.classe FROM ent_eleve e
              WHERE e.etablissement_id = $1
                AND (e.id = ANY($2)
                     OR (e.status = 'actif' AND e.classe = $3)
                     OR (e.status = 'actif' AND EXISTS (
                            SELECT 1 FROM ent_eleve_scolarite_annee s
                             WHERE s.etablissement_id = e.etablissement_id AND s.eleve_id = e.id
                               AND s.statut = 'courante' AND s.niveau = $4)))
              ORDER BY e.classe NULLS LAST, e.nom, e.prenom, e.id
              LIMIT $5",
        )
        .bind(etab)
        .bind(&c.eleve_ids)
        .bind(classe)
        .bind(niveau)
        .bind(LOT_MAX as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if lignes.len() > LOT_MAX {
            return Err(EntDbError::SaisieInvalide("2 000 élèves au plus par lot"));
        }
        Ok(lignes
            .into_iter()
            .map(|(eleve_id, nom, prenom, classe)| EleveLot {
                eleve_id,
                nom,
                prenom,
                classe,
            })
            .collect())
    }

    /// Ce que donnerait le lot, **sans rien émettre** : élèves prêts et élèves écartés avec leur motif.
    pub async fn apercu_envoi_for_actor(
        &self,
        a: &Acteur<'_>,
        nature_code: &str,
        critere: &CritereLot,
    ) -> Result<ApercuLot, EntDbError> {
        let n = nature_de_lot(nature_code)?;
        self.exiger_emission(a, n, None).await?;
        let mut out = ApercuLot {
            prets: Vec::new(),
            ecartes: Vec::new(),
        };
        for e in self.eleves_du_critere(a.etablissement_id, critere).await? {
            match self.exiger_emission(a, n, Some(e.eleve_id)).await {
                Ok(()) => {}
                Err(x) => match motif_de(&x) {
                    Some(m) => {
                        out.ecartes.push((e, m));
                        continue;
                    }
                    None => return Err(x),
                },
            }
            match self.preparer_attestation(a, n, e.eleve_id).await {
                Ok(d) if d.destinataires.is_empty() => out
                    .ecartes
                    .push((e, "aucun responsable légal à qui l'adresser".to_string())),
                Ok(_) => out.prets.push(e),
                Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => out
                    .ecartes
                    .push((e, "identité de l'élève incomplète".to_string())),
                Err(x) => match motif_de(&x) {
                    Some(m) => out.ecartes.push((e, m)),
                    None => return Err(x),
                },
            }
        }
        Ok(out)
    }

    /// Enregistre le lot tel que l'aperçu le montre. Sans date, il est traité dès la prochaine passe.
    pub async fn creer_envoi_for_actor(
        &self,
        a: &Acteur<'_>,
        nature_code: &str,
        critere: &CritereLot,
        programme_le: Option<DateTime<Utc>>,
    ) -> Result<Uuid, EntDbError> {
        let n = nature_de_lot(nature_code)?;
        if programme_le.is_some_and(|d| d < Utc::now() - chrono::Duration::days(1)) {
            return Err(EntDbError::SaisieInvalide("la date d'envoi est passée"));
        }
        if programme_le.is_some_and(|d| d > Utc::now() + chrono::Duration::days(366)) {
            return Err(EntDbError::SaisieInvalide(
                "la date d'envoi est trop lointaine",
            ));
        }
        let apercu = self.apercu_envoi_for_actor(a, nature_code, critere).await?;
        if apercu.prets.is_empty() {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "aucun élève ne peut recevoir ce document",
            ));
        }
        let cible = critere
            .classe
            .as_deref()
            .or(critere.niveau.as_deref())
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} élève(s)", apercu.prets.len() + apercu.ecartes.len()));
        let libelle: String = format!("{} : {cible}", n.libelle)
            .chars()
            .take(200)
            .collect();
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_doc_lot (id, etablissement_id, nature_code, libelle, programme_le, cree_par, cree_role)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(n.code)
        .bind(&libelle)
        .bind(programme_le)
        .bind(a.user_id)
        .bind(a.role)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let elements = apercu
            .prets
            .iter()
            .map(|e| (e, None))
            .chain(apercu.ecartes.iter().map(|(e, m)| (e, Some(m.as_str()))));
        for (rang, (e, motif)) in elements.enumerate() {
            sqlx::query(
                "INSERT INTO ent_doc_lot_element (etablissement_id, lot_id, rang, eleve_id, classe, ecarte_motif)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(rang as i32)
            .bind(e.eleve_id)
            .bind(&e.classe)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            a,
            None,
            None,
            "lot_cree",
            (None, None),
            Some(&id.to_string()),
            Some(&libelle),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn etats_lots(&self, etab: Uuid, id: Option<Uuid>) -> Result<Vec<EtatLot>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT l.id, l.nature_code, l.libelle, l.etat, l.programme_le, l.cree_le,
                    count(e.*) AS total,
                    count(e.document_id) AS emis,
                    count(e.ecarte_motif) AS ecartes
               FROM ent_doc_lot l
               LEFT JOIN ent_doc_lot_element e ON e.etablissement_id = l.etablissement_id AND e.lot_id = l.id
              WHERE l.etablissement_id = $1 AND ($2::uuid IS NULL OR l.id = $2)
              GROUP BY l.id, l.nature_code, l.libelle, l.etat, l.programme_le, l.cree_le
              ORDER BY l.cree_le DESC
              LIMIT 100",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        lignes
            .iter()
            .map(|r| {
                Ok(EtatLot {
                    id: r.try_get("id").map_err(db)?,
                    nature_code: r.try_get("nature_code").map_err(db)?,
                    libelle: r.try_get("libelle").map_err(db)?,
                    etat: r.try_get("etat").map_err(db)?,
                    programme_le: r.try_get("programme_le").map_err(db)?,
                    cree_le: r.try_get("cree_le").map_err(db)?,
                    total: r.try_get("total").map_err(db)?,
                    emis: r.try_get("emis").map_err(db)?,
                    ecartes: r.try_get("ecartes").map_err(db)?,
                })
            })
            .collect()
    }

    /// Droit de voir et conduire les lots : celui d'émettre.
    async fn exiger_lots(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        if !self
            .doc_peut_sur_sujet(a, Action::DocumentsEmettre, None)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    pub async fn envois_documents_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<EtatLot>, EntDbError> {
        self.exiger_lots(a).await?;
        self.etats_lots(a.etablissement_id, None).await
    }

    async fn lot_visible(&self, a: &Acteur<'_>, id: Uuid) -> Result<EtatLot, EntDbError> {
        self.exiger_lots(a).await?;
        let lot = self
            .etats_lots(a.etablissement_id, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let n = nature_de_lot(&lot.nature_code)?;
        self.exiger_emission(a, n, None).await?;
        Ok(lot)
    }

    pub async fn envoi_documents_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DetailLot, EntDbError> {
        let lot = self.lot_visible(a, id).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, l.classe, l.ecarte_motif
               FROM ent_doc_lot_element l
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
              WHERE l.etablissement_id = $1 AND l.lot_id = $2 AND l.ecarte_motif IS NOT NULL
              ORDER BY l.rang",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DetailLot {
            lot,
            ecartes: lignes
                .into_iter()
                .map(|(eleve_id, nom, prenom, classe, m)| {
                    (
                        EleveLot {
                            eleve_id,
                            nom,
                            prenom,
                            classe,
                        },
                        m,
                    )
                })
                .collect(),
        })
    }

    /// Arrête ce qui n'est pas encore émis. Ce qui l'est reste émis (annulable un par un).
    pub async fn annuler_envoi_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.lot_visible(a, id).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_doc_lot SET etat = 'annule', termine_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('valide', 'en_cours')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "ce lot est déjà terminé ou annulé",
            ));
        }
        journaliser(
            &mut tx,
            a,
            None,
            None,
            "lot_annule",
            (None, None),
            Some(&id.to_string()),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Émet les `n` prochains documents d'un lot **échu**. Appelé par la tâche de fond et par le bouton « Envoyer
    /// maintenant » ; deux appels simultanés ne prennent jamais le même élève.
    pub async fn traiter_envoi(
        &self,
        etab: Uuid,
        lot_id: Uuid,
        n_max: i64,
        moteur: &Moteur<'_>,
    ) -> Result<BilanTraitement, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lot: Option<(String, Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "UPDATE ent_doc_lot SET etat = 'en_cours'
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('valide', 'en_cours')
                AND (programme_le IS NULL OR programme_le <= now())
              RETURNING nature_code, cree_par, cree_role, cree_le",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((code, cree_par, cree_role, cree_le)) = lot else {
            return Ok(BilanTraitement::default());
        };
        let pris: Vec<(i32, Uuid)> = sqlx::query_as(
            "UPDATE ent_doc_lot_element SET pris_le = now()
              WHERE etablissement_id = $1 AND lot_id = $2 AND rang IN (
                    SELECT rang FROM ent_doc_lot_element
                     WHERE etablissement_id = $1 AND lot_id = $2 AND document_id IS NULL AND ecarte_motif IS NULL
                       AND (pris_le IS NULL OR pris_le < now() - interval '5 minutes')
                     ORDER BY rang LIMIT $3 FOR UPDATE SKIP LOCKED)
              RETURNING rang, eleve_id",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(n_max)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let nature = nature_de_lot(&code)?;
        // Le profil est **relu** : un envoi programmé ne part pas au nom d'un compte retiré, suspendu ou fermé depuis, et suit
        // un changement de profil.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let profil: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM ent_membership
              WHERE etablissement_id = $1 AND user_id = $2 AND ent_acces_ouvert($2, $1)",
        )
        .bind(etab)
        .bind(cree_par)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let auteur_present = profil.is_some();
        let role = profil.map(|(r,)| r).unwrap_or_default();
        if role != cree_role {
            tracing::info!(%etab, lot = %lot_id, "documents : le profil de l'auteur du lot a changé, droits relus");
        }
        let a = Acteur {
            etablissement_id: etab,
            user_id: cree_par,
            role: &role,
        };
        let mut bilan = BilanTraitement::default();
        let mut panne: Option<EntDbError> = None;
        for (rang, eleve) in pris {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            // « Arrêter » vaut aussi pour la tranche en cours.
            let (en_cours,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_doc_lot
                                 WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_cours')",
            )
            .bind(etab)
            .bind(lot_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !en_cours {
                break;
            }
            // Reprise après coupure : un document émis pour ce lot avant que l'élément ne soit noté est repris.
            let deja: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_doc_document
                  WHERE etablissement_id = $1 AND nature_code = $2 AND eleve_id = $3 AND etat = 'emis'
                    AND cree_par = $4 AND cree_le >= $5
                  ORDER BY cree_le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(nature.code)
            .bind(eleve)
            .bind(cree_par)
            .bind(cree_le)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            let resultat = match deja {
                Some((d,)) => Ok(d),
                None if !auteur_present => Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "le compte qui a préparé cet envoi n'est plus ouvert : refaites l'envoi",
                )),
                None => match self.exiger_emission(&a, nature, Some(eleve)).await {
                    Ok(()) => self
                        .composer_attestation(&a, nature, eleve, moteur)
                        .await
                        .map(|d| d.document_id),
                    Err(e) => Err(e),
                },
            };
            let (document, motif) = match resultat {
                Ok(d) => (Some(d), None),
                Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => {
                    (None, Some("identité de l'élève incomplète".to_string()))
                }
                Err(e) => match motif_de(&e) {
                    Some(m) => (None, Some(m)),
                    // Panne passagère : l'élément sera repris plus tard, sans retenir les autres élèves de la tranche.
                    None => {
                        tracing::warn!(%etab, lot = %lot_id, rang, erreur = %e, "documents : élément repris plus tard");
                        panne = Some(e);
                        continue;
                    }
                },
            };
            if document.is_some() {
                bilan.emis += 1;
            } else {
                bilan.ecartes += 1;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "UPDATE ent_doc_lot_element SET document_id = $4, ecarte_motif = $5
                  WHERE etablissement_id = $1 AND lot_id = $2 AND rang = $3",
            )
            .bind(etab)
            .bind(lot_id)
            .bind(rang)
            .bind(document)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        if let Some(e) = panne.filter(|_| bilan.emis + bilan.ecartes == 0) {
            return Err(e);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (restants,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_doc_lot_element
              WHERE etablissement_id = $1 AND lot_id = $2 AND document_id IS NULL AND ecarte_motif IS NULL",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if restants == 0 {
            sqlx::query(
                "UPDATE ent_doc_lot SET etat = 'termine', termine_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_cours'",
            )
            .bind(etab)
            .bind(lot_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        bilan.restants = restants;
        Ok(bilan)
    }

    /// « Envoyer maintenant » depuis l'écran : une tranche, à rappeler tant qu'il en reste.
    pub async fn traiter_envoi_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        moteur: &Moteur<'_>,
    ) -> Result<BilanTraitement, EntDbError> {
        self.lot_visible(a, id).await?;
        self.traiter_envoi(a.etablissement_id, id, 25, moteur).await
    }

    /// Passe de la tâche de fond : une tranche de chaque lot échu, dans chaque établissement. Rend le nombre émis.
    pub async fn traiter_envois_documents_tache(
        &self,
        moteur: &Moteur<'_>,
    ) -> Result<usize, EntDbError> {
        let etabs =
            etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("documents_lots"))
                .await
                .map_err(db)?;
        let mut emis = 0;
        for etab in etabs {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let lots: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_doc_lot WHERE etablissement_id = $1 AND etat IN ('valide', 'en_cours')
                    AND (programme_le IS NULL OR programme_le <= now()) ORDER BY cree_le LIMIT 10",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            for (id,) in lots {
                match self.traiter_envoi(etab, id, 25, moteur).await {
                    Ok(b) => emis += b.emis,
                    Err(e) => {
                        tracing::warn!(%etab, lot = %id, erreur = %e, "documents : lot interrompu, repris plus tard")
                    }
                }
            }
        }
        Ok(emis)
    }

    /// Les plis d'un lot à poster : une archive (un PDF par pli, liste des remises en main propre) et les étiquettes.
    /// `sans_compte` ne garde que les responsables qui n'ont pas d'accès en ligne.
    pub async fn imprimer_envoi_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        sans_compte: bool,
    ) -> Result<Vec<u8>, EntDbError> {
        self.lot_visible(a, id).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let lignes = sqlx::query(
            "SELECT l.rang, l.classe, x.cle_objet, x.empreinte_sha256, el.nom AS eleve_nom,
                    el.prenom AS eleve_prenom, p.id AS personne_id, p.prenom AS p_prenom, p.nom AS p_nom,
                    (p.user_id IS NOT NULL) AS compte
               FROM ent_doc_lot_element l
               JOIN ent_eleve el ON el.etablissement_id = l.etablissement_id AND el.id = l.eleve_id
               JOIN ent_doc_document d ON d.etablissement_id = l.etablissement_id AND d.id = l.document_id AND d.etat = 'emis'
               JOIN ent_doc_version v ON v.etablissement_id = d.etablissement_id AND v.document_id = d.id
                                     AND v.numero_version = d.version_courante
               JOIN ent_doc_exemplaire x ON x.etablissement_id = v.etablissement_id AND x.version_id = v.id
               JOIN ent_personne p ON p.etablissement_id = x.etablissement_id AND p.id = x.destinataire_personne_id
              WHERE l.etablissement_id = $1 AND l.lot_id = $2
              ORDER BY l.rang, x.rang",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            a,
            None,
            None,
            "lot_imprime",
            (None, None),
            Some(&id.to_string()),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;

        struct Pli {
            cle: String,
            empreinte: String,
            noms: Vec<String>,
        }
        struct Courrier {
            classe: String,
            eleve: String,
            /// Adresse → pli (le premier exemplaire à cette adresse) ; `None` = remise en main propre.
            plis: BTreeMap<Option<String>, Pli>,
        }
        let mut courriers: BTreeMap<i32, Courrier> = BTreeMap::new();
        for r in &lignes {
            if sans_compte && r.try_get::<bool, _>("compte").map_err(db)? {
                continue;
            }
            let personne: Uuid = r.try_get("personne_id").map_err(db)?;
            let adresse = self
                .adresse_postale_permise(a.etablissement_id, personne)
                .await?;
            let prenom: Option<String> = r.try_get("p_prenom").map_err(db)?;
            let nom: String = r.try_get("p_nom").map_err(db)?;
            let destinataire = format!("{} {}", prenom.unwrap_or_default(), nom)
                .trim()
                .to_string();
            let rang: i32 = r.try_get("rang").map_err(db)?;
            let c = courriers.entry(rang).or_insert(Courrier {
                classe: r
                    .try_get::<Option<String>, _>("classe")
                    .map_err(db)?
                    .unwrap_or_default(),
                eleve: format!(
                    "{} {}",
                    r.try_get::<String, _>("eleve_nom").map_err(db)?,
                    r.try_get::<String, _>("eleve_prenom").map_err(db)?
                ),
                plis: BTreeMap::new(),
            });
            let cle: String = r.try_get("cle_objet").map_err(db)?;
            let empreinte: String = r.try_get("empreinte_sha256").map_err(db)?;
            c.plis
                .entry(adresse)
                .or_insert_with(|| Pli {
                    cle,
                    empreinte,
                    noms: Vec::new(),
                })
                .noms
                .push(destinataire);
        }
        if courriers.is_empty() {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "aucun pli à imprimer pour ce lot",
            ));
        }
        let mut zip = EcrivainZip::nouveau();
        let mut etiquettes: Vec<Vec<String>> = Vec::new();
        let mut a_remettre = String::from("\u{feff}classe;eleve;destinataires\r\n");
        let mut total = 0usize;
        let mut numero = 0usize;
        let illisible = |_| EntDbError::Refus(RefusMetier::Conflit, "impression impossible");
        for c in courriers.values() {
            for (
                adresse,
                Pli {
                    cle,
                    empreinte,
                    noms,
                },
            ) in &c.plis
            {
                let Some(adresse) = adresse else {
                    a_remettre.push_str(&format!(
                        "{};{};{}\r\n",
                        cellule(&c.classe),
                        cellule(&c.eleve),
                        cellule(&noms.join(" et "))
                    ));
                    continue;
                };
                let octets = self
                    .lire_objet_empreinte(a.etablissement_id, cle, Some(empreinte))
                    .await?;
                numero += 1;
                total += octets.len();
                if total > IMPRESSION_MAX_OCTETS {
                    return Err(EntDbError::Refus(
                        RefusMetier::Conflit,
                        "lot trop volumineux pour une seule impression",
                    ));
                }
                zip.ajouter(
                    &format!("plis/{numero:04}-{}-{}.pdf", sur(&c.classe), sur(&c.eleve)),
                    &octets,
                )
                .map_err(illisible)?;
                let mut bloc = vec![noms.join(" et ")];
                bloc.extend(
                    adresse
                        .split(['\n', ','])
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty()),
                );
                etiquettes.push(bloc);
            }
        }
        if !etiquettes.is_empty() {
            let meta = ent_pdf::Meta {
                titre: "Étiquettes".into(),
                auteur: "ScolIA".into(),
                creation: None,
            };
            zip.ajouter("etiquettes.pdf", &ent_pdf::etiquettes(meta, &etiquettes))
                .map_err(illisible)?;
        }
        zip.ajouter("a-remettre-en-main-propre.csv", a_remettre.as_bytes())
            .map_err(illisible)?;
        Ok(zip.terminer())
    }
}

/// Une cellule de tableur, sans formule possible.
fn cellule(x: &str) -> String {
    let x = x.replace([';', '\r', '\n'], " ");
    if x.starts_with(['=', '+', '-', '@']) {
        format!("'{x}")
    } else {
        x
    }
}

fn sur(x: &str) -> String {
    let s: String = x
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(60)
        .collect();
    s.trim_matches('-').to_string()
}
