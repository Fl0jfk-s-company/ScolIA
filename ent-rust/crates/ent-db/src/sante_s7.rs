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
use crate::sante_s7_pays::{self, NumerosPays};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::voyages_repo::PARTICIPANT_ACCEPTE;

pub mod types {
    pub const TROUSSE_SORTIE: &str = "sante.trousse_sortie";
    pub const FICHES_HORS_LIGNE: &str = "sante.fiches_hors_ligne";
    pub const SORTIE_CLOSE: &str = "sante.sortie_close";
    /// Décision de participation quand un PAI conditionne la sortie (VOY-196).
    pub const PAI_DECISION: &str = "sorties.pai_decision";
    /// Premier secours saisi par l'encadrant pendant la sortie (VOY-193, SAN-224).
    pub const SECOURS_SORTIE: &str = "sante.premiers_secours";
}

/// Décisions de participation quand un PAI conditionne la sortie (aussi en base).
pub const DECISIONS_PAI: [&str; 3] = ["participe", "participe_sous_conditions", "ne_participe_pas"];

/// Participants qui partent (ou sont partis) : ceux dont la santé se prépare.
const PARTICIPANTS: &str = "('inscrit', 'pret', 'parti')";
/// Heures après la fin de la sortie où les fiches s'effacent de l'appareil (SEJ-08).
pub const EFFACEMENT_HEURES: i64 = 24;
pub const NOTE_PAYS_VERIFIER: &str = sante_s7_pays::NOTE_A_VERIFIER;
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
    pays: Option<String>,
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
    /// Décision de l'infirmerie ou de la direction (VOY-196), sans cause : `participe`, `participe_sous_conditions`
    /// ou `ne_participe_pas`. Vide tant qu'elle n'est pas prise.
    pub decision: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SecoursDeSortie {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Codes du catalogue de premiers secours (aucun texte libre).
    pub mesures: Vec<String>,
    pub survenu_le: DateTime<Utc>,
    pub famille_prevenue: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisirSecours {
    pub eleve_id: Uuid,
    pub mesures: Vec<String>,
    /// Heure du geste ; maintenant par défaut.
    pub survenu_le: Option<DateTime<Utc>>,
    pub famille_prevenue: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionPai {
    pub eleve_id: Uuid,
    /// `participe`, `participe_sous_conditions` ou `ne_participe_pas`. Aucune cause n'est saisie ni conservée.
    pub decision: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecisionPaiVue {
    pub eleve_id: Uuid,
    pub decision: String,
    pub decide_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrousseAEmporter {
    /// Trousses de participants **avec un PAI en vigueur** encore à l'infirmerie : le départ ne se clôt pas tant
    /// qu'il en reste (VOY-191). Un nombre, jamais de nom ni de motif (R-S42 : le service de voyages ne lit pas la santé).
    pub a_emporter: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecapSortie {
    pub sortie_id: Uuid,
    pub titre: String,
    pub forme: String,
    /// Élèves dont la santé est lisible par l'appelant.
    pub participants: usize,
    /// Élèves ajoutés hors des classes validées : leur santé reste fermée à l'encadrement jusqu'à l'accord de la direction.
    pub en_attente_direction: usize,
    pub trousses: Vec<TrousseDeSortie>,
    pub consignes: Vec<ConsigneDeSortie>,
    pub alertes: Vec<AlerteDeSortie>,
    /// Premiers secours saisis pendant la sortie (VOY-193).
    pub premiers_secours: Vec<SecoursDeSortie>,
    /// Numéros d'urgence du pays de la destination (VOY-197), si le pays est au référentiel.
    pub numeros_pays: Option<NumerosPays>,
    pub volet_clos: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FichesHorsLigne {
    pub sortie_id: Uuid,
    pub titre: String,
    /// Heure d'effacement attendue sur l'appareil.
    pub efface_apres: DateTime<Utc>,
    pub note_pays: Option<&'static str>,
    /// Numéros d'urgence du pays (VOY-197), à garder hors ligne avec les fiches.
    pub numeros_pays: Option<NumerosPays>,
    pub fiches: Vec<FicheUrgenceV2>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContactsEleve {
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub joignables: Vec<crate::sante_s2b::Joignable>,
    pub consigne_direction: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContactsSortie {
    pub fiches: Vec<ContactsEleve>,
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
            "SELECT titre, forme, destination, pays, debut, fin,
                    CASE WHEN etat = 'a_completer' AND etat_retour = 'soumise' THEN 'soumise' ELSE etat END AS etat FROM ent_sortie
              WHERE etablissement_id = $1 AND id = $2{}", if ecriture { " FOR UPDATE" } else { "" }),
        )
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
        // Une sortie renvoyée au porteur avant toute validation (`a_completer`, retour `soumise`) reste « soumise » ici.
        // Une sortie inconnue se confond avec une sortie interdite.
        s.map(|s| (acces, s)).ok_or(EntDbError::Forbidden)
    }

    /// Participants dont la santé est lisible, et nombre de ceux qui attendent l'accord de la direction. Le cercle de
    /// soins voit tout le monde. L'encadrement ne voit que les élèves acceptés par la direction : ceux d'une classe ou
    /// d'un groupe qu'elle a validé, ou l'élève qu'elle a accepté (audit du 2026-12-22, 03-02 : ajouter un élève à sa
    /// propre sortie n'ouvre pas sa santé).
    async fn s7_participants(
        conn: &mut PgConnection,
        etab: Uuid,
        sortie_id: Uuid,
        acces: Acces,
    ) -> Result<(Vec<Uuid>, usize), EntDbError> {
        let tous: Vec<(Uuid, bool)> = sqlx::query_as(&format!(
            "SELECT p.eleve_id,
                    {PARTICIPANT_ACCEPTE}
               FROM ent_sortie_participant p
               JOIN ent_sortie s ON s.etablissement_id = p.etablissement_id AND s.id = p.sortie_id
              WHERE p.etablissement_id = $1 AND p.sortie_id = $2 AND p.etat IN {PARTICIPANTS} ORDER BY p.eleve_id"))
            .bind(etab)
            .bind(sortie_id)
            .fetch_all(conn)
            .await
            .map_err(db)?;
        let total = tous.len();
        let ouverts: Vec<Uuid> = tous
            .into_iter()
            .filter(|(_, ok)| *ok || acces == Acces::Cercle)
            .map(|(e, _)| e)
            .collect();
        let en_attente = total - ouverts.len();
        Ok((ouverts, en_attente))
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

    /// V4 (VOY-191) : nombre de trousses des élèves **présents au départ** qui n'ont pas été cochées « emportée ». Un nombre,
    /// jamais un nom ni un diagnostic : le service des voyages n'ouvre aucune table de santé (R-S42).
    pub(crate) async fn s7_trousses_non_emportees(
        conn: &mut PgConnection,
        etab: Uuid,
        sortie_id: Uuid,
        presents: &[Uuid],
    ) -> Result<i64, EntDbError> {
        let dossiers = Self::s7_avec_dossiers(conn, etab, presents).await?;
        sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_trousse t
              WHERE t.etablissement_id = $1 AND t.nature = 'eleve' AND t.etat <> 'retiree' AND t.eleve_id = ANY ($2)
                AND NOT EXISTS (SELECT 1 FROM ent_san_sortie_trousse x WHERE x.etablissement_id = t.etablissement_id
                                   AND x.sortie_id = $3 AND x.trousse_id = t.id)",
        )
        .bind(etab)
        .bind(&dossiers)
        .bind(sortie_id)
        .fetch_one(conn)
        .await
        .map_err(db)
    }

    /// Alertes de PAI de la sortie, avec la décision en vigueur (la dernière fait foi), sans diagnostic.
    async fn s7_alertes(
        conn: &mut PgConnection,
        etab: Uuid,
        sortie_id: Uuid,
        forme: &str,
        dossiers: &[Uuid],
    ) -> Result<Vec<AlerteDeSortie>, EntDbError> {
        let pai: Vec<(Uuid, String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT p.eleve_id, e.nom, e.prenom, v.sorties,
                    (SELECT d.decision FROM ent_san_sortie_pai_decision d
                      WHERE d.etablissement_id = p.etablissement_id AND d.sortie_id = $3 AND d.eleve_id = p.eleve_id
                      ORDER BY d.decide_le DESC, d.id DESC LIMIT 1) AS decision
               FROM ent_san_pai p
               JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                         AND v.version = p.version_en_vigueur
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.eleve_id = ANY ($2) AND p.etat = 'en_vigueur'
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(dossiers)
        .bind(sortie_id)
        .fetch_all(conn)
        .await
        .map_err(db)?;
        Ok(pai
            .into_iter()
            .filter_map(|(eleve_id, nom, prenom, sorties, decision)| {
                regles_sortie::alerte(forme, &sorties).map(|(nature, libelle)| AlerteDeSortie {
                    eleve_id,
                    nom,
                    prenom,
                    nature,
                    libelle,
                    decision,
                })
            })
            .collect())
    }

    /// Premiers secours saisis pendant la sortie, du plus ancien au plus récent. `ouverts` : dossiers lisibles par
    /// l'encadrement (même règle que le reste du récapitulatif) ; `None` pour le cercle de soins.
    async fn s7_secours(
        conn: &mut PgConnection,
        etab: Uuid,
        sortie_id: Uuid,
        ouverts: Option<&[Uuid]>,
    ) -> Result<Vec<SecoursDeSortie>, EntDbError> {
        sqlx::query_as(
            "SELECT x.id, x.eleve_id, e.nom, e.prenom, x.mesures, x.survenu_le, x.famille_prevenue
               FROM ent_san_sortie_secours x JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND ($3::uuid[] IS NULL OR x.eleve_id = ANY ($3))
              ORDER BY x.survenu_le, x.id",
        )
        .bind(etab)
        .bind(sortie_id)
        .bind(ouverts)
        .fetch_all(conn)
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
        let (acces, s) = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, false)
            .await?;
        if matches!(s.etat.as_str(), "brouillon" | "refusee" | "annulee")
            || (s.etat == "soumise" && acces == Acces::Encadrant)
        {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé s'ouvre quand la direction a validé la sortie.",
            ));
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let (participants, en_attente_direction) =
            Self::s7_participants(&mut tx, etab, sortie_id, acces).await?;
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
        let alertes = Self::s7_alertes(&mut tx, etab, sortie_id, &s.forme, &dossiers).await?;
        let premiers_secours = Self::s7_secours(
            &mut tx,
            etab,
            sortie_id,
            (acces == Acces::Encadrant).then_some(dossiers.as_slice()),
        )
        .await?;
        let volet_clos = Self::s7_volet_clos(&mut tx, etab, sortie_id).await?;
        tx.commit().await.map_err(db)?;
        // Fail-closed : la trace précède la réponse.
        for e in &participants {
            self.tracer_acces_sante(etab, acteur, role, Some(*e), "trousses")
                .await?;
        }
        let numeros_pays = s.pays.as_deref().and_then(sante_s7_pays::numeros);
        Ok(RecapSortie {
            sortie_id,
            titre: s.titre,
            forme: s.forme,
            participants: participants.len(),
            en_attente_direction,
            trousses,
            consignes,
            alertes,
            premiers_secours,
            numeros_pays,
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
        let (participants, _) = Self::s7_participants(&mut tx, etab, sortie_id, acces).await?;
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
        let (s, participants) = self
            .s7_fiches_ouvertes(etab, acteur, role, sortie_id)
            .await?;
        let mut fiches = Vec::with_capacity(participants.len());
        for eleve in &participants {
            fiches.push(
                self.sante_fiche_urgence_sortie(etab, acteur, role, *eleve)
                    .await?,
            );
        }
        let efface_apres = s.fin + Duration::hours(EFFACEMENT_HEURES);
        let numeros_pays = s.pays.as_deref().and_then(sante_s7_pays::numeros);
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
            note_pays: (s.destination == "etranger").then_some(if numeros_pays.is_some() {
                NOTE_PAYS_VERIFIER
            } else {
                NOTE_PAYS
            }),
            numeros_pays,
            fiches,
        })
    }

    /// Contacts d'urgence seuls (nom, joignables autorisés, consigne de la direction) : mêmes conditions que les
    /// fiches hors ligne, **sans aucune donnée de santé**. Un accès par élève est journalisé avant la réponse.
    pub async fn sante_sortie_contacts_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<ContactsSortie, EntDbError> {
        let (_, participants) = self
            .s7_fiches_ouvertes(etab, acteur, role, sortie_id)
            .await?;
        let mut fiches = Vec::with_capacity(participants.len());
        for eleve_id in participants {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour = crate::sante_s2c::jour_etab(&mut tx, etab).await?;
            let (nom, prenom, classe): (String, String, Option<String>) = sqlx::query_as(
                "SELECT nom, prenom, classe FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let (interdites, sans_cible) =
                crate::sante_s2b::interdictions(&mut tx, etab, eleve_id, jour).await?;
            tx.commit().await.map_err(db)?;
            let joignables = self
                .s2b_joignables(etab, eleve_id, jour, &interdites)
                .await?;
            // Fail-closed : la trace précède la réponse.
            self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "fiche_urgence")
                .await?;
            fiches.push(ContactsEleve {
                nom,
                prenom,
                classe,
                joignables,
                consigne_direction: sans_cible.then_some(crate::sante_s2c::CONSIGNE_SANS_CIBLE),
            });
        }
        Ok(ContactsSortie { fiches })
    }

    /// Conditions communes aux fiches et aux contacts : encadrant, sortie prête ou en cours, volet santé ouvert,
    /// aucun élève en attente de l'accord de la direction.
    async fn s7_fiches_ouvertes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<(SortieLigne, Vec<Uuid>), EntDbError> {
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
        let (p, en_attente) = Self::s7_participants(&mut tx, etab, sortie_id, acces).await?;
        // Partir avec une fiche manquante serait pire que d'attendre : la direction tranche d'abord.
        if en_attente > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Des élèves ajoutés hors des classes validées attendent l'accord de la direction.",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok((s, p))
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

    /// Qui décide de la participation quand un PAI conditionne la sortie (VOY-196) : l'infirmerie (cercle de soins) ou la
    /// direction. L'encadrant ne décide pas ; il lit la décision dans les alertes du récapitulatif.
    async fn s7_acces_decision(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<SortieLigne, EntDbError> {
        let r = Role::parse(role)
            .filter(|r| r.is_staff())
            .ok_or(EntDbError::Forbidden)?;
        exiger_n1(conn, etab).await?;
        let s: Option<SortieLigne> = sqlx::query_as(
            "SELECT titre, forme, destination, pays, debut, fin, etat FROM ent_sortie
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(sortie_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if r != Role::Direction && !s2c::soignant_du_cercle(conn, etab, acteur, &SOIGNANTS).await? {
            return Err(EntDbError::Forbidden);
        }
        // Une sortie inconnue se confond avec une sortie interdite.
        s.ok_or(EntDbError::Forbidden)
    }

    /// Décider de la participation d'un élève dont le PAI conditionne la sortie (VOY-196). La décision est ajoutée (la
    /// dernière fait foi), sans cause ; le porteur la lit dans l'alerte du récapitulatif, jamais le motif.
    pub async fn sante_sortie_pai_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
        d: DecisionPai,
    ) -> Result<DecisionPaiVue, EntDbError> {
        if !DECISIONS_PAI.contains(&d.decision.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Décision : participe, participe sous conditions ou ne participe pas.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .s7_acces_decision(&mut tx, etab, acteur, role, sortie_id)
            .await?;
        if !matches!(
            s.etat.as_str(),
            "preparation" | "a_signer" | "ouverte" | "prete" | "en_cours"
        ) {
            return Err(refus(
                RefusMetier::Conflit,
                "La participation se décide tant que la sortie n'est pas terminée.",
            ));
        }
        if Self::s7_volet_clos(&mut tx, etab, sortie_id).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé de cette sortie est clos.",
            ));
        }
        // Tous les participants : seule leur présence à la sortie est lue ici, aucune donnée de santé n'est rendue.
        let (participants, _) =
            Self::s7_participants(&mut tx, etab, sortie_id, Acces::Cercle).await?;
        let dossiers = Self::s7_avec_dossiers(&mut tx, etab, &participants).await?;
        if !dossiers.contains(&d.eleve_id) {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève ne participe pas à cette sortie.",
            ));
        }
        let alertes = Self::s7_alertes(&mut tx, etab, sortie_id, &s.forme, &dossiers).await?;
        if !alertes.iter().any(|a| a.eleve_id == d.eleve_id) {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun PAI ne conditionne cette sortie pour cet élève.",
            ));
        }
        let decide_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_san_sortie_pai_decision (id, etablissement_id, sortie_id, eleve_id, decision, decide_par)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING decide_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(sortie_id)
        .bind(d.eleve_id)
        .bind(&d.decision)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::PAI_DECISION,
            sortie_id,
            Some(d.eleve_id),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(d.eleve_id), "pai")
            .await?;
        Ok(DecisionPaiVue {
            eleve_id: d.eleve_id,
            decision: d.decision,
            decide_le,
        })
    }

    /// Saisir un premier secours pendant la sortie (VOY-193, SAN-224) : l'encadrant, sortie en cours, participant de la
    /// sortie. Mesures par codes (aucun texte médical libre), heure du geste, famille prévenue ou non.
    pub async fn sante_sortie_secours_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
        n: SaisirSecours,
    ) -> Result<SecoursDeSortie, EntDbError> {
        let mesures = crate::sante_s2::regles::mesures(&n.mesures)
            .map_err(|m| refus(RefusMetier::Invalide, m))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (acces, s) = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, true)
            .await?;
        if acces != Acces::Encadrant {
            return Err(EntDbError::Forbidden);
        }
        if s.etat != "en_cours" {
            return Err(refus(
                RefusMetier::Conflit,
                "Un premier secours se saisit pendant la sortie (en cours).",
            ));
        }
        if Self::s7_volet_clos(&mut tx, etab, sortie_id).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "Le volet santé de cette sortie est clos.",
            ));
        }
        // Tous les participants : seule leur présence à la sortie est lue ici, aucune donnée de santé n'est rendue.
        let (participants, _) =
            Self::s7_participants(&mut tx, etab, sortie_id, Acces::Cercle).await?;
        if !participants.contains(&n.eleve_id) {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève ne participe pas à cette sortie.",
            ));
        }
        let survenu_le =
            crate::sante_s2::regles::heure_declaree(Utc::now(), n.survenu_le, Some(s.debut))
                .map_err(|m| refus(RefusMetier::Invalide, m))?;
        let id = Uuid::new_v4();
        let mesures: Vec<String> = mesures.into_iter().map(String::from).collect();
        sqlx::query(
            "INSERT INTO ent_san_sortie_secours (id, etablissement_id, sortie_id, eleve_id, mesures, survenu_le, famille_prevenue, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(sortie_id)
        .bind(n.eleve_id)
        .bind(&mesures)
        .bind(survenu_le)
        .bind(n.famille_prevenue)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::SECOURS_SORTIE,
            sortie_id,
            Some(n.eleve_id),
            Some(acteur),
        )
        .await?;
        let (nom, prenom): (String, String) = sqlx::query_as(
            "SELECT nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(n.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(n.eleve_id), "mouvements")
            .await?;
        Ok(SecoursDeSortie {
            id,
            eleve_id: n.eleve_id,
            nom,
            prenom,
            mesures,
            survenu_le,
            famille_prevenue: n.famille_prevenue,
        })
    }

    /// Trousses de PAI encore à emporter (VOY-191) : le départ ne se clôt pas tant qu'il en reste. Un **nombre** seulement.
    /// L'appel de départ du lot V3 le consulte par ce port ; aucun service de voyages ne lit une table de santé (R-S42).
    pub async fn sante_sortie_trousses_a_emporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<TrousseAEmporter, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let _ = self
            .s7_acces(&mut tx, etab, acteur, role, sortie_id, false)
            .await?;
        // Tous les participants : seule leur présence à la sortie est lue ici, aucune donnée de santé n'est rendue.
        let (participants, _) =
            Self::s7_participants(&mut tx, etab, sortie_id, Acces::Cercle).await?;
        let dossiers = Self::s7_avec_dossiers(&mut tx, etab, &participants).await?;
        let a_emporter: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_trousse t
              WHERE t.etablissement_id = $1 AND t.nature = 'eleve' AND t.etat = 'presente' AND t.eleve_id = ANY ($2)
                AND EXISTS (SELECT 1 FROM ent_san_pai p WHERE p.etablissement_id = t.etablissement_id
                               AND p.eleve_id = t.eleve_id AND p.etat = 'en_vigueur')
                AND NOT EXISTS (SELECT 1 FROM ent_san_sortie_trousse x WHERE x.etablissement_id = t.etablissement_id
                                   AND x.sortie_id = $3 AND x.trousse_id = t.id)",
        )
        .bind(etab)
        .bind(&dossiers)
        .bind(sortie_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(TrousseAEmporter { a_emporter })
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
