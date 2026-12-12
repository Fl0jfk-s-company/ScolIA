//! Socle 34 santé, lot S7-min : sorties et voyages (`34_SANTE.md` §10.7, §14.8 ; SAN-220 à SAN-225 ; R-S40, R-S42 ;
//! CS-21, CS-38). Migration 6416.
//!
//! - **Récapitulatif santé d'une sortie** (SAN-220, SAN-221) pour l'organisateur et le cercle : trousses à emporter,
//!   consignes de l'audience « sorties », alertes de PAI qui conditionnent la sortie. **Jamais le diagnostic.**
//! - **Trousse emportée** (SAN-222) puis **rendue** (SAN-225) ; la clôture du volet santé exige toutes les trousses
//!   rendues. Une trousse périmée à la date de la sortie est signalée, jamais bloquée (CS-21).
//! - **Fiches d'urgence hors ligne** (SAN-223) : la fiche minimale de chaque participant, remise à l'encadrant, avec
//!   l'heure d'effacement attendue sur l'appareil (fin de la sortie + 24 h, SEJ-08) ; tracée.
//! - **Qui** : le porteur et les encadrants (rôles « responsable » et « encadrant ») de la sortie ; le cercle de soins
//!   lit le récapitulatif et rend les trousses. Un intervenant ou un encadrant « non compte » n'a rien (R-S40) ; le
//!   prestataire n'a aucune donnée de santé (R-S42 : aucune lecture de `ent_san_*` dans les services de voyages).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2::exiger_n1;
use crate::sante_s2c::{self as s2c, du_catalogue, FicheUrgenceV2, SOIGNANTS};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const TROUSSE_SORTIE: &str = "sante.trousse_sortie";
    pub const FICHES_HORS_LIGNE: &str = "sante.fiches_hors_ligne";
    pub const SORTIE_CLOSE: &str = "sante.sortie_close";
}

/// Participants qui partent (ou sont partis) : ceux dont la santé se prépare.
const PARTICIPANTS: &str = "('inscrit', 'pret', 'parti')";
/// Heures après la fin de la sortie où les fiches s'effacent de l'appareil (SEJ-08).
pub const EFFACEMENT_HEURES: i64 = 24;
pub const NOTE_PAYS: &str = "Destination à l'étranger : complétez les numéros d'urgence du pays ; ceux de la fiche sont ceux de la France et de l'Europe.";

pub mod regles_sortie {
    /// Alerte d'un PAI en vigueur au regard de la sortie (`forme` : `sans_nuitee` ou `voyage`), sans diagnostic.
    pub fn alerte(forme: &str, sorties_du_pai: &str) -> Option<(&'static str, &'static str)> {
        match (forme, sorties_du_pai) {
            (_, "a_preciser") => Some(("pai_a_preciser",
                "Le PAI repris n'indique pas encore les sorties : consulter l'infirmerie avant le départ.")),
            ("voyage", "sans_nuitee") => Some(("nuitee_non_prevue",
                "Le PAI ne prévoit pas de nuitée : consulter l'infirmerie avant le départ.")),
            (_, "avec_conditions") => Some(("conditions_a_verifier",
                "Le PAI conditionne la sortie : consulter l'infirmerie (accompagnement requis).")),
            _ => None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct SortieLigne {
    titre: String,
    forme: String,
    destination: String,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    etat: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Acces {
    Encadrant,
    Cercle,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TrousseDeSortie {
    pub trousse_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub lieu: String,
    pub peremption: Option<NaiveDate>,
    pub etat: String,
    pub emportee: bool,
    pub rendue: bool,
    /// Périmée à la fin de la sortie : à décider par un humain, jamais bloquant (CS-21).
    #[sqlx(skip)]
    pub perimee_a_la_sortie: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ConsigneDeSortie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub code: String,
    #[sqlx(skip)]
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlerteDeSortie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: &'static str,
    pub libelle: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecapSortie {
    pub sortie_id: Uuid,
    pub titre: String,
    pub forme: String,
    pub participants: usize,
    pub trousses: Vec<TrousseDeSortie>,
    pub consignes: Vec<ConsigneDeSortie>,
    pub alertes: Vec<AlerteDeSortie>,
    pub volet_clos: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FichesHorsLigne {
    pub sortie_id: Uuid,
    pub titre: String,
    /// Heure d'effacement attendue sur l'appareil.
    pub efface_apres: DateTime<Utc>,
    pub note_pays: Option<&'static str>,
    pub fiches: Vec<FicheUrgenceV2>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrousseSortieVue {
    pub trousse_id: Uuid,
    pub eleve_id: Uuid,
    pub etat: String,
    pub perimee_a_la_sortie: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RendreTrousse {
    /// `presente` (rendue) ou `manquante`.
    pub etat: String,
}

impl PgEnt {
    /// Qui agit sur le volet santé de cette sortie : encadrant (porteur, responsable, encadrant) ou cercle de soins.
    async fn s7_acces(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
        ecriture: bool,
    ) -> Result<(Acces, SortieLigne), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await?;
        // Écriture : la sortie est verrouillée, l'état lu est celui sur lequel on écrit (emport et clôture ne se croisent pas).
        let s: Option<SortieLigne> = sqlx::query_as(&format!(
            "SELECT titre, forme, destination, debut, fin, etat FROM ent_sortie
              WHERE etablissement_id = $1 AND id = $2{}",
            if ecriture { " FOR UPDATE" } else { "" }
        ))
        .bind(etab)
        .bind(sortie_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let encadrant: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_personne p
                             WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL
                               AND (p.id = (SELECT porteur_personne_id FROM ent_sortie WHERE etablissement_id = $1 AND id = $3)
                                    OR EXISTS (SELECT 1 FROM ent_sortie_encadrant e
                                                WHERE e.etablissement_id = $1 AND e.sortie_id = $3 AND e.personne_id = p.id
                                                  AND e.role IN ('responsable', 'encadrant'))))",
        )
        .bind(etab)
        .bind(acteur)
        .bind(sortie_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let acces = if encadrant {
            Acces::Encadrant
        } else if s2c::soignant_du_cercle(conn, etab, acteur, &SOIGNANTS).await? {
            Acces::Cercle
        } else {
            return Err(EntDbError::Forbidden);
        };
        // Une sortie inconnue se confond avec une sortie interdite.
        s.map(|s| (acces, s)).ok_or(EntDbError::Forbidden)
    }

    async fn s7_participants(
        conn: &mut PgConnection,
        etab: Uuid,
        sortie_id: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        sqlx::query_scalar(&format!(
            "SELECT eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2
                AND etat IN {PARTICIPANTS} ORDER BY eleve_id"))
            .bind(etab)
            .bind(sortie_id)
            .fetch_all(conn)
            .await
            .map_err(db)
    }

    /// Les participants et les fiches fusionnées qui les concernent (consignes et trousses restées sur l'ancienne fiche).
    async fn s7_avec_dossiers(
        conn: &mut PgConnection,
        etab: Uuid,
        participants: &[Uuid],
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tous = participants.to_vec();
        for e in participants {
            for d in s2c::dossiers_de(conn, etab, *e).await? {
                if !tous.contains(&d) {
                    tous.push(d);
                }
            }
        }
        Ok(tous)
    }

    async fn s7_volet_clos(
        conn: &mut PgConnection,
        etab: Uuid,
        sortie_id: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_san_sortie_volet WHERE etablissement_id = $1 AND sortie_id = $2)")
            .bind(etab)
            .bind(sortie_id)
            .fetch_one(conn)
            .await
            .map_err(db)
    }

    /// Récapitulatif santé d'une sortie (SAN-220, SAN-221) : trousses, consignes « sorties », alertes de PAI.
    pub async fn sante_sortie_recapitulatif_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<RecapSortie, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, s) = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, false)
            .await?;
        if matches!(s.etat.as_str(), "brouillon" | "refusee" | "annulee") {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé s'ouvre quand la sortie est en préparation.",
            ));
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let participants = Self::s7_participants(&mut tx, etab, sortie_id).await?;
        let dossiers = Self::s7_avec_dossiers(&mut tx, etab, &participants).await?;
        let mut trousses: Vec<TrousseDeSortie> = sqlx::query_as(
            "SELECT t.id AS trousse_id, t.eleve_id, e.nom, e.prenom, t.lieu, t.peremption, t.etat,
                    EXISTS (SELECT 1 FROM ent_san_sortie_trousse x WHERE x.etablissement_id = t.etablissement_id
                               AND x.sortie_id = $3 AND x.trousse_id = t.id) AS emportee,
                    EXISTS (SELECT 1 FROM ent_san_sortie_trousse x WHERE x.etablissement_id = t.etablissement_id
                               AND x.sortie_id = $3 AND x.trousse_id = t.id AND x.rendue_le IS NOT NULL) AS rendue
               FROM ent_san_trousse t JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id
              WHERE t.etablissement_id = $1 AND t.nature = 'eleve' AND t.etat <> 'retiree'
                AND (t.eleve_id = ANY ($2)
                     OR EXISTS (SELECT 1 FROM ent_san_sortie_trousse x WHERE x.etablissement_id = t.etablissement_id
                                   AND x.sortie_id = $3 AND x.trousse_id = t.id AND x.rendue_le IS NULL))
              ORDER BY e.nom, e.prenom, t.cree_le",
        )
        .bind(etab)
        .bind(&dossiers)
        .bind(sortie_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let fin = s.fin.date_naive();
        for t in &mut trousses {
            t.perimee_a_la_sortie = t.peremption.is_some_and(|p| p < fin);
        }
        let mut consignes: Vec<ConsigneDeSortie> = sqlx::query_as(&format!(
            "SELECT c.eleve_id, e.nom, e.prenom, c.code FROM ent_san_consigne c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY ($2) AND {}
                AND EXISTS (SELECT 1 FROM ent_san_consigne_audience a WHERE a.etablissement_id = c.etablissement_id
                               AND a.consigne_id = c.id AND a.audience = 'sorties')
              ORDER BY e.nom, e.prenom, c.code",
            s2c::en_vigueur("$3")
        ))
        .bind(etab)
        .bind(&dossiers)
        .bind(jour.max(s.debut.date_naive()))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for c in &mut consignes {
            c.libelle = du_catalogue(&c.code)
                .map(|e| e.libelle)
                .unwrap_or("Consigne")
                .to_string();
        }
        let pai: Vec<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT p.eleve_id, e.nom, e.prenom, v.sorties FROM ent_san_pai p
               JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                         AND v.version = p.version_en_vigueur
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.eleve_id = ANY ($2) AND p.etat = 'en_vigueur'
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(&dossiers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let alertes = pai
            .into_iter()
            .filter_map(|(eleve_id, nom, prenom, sorties)| {
                regles_sortie::alerte(&s.forme, &sorties).map(|(nature, libelle)| AlerteDeSortie {
                    eleve_id,
                    nom,
                    prenom,
                    nature,
                    libelle,
                })
            })
            .collect();
        let volet_clos = Self::s7_volet_clos(&mut tx, etab, sortie_id).await?;
        tx.commit().await.map_err(db)?;
        // Fail-closed : la trace précède la réponse.
        for e in &participants {
            self.tracer_acces_sante(etab, acteur, role, Some(*e), "trousses")
                .await?;
        }
        Ok(RecapSortie {
            sortie_id,
            titre: s.titre,
            forme: s.forme,
            participants: participants.len(),
            trousses,
            consignes,
            alertes,
            volet_clos,
        })
    }

    /// Cocher « trousse emportée » (SAN-222) : l'encadrant, sortie prête ou en cours, trousse d'un participant.
    pub async fn sante_sortie_trousse_emporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
        trousse_id: Uuid,
    ) -> Result<TrousseSortieVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (acces, s) = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, true)
            .await?;
        if acces != Acces::Encadrant {
            return Err(EntDbError::Forbidden);
        }
        if !matches!(s.etat.as_str(), "prete" | "en_cours") {
            return Err(refus(
                RefusMetier::Conflit,
                "Les trousses se cochent quand la sortie est prête ou en cours.",
            ));
        }
        if Self::s7_volet_clos(&mut tx, etab, sortie_id).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé de cette sortie est clos.",
            ));
        }
        let participants = Self::s7_participants(&mut tx, etab, sortie_id).await?;
        let participants = Self::s7_avec_dossiers(&mut tx, etab, &participants).await?;
        let t: Option<(Uuid, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT eleve_id, etat, peremption FROM ent_san_trousse
              WHERE etablissement_id = $1 AND id = $2 AND nature = 'eleve' AND etat <> 'retiree' FOR UPDATE",
        )
        .bind(etab)
        .bind(trousse_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve_id, etat, peremption) = t.ok_or_else(introuvable)?;
        if !participants.contains(&eleve_id) {
            return Err(EntDbError::Forbidden);
        }
        if etat != "presente" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette trousse n'est pas à l'infirmerie : déjà emportée ou manquante.",
            ));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_sortie_trousse WHERE etablissement_id = $1 AND sortie_id = $2 AND trousse_id = $3)",
        )
        .bind(etab)
        .bind(sortie_id)
        .bind(trousse_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette trousse a déjà été emportée par cette sortie.",
            ));
        }
        sqlx::query("UPDATE ent_san_trousse SET etat = 'sortie', maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(trousse_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::trousse_journal(
            &mut tx,
            etab,
            trousse_id,
            "etat",
            Some("sortie"),
            None,
            None,
            acteur,
        )
        .await?;
        sqlx::query("INSERT INTO ent_san_sortie_trousse (id, etablissement_id, sortie_id, trousse_id, emportee_par)
                     VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(sortie_id)
            .bind(trousse_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::TROUSSE_SORTIE,
            sortie_id,
            Some(eleve_id),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TrousseSortieVue {
            trousse_id,
            eleve_id,
            etat: "sortie".into(),
            perimee_a_la_sortie: peremption.is_some_and(|p| p < s.fin.date_naive()),
        })
    }

    /// Rendre une trousse emportée (SAN-225) : à l'infirmerie (`presente`) ou `manquante` ; l'encadrant ou le cercle.
    pub async fn sante_sortie_trousse_rendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
        trousse_id: Uuid,
        r: RendreTrousse,
    ) -> Result<TrousseSortieVue, EntDbError> {
        if !matches!(r.etat.as_str(), "presente" | "manquante") {
            return Err(refus(
                RefusMetier::Invalide,
                "État de retour : présente ou manquante.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let _ = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, true)
            .await?;
        // Contre-revue S7-min (constat 2) : une trousse emportée se rend quel que soit l'état de la sortie (annulée,
        // repassée en préparation) : sinon elle resterait « sortie » pour toujours.
        let eleve: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT t.eleve_id, t.etat FROM ent_san_sortie_trousse x
               JOIN ent_san_trousse t ON t.etablissement_id = x.etablissement_id AND t.id = x.trousse_id
              WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND x.trousse_id = $3 AND x.rendue_le IS NULL
                FOR UPDATE OF x, t",
        )
        .bind(etab)
        .bind(sortie_id)
        .bind(trousse_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, etat_actuel) = eleve.ok_or(refus(
            RefusMetier::Conflit,
            "Cette trousse n'est pas emportée par cette sortie, ou déjà rendue.",
        ))?;
        if etat_actuel != "sortie" {
            return Err(refus(
                RefusMetier::Conflit,
                "L'infirmerie a déjà changé l'état de cette trousse.",
            ));
        }
        sqlx::query(
            "UPDATE ent_san_sortie_trousse SET rendue_le = now(), rendue_par = $4, rendue_etat = $5
                      WHERE etablissement_id = $1 AND sortie_id = $2 AND trousse_id = $3",
        )
        .bind(etab)
        .bind(sortie_id)
        .bind(trousse_id)
        .bind(acteur)
        .bind(&r.etat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_san_trousse SET etat = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'sortie'")
            .bind(etab)
            .bind(trousse_id)
            .bind(&r.etat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::trousse_journal(
            &mut tx,
            etab,
            trousse_id,
            "etat",
            Some(&r.etat),
            None,
            None,
            acteur,
        )
        .await?;
        s2c::evenement(
            &mut tx,
            etab,
            types::TROUSSE_SORTIE,
            sortie_id,
            Some(eleve),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TrousseSortieVue {
            trousse_id,
            eleve_id: eleve,
            etat: r.etat,
            perimee_a_la_sortie: false,
        })
    }

    /// Fiches d'urgence hors ligne (SAN-223) : la fiche minimale de chaque participant, pour l'encadrant seulement.
    pub async fn sante_sortie_fiches_hors_ligne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<FichesHorsLigne, EntDbError> {
        let (s, participants) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let (acces, s) = self
                .s7_acces(&mut tx, etab, acteur, role, sortie_id, true)
                .await?;
            if acces != Acces::Encadrant {
                return Err(EntDbError::Forbidden);
            }
            if !matches!(s.etat.as_str(), "prete" | "en_cours") {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Les fiches se remettent quand la sortie est prête ou en cours.",
                ));
            }
            if Self::s7_volet_clos(&mut tx, etab, sortie_id).await? {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Le volet santé de cette sortie est clos : les fiches sont effacées.",
                ));
            }
            let p = Self::s7_participants(&mut tx, etab, sortie_id).await?;
            tx.commit().await.map_err(db)?;
            (s, p)
        };
        let mut fiches = Vec::with_capacity(participants.len());
        for eleve in &participants {
            fiches.push(
                self.sante_fiche_urgence_sortie(etab, acteur, role, *eleve)
                    .await?,
            );
        }
        let efface_apres = s.fin + Duration::hours(EFFACEMENT_HEURES);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_san_sortie_fiche (id, etablissement_id, sortie_id, user_id, nb_fiches, efface_apres)
                     VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(sortie_id)
            .bind(acteur)
            .bind(fiches.len() as i32)
            .bind(efface_apres)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::FICHES_HORS_LIGNE,
            sortie_id,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(FichesHorsLigne {
            sortie_id,
            titre: s.titre,
            efface_apres,
            note_pays: (s.destination == "etranger").then_some(NOTE_PAYS),
            fiches,
        })
    }

    /// Clore le volet santé de la sortie (SAN-225) : toutes les trousses emportées sont rendues ; les fiches s'effacent.
    pub async fn sante_sortie_cloturer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<RecapSortie, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, s) = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, true)
            .await?;
        if !matches!(s.etat.as_str(), "rentree" | "close") {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé se clôt au retour de la sortie (rentrée).",
            ));
        }
        let restantes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_sortie_trousse WHERE etablissement_id = $1 AND sortie_id = $2 AND rendue_le IS NULL",
        )
        .bind(etab)
        .bind(sortie_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if restantes > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Des trousses emportées ne sont pas rendues.",
            ));
        }
        if Self::s7_volet_clos(&mut tx, etab, sortie_id).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé de cette sortie est déjà clos.",
            ));
        }
        sqlx::query("INSERT INTO ent_san_sortie_volet (id, etablissement_id, sortie_id, clos_par) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(sortie_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::SORTIE_CLOSE,
            sortie_id,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.sante_sortie_recapitulatif_for_actor(etab, acteur, role, sortie_id)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::regles_sortie::alerte;

    #[test]
    fn alertes_de_pai_sans_diagnostic() {
        assert_eq!(
            alerte("voyage", "sans_nuitee").map(|a| a.0),
            Some("nuitee_non_prevue")
        );
        assert_eq!(alerte("sans_nuitee", "sans_nuitee"), None);
        assert_eq!(alerte("voyage", "avec_nuitee"), None);
        assert_eq!(
            alerte("sans_nuitee", "avec_conditions").map(|a| a.0),
            Some("conditions_a_verifier")
        );
        assert_eq!(
            alerte("voyage", "a_preciser").map(|a| a.0),
            Some("pai_a_preciser")
        );
        for (forme, s) in [
            ("voyage", "sans_nuitee"),
            ("voyage", "avec_conditions"),
            ("voyage", "a_preciser"),
        ] {
            let t = alerte(forme, s).unwrap().1;
            assert!(crate::sante_s2c::lint::mot_medical(t).is_none(), "{t}");
        }
    }

    /// R-S42 : aucun service de voyages ne lit une table de santé.
    #[test]
    fn aucune_donnee_de_sante_au_prestataire() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut vus = 0;
        for e in std::fs::read_dir(&src).unwrap().flatten() {
            let nom = e.file_name().to_string_lossy().to_string();
            if nom.starts_with("voyages") || nom == "sortie_repo.rs" {
                let t = std::fs::read_to_string(e.path()).unwrap();
                assert!(
                    !t.contains("ent_san_")
                        && !t.contains("sante_fiche")
                        && !t.contains("sante_trousse"),
                    "{nom}"
                );
                vus += 1;
            }
        }
        assert!(vus >= 3, "fichiers de voyages vus : {vus}");
    }
}
